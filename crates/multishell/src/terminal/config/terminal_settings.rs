use std::path::Path;
use std::time::Duration;

use libghostty_vt::color::{Palette, Rgb};
use libghostty_vt::key::OptionAsAlt;
use multishell_daemon::{ColorReports, DEFAULT_IMAGE_STORAGE_LIMIT, TerminalRules};

use super::allow_list;
use super::bold_color::BoldColor;
use super::cell_adjustment::CellAdjustment;
use super::clipboard_access::ClipboardAccess;
use super::config_files;
use super::config_line;
use super::copy_on_select::CopyOnSelect;
use super::cursor_shape::CursorShape;
use super::keybinds::Keybinds;
use super::middle_click_action::MiddleClickAction;
use super::mouse_shift_capture::MouseShiftCapture;
use super::padding::Padding;
use super::right_click_action::RightClickAction;
use super::scroll_multiplier::ScrollMultiplier;
use super::scroll_to_bottom::ScrollToBottom;
use super::setting::Setting;
use super::shell_integration_features::ShellIntegrationFeatures;
use super::value::parse_bool;

/// The user's Ghostty configuration as a pane honours it: this app's defaults, then
/// each allowed line in order. See Docs/design/terminals/engine-and-config.md.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TerminalSettings {
    pub(crate) cursor_shape: CursorShape,
    pub(crate) cursor_blinks: Option<bool>,
    pub(crate) cursor_color: Option<Rgb>,
    pub(crate) cursor_text: Option<Rgb>,
    pub(crate) cursor_click_to_move: bool,
    pub(crate) background: Option<Rgb>,
    pub(crate) foreground: Option<Rgb>,
    pub(crate) palette: [Option<Rgb>; 256],
    pub(crate) selection_background: Option<Rgb>,
    pub(crate) selection_foreground: Option<Rgb>,
    pub(crate) bold_color: Option<BoldColor>,
    pub(crate) faint_opacity: f32,
    pub(crate) minimum_contrast: f32,
    pub(crate) padding_x: Padding,
    pub(crate) padding_y: Padding,
    pub(crate) adjust_cell_width: Option<CellAdjustment>,
    pub(crate) adjust_cell_height: Option<CellAdjustment>,
    /// The first is the face; later ones fill in characters it lacks.
    pub(crate) font_families: Vec<String>,
    pub(crate) font_features: Vec<(String, u32)>,
    pub(crate) scrollback_bytes: Option<usize>,
    pub(crate) scrollback_lines: Option<usize>,
    pub(crate) image_storage_limit: u32,
    /// `grapheme-width-method`: a joined emoji takes the cells Unicode gives
    /// it, not those of its parts.
    pub(crate) joins_graphemes: bool,
    pub(crate) color_reports: ColorReports,
    /// `vt-kam-allowed`: a program may stop the keyboard (ANSI mode 2).
    pub(crate) programs_may_lock_keyboard: bool,
    pub(crate) copy_on_select: CopyOnSelect,
    pub(crate) clipboard_read: ClipboardAccess,
    pub(crate) clipboard_write: ClipboardAccess,
    pub(crate) clipboard_paste_protection: bool,
    pub(crate) clipboard_paste_bracketed_safe: bool,
    pub(crate) clipboard_trim_trailing_spaces: bool,
    pub(crate) option_as_alt: OptionAsAlt,
    pub(crate) auto_secure_input: bool,
    pub(crate) mouse_hide_while_typing: bool,
    pub(crate) mouse_reporting: bool,
    pub(crate) mouse_shift_capture: MouseShiftCapture,
    pub(crate) mouse_scroll_multiplier: ScrollMultiplier,
    pub(crate) middle_click_action: MiddleClickAction,
    pub(crate) right_click_action: RightClickAction,
    pub(crate) click_repeat_interval: Option<Duration>,
    pub(crate) focus_follows_mouse: bool,
    pub(crate) link_url: bool,
    pub(crate) selection_clear_on_typing: bool,
    pub(crate) selection_word_chars: Option<Vec<char>>,
    pub(crate) shows_scrollbar: bool,
    pub(crate) scroll_to_bottom: ScrollToBottom,
    pub(crate) title_report: bool,
    pub(crate) enquiry_response: String,
    /// `None` for the terminal's own name, which the session's host gives it.
    pub(crate) term: Option<String>,
    pub(crate) shell_integration_features: ShellIntegrationFeatures,
    pub(crate) keybinds: Keybinds,
    /// A program failing within this of its start has its pane say so.
    pub(crate) abnormal_exit_runtime: Duration,
}

const DEFAULT_ABNORMAL_EXIT_RUNTIME: Duration = Duration::from_millis(250);
const DEFAULT_SCROLLBACK_BYTES: usize = 50_000_000;

impl Default for TerminalSettings {
    /// Ghostty's defaults, except where this app picks its own: a blinking
    /// block, padding of 8 by 6, and no selection clipboard on a Mac.
    fn default() -> Self {
        let mac = cfg!(target_os = "macos");
        Self {
            cursor_shape: CursorShape::Block,
            cursor_blinks: Some(true),
            cursor_color: None,
            cursor_text: None,
            cursor_click_to_move: true,
            background: None,
            foreground: None,
            palette: [None; 256],
            selection_background: None,
            selection_foreground: None,
            bold_color: None,
            faint_opacity: 0.5,
            minimum_contrast: 1.0,
            padding_x: Padding::even(8.0),
            padding_y: Padding::even(6.0),
            adjust_cell_width: None,
            adjust_cell_height: None,
            font_families: Vec::new(),
            font_features: Vec::new(),
            scrollback_bytes: Some(DEFAULT_SCROLLBACK_BYTES),
            scrollback_lines: None,
            image_storage_limit: DEFAULT_IMAGE_STORAGE_LIMIT,
            joins_graphemes: true,
            color_reports: ColorReports::default(),
            programs_may_lock_keyboard: false,
            copy_on_select: CopyOnSelect::platform_default(),
            clipboard_read: ClipboardAccess::Ask,
            clipboard_write: ClipboardAccess::Allow,
            clipboard_paste_protection: true,
            clipboard_paste_bracketed_safe: true,
            clipboard_trim_trailing_spaces: true,
            option_as_alt: OptionAsAlt::False,
            auto_secure_input: true,
            mouse_hide_while_typing: false,
            mouse_reporting: true,
            mouse_shift_capture: MouseShiftCapture::False,
            mouse_scroll_multiplier: ScrollMultiplier::default(),
            middle_click_action: if mac {
                MiddleClickAction::ClipboardPaste
            } else {
                MiddleClickAction::PrimaryPaste
            },
            right_click_action: RightClickAction::ContextMenu,
            click_repeat_interval: None,
            focus_follows_mouse: false,
            link_url: true,
            selection_clear_on_typing: true,
            selection_word_chars: None,
            shows_scrollbar: true,
            scroll_to_bottom: ScrollToBottom::default(),
            title_report: false,
            enquiry_response: String::new(),
            term: None,
            shell_integration_features: ShellIntegrationFeatures::default(),
            keybinds: Keybinds::default(),
            abnormal_exit_runtime: DEFAULT_ABNORMAL_EXIT_RUNTIME,
        }
    }
}

impl TerminalSettings {
    /// The user's files, found and read as Ghostty does; a key outside the allow
    /// list or a line Ghostty would refuse costs only that line.
    pub(crate) fn load(home: &Path, xdg_config_home: Option<&Path>) -> Self {
        let files = config_files::default_files(home, xdg_config_home);
        Self::from_settings(&config_files::settings(&files, home))
    }

    pub(crate) fn from_settings(settings: &[Setting]) -> Self {
        let mut result = Self::default();
        for setting in settings.iter().filter(|s| allow_list::is_allowed(&s.key)) {
            result.apply(&setting.key, &setting.value);
        }
        result
    }

    /// What the daemon's terminal, which answers programs, is to go by.
    pub(crate) fn told_to_programs(&self, is_on_this_machine: bool) -> TerminalRules {
        TerminalRules {
            image_storage_limit: self.image_storage_limit,
            reads_named_images: is_on_this_machine,
            joins_graphemes: self.joins_graphemes,
            color_reports: self.color_reports,
        }
    }

    /// An empty value puts the key back to its default, as in Ghostty.
    fn apply(&mut self, key: &str, value: &str) -> Option<()> {
        let defaults = Self::default();
        let empty = value.is_empty();
        macro_rules! set {
            ($field:ident, $parsed:expr) => {
                self.$field = if empty { defaults.$field } else { $parsed }
            };
        }
        match key {
            "cursor-style" => set!(cursor_shape, CursorShape::parse(value)?),
            "cursor-style-blink" => set!(cursor_blinks, Some(parse_bool(value)?)),
            "cursor-color" => set!(cursor_color, Some(Rgb::parse(value).ok()?)),
            "cursor-text" => set!(cursor_text, Some(Rgb::parse(value).ok()?)),
            "cursor-click-to-move" => set!(cursor_click_to_move, parse_bool(value)?),
            "background" => set!(background, Some(Rgb::parse(value).ok()?)),
            "foreground" => set!(foreground, Some(Rgb::parse(value).ok()?)),
            "palette" => {
                if empty {
                    self.palette = defaults.palette;
                } else {
                    let (index, color) = Palette::parse_palette_entry(value).ok()?;
                    self.palette[usize::from(index.0)] = Some(color);
                }
            }
            "selection-background" => set!(selection_background, Some(Rgb::parse(value).ok()?)),
            "selection-foreground" => set!(selection_foreground, Some(Rgb::parse(value).ok()?)),
            "bold-color" => set!(bold_color, Some(BoldColor::parse(value)?)),
            "faint-opacity" => set!(faint_opacity, unit_interval(value)?),
            "minimum-contrast" => set!(minimum_contrast, contrast_ratio(value)?),
            "window-padding-x" => set!(padding_x, Padding::parse(value)?),
            "window-padding-y" => set!(padding_y, Padding::parse(value)?),
            "adjust-cell-width" => set!(adjust_cell_width, Some(CellAdjustment::parse(value)?)),
            "adjust-cell-height" => set!(adjust_cell_height, Some(CellAdjustment::parse(value)?)),
            "font-family" => {
                let family = config_line::unquoted(value);
                if family.is_empty() {
                    self.font_families.clear();
                } else {
                    self.font_families.push(family.to_owned());
                }
            }
            "font-feature" => {
                if empty {
                    self.font_features.clear();
                } else {
                    self.font_features.extend(font_features(value));
                }
            }
            "scrollback-limit" | "scrollback-limit-bytes" => set!(scrollback_bytes, limit(value)?),
            "scrollback-limit-lines" => set!(scrollback_lines, limit(value)?),
            "image-storage-limit" => set!(image_storage_limit, value.parse().ok()?),
            "grapheme-width-method" => set!(
                joins_graphemes,
                match value {
                    "unicode" => true,
                    "legacy" => false,
                    _ => return None,
                }
            ),
            "osc-color-report-format" => set!(color_reports, color_reports(value)?),
            "vt-kam-allowed" => set!(programs_may_lock_keyboard, parse_bool(value)?),
            "copy-on-select" => self.copy_on_select = CopyOnSelect::parse(value)?,
            "clipboard-read" => set!(clipboard_read, ClipboardAccess::parse(value)?),
            "clipboard-write" => set!(clipboard_write, ClipboardAccess::parse(value)?),
            "clipboard-paste-protection" => set!(clipboard_paste_protection, parse_bool(value)?),
            "clipboard-paste-bracketed-safe" => {
                set!(clipboard_paste_bracketed_safe, parse_bool(value)?)
            }
            "clipboard-trim-trailing-spaces" => {
                set!(clipboard_trim_trailing_spaces, parse_bool(value)?)
            }
            "macos-option-as-alt" => set!(option_as_alt, option_as_alt(value)?),
            "macos-auto-secure-input" => set!(auto_secure_input, parse_bool(value)?),
            "mouse-hide-while-typing" => set!(mouse_hide_while_typing, parse_bool(value)?),
            "mouse-reporting" => set!(mouse_reporting, parse_bool(value)?),
            "mouse-shift-capture" => set!(mouse_shift_capture, MouseShiftCapture::parse(value)?),
            "mouse-scroll-multiplier" => set!(
                mouse_scroll_multiplier,
                ScrollMultiplier::parse(value, self.mouse_scroll_multiplier)?
            ),
            "middle-click-action" => set!(middle_click_action, MiddleClickAction::parse(value)?),
            "right-click-action" => set!(right_click_action, RightClickAction::parse(value)?),
            "click-repeat-interval" => set!(
                click_repeat_interval,
                match value.parse::<u64>().ok()? {
                    0 => None,
                    milliseconds => Some(Duration::from_millis(milliseconds)),
                }
            ),
            "focus-follows-mouse" => set!(focus_follows_mouse, parse_bool(value)?),
            "link-url" => set!(link_url, parse_bool(value)?),
            "selection-clear-on-typing" => set!(selection_clear_on_typing, parse_bool(value)?),
            "selection-word-chars" => set!(selection_word_chars, Some(value.chars().collect())),
            "scrollbar" => set!(
                shows_scrollbar,
                match value {
                    "system" => true,
                    "never" => false,
                    _ => return None,
                }
            ),
            "scroll-to-bottom" => set!(
                scroll_to_bottom,
                ScrollToBottom::parse(value, self.scroll_to_bottom)?
            ),
            "title-report" => set!(title_report, parse_bool(value)?),
            "enquiry-response" => self.enquiry_response = value.to_owned(),
            "term" => set!(term, Some(value.to_owned())),
            "shell-integration-features" => set!(
                shell_integration_features,
                ShellIntegrationFeatures::parse(value, self.shell_integration_features)?
            ),
            "abnormal-command-exit-runtime" => set!(
                abnormal_exit_runtime,
                Duration::from_millis(value.parse::<u32>().ok()?.into())
            ),
            "keybind" => {
                if empty {
                    self.keybinds = defaults.keybinds;
                } else {
                    self.keybinds.apply(value)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// A count, or `unlimited` for none.
fn limit(value: &str) -> Option<Option<usize>> {
    match value {
        "unlimited" => Some(None),
        _ => value.parse().ok().map(Some),
    }
}

fn unit_interval(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .map(|n| n.clamp(0.0, 1.0))
}

fn contrast_ratio(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .map(|n| n.clamp(1.0, 21.0))
}

fn color_reports(value: &str) -> Option<ColorReports> {
    match value {
        "none" => Some(ColorReports::None),
        "8-bit" => Some(ColorReports::EightBit),
        "16-bit" => Some(ColorReports::SixteenBit),
        _ => None,
    }
}

fn option_as_alt(value: &str) -> Option<OptionAsAlt> {
    match value {
        "true" => Some(OptionAsAlt::True),
        "false" => Some(OptionAsAlt::False),
        "left" => Some(OptionAsAlt::Left),
        "right" => Some(OptionAsAlt::Right),
        _ => None,
    }
}

/// `calt`, `-calt`, `+calt`, `calt=0` or `ss01=2`.
/// A comma list, as Ghostty reads it; a setting it cannot read costs only itself.
fn font_features(value: &str) -> Vec<(String, u32)> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .filter_map(font_feature)
        .collect()
}

/// `feat`, `+feat`, `feat on` and `feat=1` turn a feature on; `-feat`,
/// `feat off` and `feat=0` off; `feat=2` or `feat 2` set it. Quotes are allowed.
fn font_feature(item: &str) -> Option<(String, u32)> {
    let (is_off, rest) = match item.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, item.strip_prefix('+').unwrap_or(item)),
    };
    let rest = rest.trim_start();
    let (tag, after) = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let inner = &rest[1..];
            let end = inner.find(quote)?;
            (&inner[..end], &inner[end + 1..])
        }
        _ => {
            let end = rest
                .find(|it: char| it == '=' || it.is_whitespace())
                .unwrap_or(rest.len());
            (&rest[..end], &rest[end..])
        }
    };
    let after = after.trim();
    let after = after.strip_prefix('=').map_or(after, str::trim_start);
    let setting = match (is_off, after) {
        (true, "") => 0,
        (true, _) => return None,
        (false, "" | "on") => 1,
        (false, "off") => 0,
        (false, number) => number.parse().ok()?,
    };
    (tag.len() == 4 && tag.is_ascii()).then(|| (tag.to_owned(), setting))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(lines: &[(&str, &str)]) -> TerminalSettings {
        let settings: Vec<Setting> = lines
            .iter()
            .map(|(key, value)| Setting::new(key, value))
            .collect();
        TerminalSettings::from_settings(&settings)
    }

    #[test]
    fn the_users_file_comes_after_the_defaults_so_a_key_in_both_is_theirs() {
        assert_eq!(
            settings(&[("window-padding-x", "24")]).padding_x,
            Padding::even(24.0)
        );
    }

    #[test]
    fn a_later_line_wins_over_an_earlier_one() {
        assert_eq!(
            settings(&[("cursor-style", "bar"), ("cursor-style", "underline")]).cursor_shape,
            CursorShape::Underline
        );
    }

    #[test]
    fn a_key_outside_the_allow_list_is_dropped() {
        let read = settings(&[("command", "/bin/dash"), ("env", "A=1"), ("term", "x")]);
        assert_eq!(read.term.as_deref(), Some("x"));
        assert_eq!(settings(&[("term", "x"), ("term", "")]).term, None);
        assert_eq!(read, settings(&[("term", "x")]));
    }

    #[test]
    fn a_bad_line_costs_only_that_line() {
        let read = settings(&[
            ("cursor-style", "triangle"),
            ("cursor-style", "bar"),
            ("cursor-style", "wobbly"),
        ]);
        assert_eq!(read.cursor_shape, CursorShape::Bar);
    }

    #[test]
    fn an_empty_value_puts_the_key_back_to_its_default() {
        assert_eq!(
            settings(&[("cursor-style", "bar"), ("cursor-style", "")]).cursor_shape,
            CursorShape::Block
        );
    }

    #[test]
    fn a_key_written_in_capitals_is_refused_as_ghostty_refuses_it() {
        assert_eq!(
            settings(&[("COPY-ON-SELECT", "both")]).copy_on_select,
            CopyOnSelect::platform_default()
        );
    }

    #[test]
    fn copy_on_select_true_names_a_clipboard_this_platform_has() {
        let read = settings(&[("copy-on-select", "true")]).copy_on_select;
        if cfg!(target_os = "macos") {
            assert_eq!(read, CopyOnSelect::Clipboard);
        } else {
            assert_eq!(read, CopyOnSelect::Primary);
        }
        assert_eq!(
            settings(&[("copy-on-select", "both")]).copy_on_select,
            CopyOnSelect::Both
        );
    }

    #[test]
    fn a_copy_on_select_with_a_trailing_no_break_space_is_refused() {
        assert_eq!(
            settings(&[("copy-on-select", "true\u{00A0}")]).copy_on_select,
            CopyOnSelect::platform_default()
        );
    }

    #[test]
    fn a_middle_click_pastes_the_clipboard_on_a_mac_unless_the_users_file_says_otherwise() {
        if cfg!(target_os = "macos") {
            assert_eq!(
                TerminalSettings::default().middle_click_action,
                MiddleClickAction::ClipboardPaste
            );
        }
        assert_eq!(
            settings(&[("middle-click-action", "primary-paste")]).middle_click_action,
            MiddleClickAction::PrimaryPaste
        );
    }

    #[test]
    fn a_user_can_turn_off_secure_input_at_password_prompts() {
        assert!(!settings(&[("macos-auto-secure-input", "false")]).auto_secure_input);
    }

    #[test]
    fn what_a_program_is_told_and_may_do_is_read_in_ghosttys_words() {
        let read = settings(&[
            ("grapheme-width-method", "legacy"),
            ("osc-color-report-format", "8-bit"),
            ("osc-color-report-format", "24-bit"),
            ("vt-kam-allowed", "true"),
        ]);
        let told = read.told_to_programs(true);
        assert!(!told.joins_graphemes && read.programs_may_lock_keyboard);
        assert_eq!(told.color_reports, ColorReports::EightBit);
        let defaults = TerminalSettings::default().told_to_programs(true);
        assert!(defaults.joins_graphemes);
        assert_eq!(defaults.color_reports, ColorReports::SixteenBit);
    }

    #[test]
    fn palette_entries_set_one_colour_each() {
        let read = settings(&[("palette", "1=#ff0000"), ("palette", "0x10=blue")]);
        assert_eq!(read.palette[1], Some(Rgb { r: 255, g: 0, b: 0 }));
        assert_eq!(read.palette[16], Some(Rgb { r: 0, g: 0, b: 255 }));
        assert_eq!(read.palette[2], None);
    }

    #[test]
    fn padding_takes_one_or_two_numbers() {
        let read = settings(&[("window-padding-x", "4,10"), ("window-padding-y", "2")]);
        assert_eq!(
            read.padding_x,
            Padding {
                start: 4.0,
                end: 10.0
            }
        );
        assert_eq!(read.padding_y, Padding::even(2.0));
    }

    #[test]
    fn scroll_multipliers_are_read_whole_or_per_device() {
        let read = settings(&[("mouse-scroll-multiplier", "precision:0.5,discrete:2")]);
        assert_eq!(
            read.mouse_scroll_multiplier,
            ScrollMultiplier {
                precision: 0.5,
                discrete: 2.0
            }
        );
        let both = settings(&[("mouse-scroll-multiplier", "5")]);
        assert_eq!(both.mouse_scroll_multiplier.precision, 5.0);
    }

    #[test]
    fn each_font_family_line_adds_a_fallback_and_an_empty_one_starts_over() {
        let read = settings(&[
            ("font-family", "Old Mono"),
            ("font-family", "\"\""),
            ("font-family", "\"Fira Code\""),
            ("font-family", "Symbols"),
        ]);
        assert_eq!(read.font_families, ["Fira Code", "Symbols"]);
    }

    #[test]
    fn font_features_are_read_in_each_of_ghosttys_forms() {
        let read = settings(&[
            ("font-feature", "-calt"),
            ("font-feature", "ss01"),
            ("font-feature", "cv01=2"),
            ("font-feature", "toolong"),
        ]);
        assert_eq!(
            read.font_features,
            [
                ("calt".to_owned(), 0),
                ("ss01".to_owned(), 1),
                ("cv01".to_owned(), 2)
            ]
        );
    }

    #[test]
    fn a_comma_list_of_font_features_sets_each_as_ghostty_reads_it() {
        let read = settings(&[
            ("font-feature", "-calt, -liga, -dlig"),
            (
                "font-feature",
                "\"ss02\" on, 'zero' off, cv03 = 3, cv04 4, +ss05",
            ),
        ]);
        assert_eq!(
            read.font_features,
            [
                ("calt".to_owned(), 0),
                ("liga".to_owned(), 0),
                ("dlig".to_owned(), 0),
                ("ss02".to_owned(), 1),
                ("zero".to_owned(), 0),
                ("cv03".to_owned(), 3),
                ("cv04".to_owned(), 4),
                ("ss05".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn the_older_scrollback_limit_name_still_sets_the_byte_limit() {
        assert_eq!(
            settings(&[("scrollback-limit", "1000")]).scrollback_bytes,
            Some(1000)
        );
        assert_eq!(
            settings(&[("scrollback-limit-bytes", "unlimited")]).scrollback_bytes,
            None
        );
    }
}
