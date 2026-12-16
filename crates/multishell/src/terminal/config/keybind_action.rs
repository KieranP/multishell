use libghostty_vt::fmt::Format;
use libghostty_vt::selection::Adjustment;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::layout::SplitAxis;

use super::window_action::{WindowAction, pane_direction};

/// What a Ghostty keybind does in a pane.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KeybindAction {
    CopyToClipboard,
    /// Ghostty's `copy_to_clipboard:vt`, colours and styles and all.
    CopyEscapesToClipboard,
    CopyLink,
    CopyTitle,
    PasteFromClipboard,
    PasteFromSelection,
    SelectAll,
    AdjustSelection(Adjustment),
    ClearScreen,
    Reset,
    ScrollToTop,
    ScrollToBottom,
    ScrollToSelection,
    /// Counted from the top of the scrollback.
    ScrollToRow(usize),
    ScrollPageUp,
    ScrollPageDown,
    ScrollPageFractional(f32),
    ScrollPageLines(i32),
    JumpToPrompt(isize),
    WriteBytes(Vec<u8>),
    /// Which is sent depends on the program's cursor key mode.
    WriteCursorKey {
        normal: Vec<u8>,
        application: Vec<u8>,
    },
    WriteFile(WrittenFile),
    IncreaseFontSize(f32),
    DecreaseFontSize(f32),
    SetFontSize(f32),
    ResetFontSize,
    OpenFind,
    FindSelection,
    /// An empty text ends the find.
    FindText(String),
    StepFind(CycleDirection),
    CloseFind,
    ToggleMouseReporting,
    ToggleSecureEntry,
    EndKeySequence,
    ActivateKeyTable {
        name: String,
        is_one_shot: bool,
    },
    DeactivateKeyTable,
    DeactivateAllKeyTables,
    /// The key does nothing at all, the program not seeing it either.
    Ignore,
    InWindow(WindowAction),
    /// One of Ghostty's own that this app has nothing for.
    NotInThisApp,
}

/// Ghostty's `write_screen_file` and its kin: text put in a temporary file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WrittenFile {
    pub(crate) part: WrittenPart,
    pub(crate) format: Format,
    pub(crate) then: FileUse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WrittenPart {
    /// The scrollback and the live screen below it.
    Everything,
    Scrollback,
    Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileUse {
    CopyPath,
    PastePath,
    Open,
}

/// See "Ghostty actions with nothing to do here" in
/// Docs/design/terminals/keybinds.md, which gives each one's reason.
const NOT_IN_THIS_APP: [&str; 27] = [
    "check_for_updates",
    "close_all_windows",
    "close_window",
    "crash",
    "goto_window",
    "inspector",
    "move_tab_to_new_window",
    "new_window",
    "prompt_surface_title",
    "prompt_window_title",
    "redo",
    "reset_window_size",
    "set_surface_title",
    "set_window_theme",
    "set_window_title",
    "show_gtk_inspector",
    "show_on_screen_keyboard",
    "toggle_background_opacity",
    "toggle_quick_terminal",
    "toggle_readonly",
    "toggle_secure_input",
    "toggle_split_zoom",
    "toggle_tab_overview",
    "toggle_visibility",
    "toggle_window_decorations",
    "toggle_window_float_on_top",
    "undo",
];

impl KeybindAction {
    /// `None` for a name or a parameter Ghostty does not have.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (name, parameter) = text.split_once(':').unwrap_or((text, ""));
        let number = || {
            let number = parameter.trim().parse::<f32>().ok();
            number.filter(|number| number.is_finite())
        };
        let number_or_one = || match parameter {
            "" => Some(1.0),
            _ => number(),
        };
        Some(match name {
            "copy_to_clipboard" => match parameter {
                "" | "plain" | "mixed" | "html" => Self::CopyToClipboard,
                "vt" => Self::CopyEscapesToClipboard,
                _ => return None,
            },
            "copy_url_to_clipboard" => Self::CopyLink,
            "copy_title_to_clipboard" => Self::CopyTitle,
            "paste_from_clipboard" => Self::PasteFromClipboard,
            "paste_from_selection" => Self::PasteFromSelection,
            "select_all" => Self::SelectAll,
            "adjust_selection" => Self::AdjustSelection(adjustment(parameter)?),
            "clear_screen" => Self::ClearScreen,
            "reset" => Self::Reset,
            "scroll_to_top" => Self::ScrollToTop,
            "scroll_to_bottom" => Self::ScrollToBottom,
            "scroll_to_selection" => Self::ScrollToSelection,
            "scroll_to_row" => Self::ScrollToRow(parameter.trim().parse().ok()?),
            "scroll_page_up" => Self::ScrollPageUp,
            "scroll_page_down" => Self::ScrollPageDown,
            "scroll_page_fractional" => Self::ScrollPageFractional(number()?),
            "scroll_page_lines" => Self::ScrollPageLines(parameter.trim().parse().ok()?),
            "jump_to_prompt" => Self::JumpToPrompt(parameter.trim().parse().ok()?),
            "text" => Self::WriteBytes(unescaped(parameter)?),
            "csi" => Self::WriteBytes([b"\x1b[".as_slice(), &unescaped(parameter)?].concat()),
            "esc" => Self::WriteBytes([b"\x1b".as_slice(), &unescaped(parameter)?].concat()),
            "cursor_key" => {
                let (normal, application) = parameter.split_once(',')?;
                Self::WriteCursorKey {
                    normal: unescaped(normal)?,
                    application: unescaped(application)?,
                }
            }
            "write_screen_file" => Self::WriteFile(written(WrittenPart::Everything, parameter)?),
            "write_scrollback_file" => {
                Self::WriteFile(written(WrittenPart::Scrollback, parameter)?)
            }
            "write_selection_file" => Self::WriteFile(written(WrittenPart::Selection, parameter)?),
            "increase_font_size" => Self::IncreaseFontSize(number_or_one()?),
            "decrease_font_size" => Self::DecreaseFontSize(number_or_one()?),
            "set_font_size" => Self::SetFontSize(number()?),
            "reset_font_size" => Self::ResetFontSize,
            "start_search" => Self::OpenFind,
            "search_selection" => Self::FindSelection,
            "search" => Self::FindText(parameter.to_owned()),
            // Ghostty's next goes up the scrollback, where this app's goes down.
            "navigate_search" => Self::StepFind(match parameter {
                "next" => CycleDirection::Previous,
                "previous" => CycleDirection::Next,
                _ => return None,
            }),
            "end_search" => Self::CloseFind,
            "toggle_mouse_reporting" => Self::ToggleMouseReporting,
            "toggle_secure_input" if cfg!(target_os = "macos") => Self::ToggleSecureEntry,
            "end_key_sequence" => Self::EndKeySequence,
            "activate_key_table" | "activate_key_table_once" => Self::ActivateKeyTable {
                name: parameter.to_owned(),
                is_one_shot: name.ends_with("once"),
            },
            "deactivate_key_table" => Self::DeactivateKeyTable,
            "deactivate_all_key_tables" => Self::DeactivateAllKeyTables,
            "ignore" => Self::Ignore,
            "new_tab" => Self::InWindow(WindowAction::NewTab),
            "close_surface" => Self::InWindow(WindowAction::ClosePane),
            "close_tab" => match parameter {
                "" | "this" => Self::InWindow(WindowAction::CloseTab),
                "other" | "right" => Self::NotInThisApp,
                _ => return None,
            },
            "next_tab" => Self::InWindow(WindowAction::StepTab(CycleDirection::Next)),
            "previous_tab" => Self::InWindow(WindowAction::StepTab(CycleDirection::Previous)),
            "goto_tab" => Self::InWindow(WindowAction::ShowTab(parameter.trim().parse().ok()?)),
            "last_tab" => Self::InWindow(WindowAction::ShowLastTab),
            "move_tab" => Self::InWindow(WindowAction::MoveTab(parameter.trim().parse().ok()?)),
            "set_tab_title" => Self::InWindow(WindowAction::SetTabTitle(parameter.to_owned())),
            "prompt_tab_title" => Self::InWindow(WindowAction::RenameTab),
            "new_split" => match parameter {
                "right" => Self::InWindow(WindowAction::SplitPane(Some(SplitAxis::Horizontal))),
                "down" => Self::InWindow(WindowAction::SplitPane(Some(SplitAxis::Vertical))),
                "" | "auto" => Self::InWindow(WindowAction::SplitPane(None)),
                "left" | "up" => Self::NotInThisApp,
                _ => return None,
            },
            "goto_split" => Self::InWindow(match parameter {
                "next" => WindowAction::StepPane(CycleDirection::Next),
                "previous" => WindowAction::StepPane(CycleDirection::Previous),
                direction => WindowAction::FocusPaneBeside(pane_direction(direction)?),
            }),
            "resize_split" => {
                let (direction, points) = parameter.split_once(',')?;
                Self::InWindow(WindowAction::ResizePane {
                    direction: pane_direction(direction)?,
                    points: points.trim().parse().ok()?,
                })
            }
            "equalize_splits" => Self::InWindow(WindowAction::EqualizePanes),
            "toggle_command_palette" => Self::InWindow(WindowAction::CommandPalette),
            "toggle_fullscreen" => Self::InWindow(WindowAction::FullScreen),
            "toggle_maximize" => Self::InWindow(WindowAction::Zoom),
            "toggle_visibility" if cfg!(target_os = "macos") => {
                Self::InWindow(WindowAction::HideApp)
            }
            "open_config" => Self::InWindow(WindowAction::Settings),
            "reload_config" => Self::InWindow(WindowAction::RereadGhosttyFile),
            "quit" => Self::InWindow(WindowAction::Quit),
            _ if NOT_IN_THIS_APP.contains(&name) => Self::NotInThisApp,
            _ => return None,
        })
    }

    /// Only one pane can have the keyboard a find bar takes, and a key pressed
    /// once opens one tab, not one for each pane.
    pub(crate) fn acts_once(&self) -> bool {
        matches!(
            self,
            Self::OpenFind | Self::FindSelection | Self::InWindow(_)
        )
    }
}

fn adjustment(name: &str) -> Option<Adjustment> {
    Some(match name {
        "left" => Adjustment::Left,
        "right" => Adjustment::Right,
        "up" => Adjustment::Up,
        "down" => Adjustment::Down,
        "page_up" => Adjustment::PageUp,
        "page_down" => Adjustment::PageDown,
        "home" => Adjustment::Home,
        "end" => Adjustment::End,
        "beginning_of_line" => Adjustment::BeginningOfLine,
        "end_of_line" => Adjustment::EndOfLine,
        _ => return None,
    })
}

/// `copy`, `paste` or `open`, then the format where it is not plain text.
fn written(part: WrittenPart, parameter: &str) -> Option<WrittenFile> {
    let (then, format) = parameter.split_once(',').unwrap_or((parameter, "plain"));
    Some(WrittenFile {
        part,
        format: match format {
            "plain" => Format::Plain,
            "vt" => Format::Vt,
            "html" => Format::Html,
            _ => return None,
        },
        then: match then {
            "copy" => FileUse::CopyPath,
            "paste" => FileUse::PastePath,
            "open" => FileUse::Open,
            _ => return None,
        },
    })
}

/// A Zig string literal's body, as Ghostty reads `text:` and its kin.
fn unescaped(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        match chars.next()? {
            'n' => bytes.push(b'\n'),
            'r' => bytes.push(b'\r'),
            't' => bytes.push(b'\t'),
            '\\' => bytes.push(b'\\'),
            '\'' => bytes.push(b'\''),
            '"' => bytes.push(b'"'),
            'x' => {
                let hex: String = chars.by_ref().take(2).collect();
                bytes.push(u8::from_str_radix(&hex, 16).ok()?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                let scalar = char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?;
                let mut buffer = [0; 4];
                bytes.extend_from_slice(scalar.encode_utf8(&mut buffer).as_bytes());
            }
            _ => return None,
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use multishell_core::model::tabs::PaneDirection;

    use super::*;

    #[test]
    fn text_csi_and_esc_write_their_escapes_as_bytes() {
        assert_eq!(
            KeybindAction::parse(r"text:\x15"),
            Some(KeybindAction::WriteBytes(vec![0x15]))
        );
        assert_eq!(
            KeybindAction::parse("csi:A"),
            Some(KeybindAction::WriteBytes(b"\x1b[A".to_vec()))
        );
        assert_eq!(
            KeybindAction::parse("esc:b"),
            Some(KeybindAction::WriteBytes(b"\x1bb".to_vec()))
        );
        assert_eq!(
            KeybindAction::parse(r"text:\u{e9}\n"),
            Some(KeybindAction::WriteBytes("é\n".as_bytes().to_vec()))
        );
    }

    #[test]
    fn a_numeric_parameter_is_read_and_a_missing_one_has_its_default() {
        assert_eq!(
            KeybindAction::parse("jump_to_prompt:-1"),
            Some(KeybindAction::JumpToPrompt(-1))
        );
        assert_eq!(
            KeybindAction::parse("increase_font_size"),
            Some(KeybindAction::IncreaseFontSize(1.0))
        );
        assert_eq!(KeybindAction::parse("scroll_page_fractional"), None);
    }

    #[test]
    fn a_name_or_parameter_ghostty_has_not_is_refused() {
        for refused in [
            r"text:\q",
            "make_tea",
            "adjust_selection:sideways",
            "navigate_search",
            "write_screen_file:burn",
            "write_screen_file:copy,pdf",
            "copy_to_clipboard:pdf",
            "cursor_key:one",
            "close_tab:every",
            "new_split:sideways",
            "goto_split",
            "goto_tab:last",
            "move_tab",
            "resize_split:up",
            "resize_split:up,-1",
            "unbind",
        ] {
            assert_eq!(KeybindAction::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_split_is_named_by_the_way_it_lies_under_either_of_ghosttys_names() {
        let up = KeybindAction::InWindow(WindowAction::FocusPaneBeside(PaneDirection::Up));
        assert_eq!(KeybindAction::parse("goto_split:up"), Some(up.clone()));
        assert_eq!(KeybindAction::parse("goto_split:top"), Some(up));
    }

    #[test]
    fn hiding_the_app_is_for_macos_alone() {
        let hides = KeybindAction::InWindow(WindowAction::HideApp);
        let parsed = KeybindAction::parse("toggle_visibility");
        assert_eq!(parsed == Some(hides), cfg!(target_os = "macos"));
    }

    #[test]
    fn an_action_of_ghosttys_with_nothing_for_it_here_is_still_read() {
        assert_eq!(
            KeybindAction::parse("toggle_quick_terminal"),
            Some(KeybindAction::NotInThisApp)
        );
    }

    #[test]
    fn ghosttys_next_match_is_the_one_up_the_scrollback() {
        assert_eq!(
            KeybindAction::parse("navigate_search:next"),
            Some(KeybindAction::StepFind(CycleDirection::Previous))
        );
    }

    #[test]
    fn a_written_file_is_plain_text_unless_its_format_is_named() {
        let file =
            |part, format, then| Some(KeybindAction::WriteFile(WrittenFile { part, format, then }));
        assert_eq!(
            KeybindAction::parse("write_screen_file:paste"),
            file(WrittenPart::Everything, Format::Plain, FileUse::PastePath)
        );
        assert_eq!(
            KeybindAction::parse("write_selection_file:open,html"),
            file(WrittenPart::Selection, Format::Html, FileUse::Open)
        );
    }
}
