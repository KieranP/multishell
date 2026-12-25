use std::path::Path;
use std::time::Duration;

use libghostty_vt::color::{Palette, Rgb};
use libghostty_vt::key::OptionAsAlt;
use multishell_core::shared::terminal::{
    ColorReports, DEFAULT_CLIPBOARD_WRITE_LIMIT, DEFAULT_IMAGE_STORAGE_LIMIT,
    DEFAULT_SCROLLBACK_BYTES, TerminalRules,
};

use super::background_image::BackgroundImage;
use super::bold_color::BoldColor;
use super::cell_color::CellColor;
use super::clipboard_access::ClipboardAccess;
use super::config_files;
use super::copy_on_select::CopyOnSelect;
use super::copy_replacements::CopyReplacements;
use super::cursor_shape::CursorShape;
use super::font_settings::FontSettings;
use super::key_remaps::KeyRemaps;
use super::keybinds::Keybinds;
use super::metric_adjustments::MetricAdjustments;
use super::middle_click_action::MiddleClickAction;
use super::mouse_shift_capture::MouseShiftCapture;
use super::padding::Padding;
use super::padding_balance::PaddingBalance;
use super::padding_color::PaddingColor;
use super::right_click_action::RightClickAction;
use super::scroll_multiplier::ScrollMultiplier;
use super::scroll_to_bottom::ScrollToBottom;
use super::setting::Setting;
use super::shell_integration_features::ShellIntegrationFeatures;
use super::string_escapes::unescaped_characters;
use super::value::{finite_number, parse_bool, whole_number};

/// The user's Ghostty configuration as a pane honours it: this app's defaults, then
/// each line whose key it reads, in order. See docs/design/terminals/engine-and-config.md.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalSettings {
    pub cursor_shape: CursorShape,
    pub cursor_blinks: Option<bool>,
    pub cursor_color: Option<Rgb>,
    pub cursor_text: Option<CellColor>,
    pub cursor_opacity: f32,
    pub cursor_click_to_move: bool,
    pub background: Option<Rgb>,
    pub foreground: Option<Rgb>,
    pub palette: [Option<Rgb>; 256],
    pub selection_background: Option<Rgb>,
    pub selection_foreground: Option<CellColor>,
    pub background_opacity: f32,
    /// Whether a background a program sets is as see-through as the pane's.
    pub has_opacity_in_cells: bool,
    pub background_image: BackgroundImage,
    /// The 240 colours past the theme's 16 are mixed from those.
    pub generates_palette: bool,
    /// Whether a light theme's mixed colours run light to dark.
    pub is_palette_harmonious: bool,
    pub bold_color: Option<BoldColor>,
    pub faint_opacity: f32,
    pub minimum_contrast: f32,
    pub padding_x: Padding,
    pub padding_y: Padding,
    pub padding_balance: PaddingBalance,
    pub padding_color: PaddingColor,
    pub font: FontSettings,
    pub adjustments: MetricAdjustments,
    /// `usize::MAX` is no limit, as libghostty has it: its `None` is a default of one page.
    pub scrollback_bytes: usize,
    pub scrollback_lines: Option<usize>,
    pub compresses_scrollback: bool,
    pub image_storage_limit: u32,
    /// `grapheme-width-method`: a joined emoji takes the cells Unicode gives
    /// it, not those of its parts.
    pub joins_graphemes: bool,
    pub color_reports: ColorReports,
    /// `vt-kam-allowed`: a program may stop the keyboard (ANSI mode 2).
    pub programs_may_lock_keyboard: bool,
    pub copy_on_select: CopyOnSelect,
    pub clipboard_read: ClipboardAccess,
    pub clipboard_write: ClipboardAccess,
    /// `usize::MAX` is no limit, as libghostty has it.
    pub clipboard_write_limit: usize,
    pub copy_replacements: CopyReplacements,
    pub clipboard_paste_protection: bool,
    pub clipboard_paste_bracketed_safe: bool,
    pub clipboard_trim_trailing_spaces: bool,
    /// `None` leaves it to the keyboard layout.
    pub option_as_alt: Option<OptionAsAlt>,
    pub auto_secure_input: bool,
    pub mouse_hide_while_typing: bool,
    pub mouse_reporting: bool,
    pub mouse_shift_capture: MouseShiftCapture,
    pub mouse_scroll_multiplier: ScrollMultiplier,
    pub middle_click_action: MiddleClickAction,
    pub right_click_action: RightClickAction,
    pub click_repeat_interval: Option<Duration>,
    pub focus_follows_mouse: bool,
    pub link_url: bool,
    pub link_osc8: bool,
    pub selection_clear_on_typing: bool,
    pub selection_clear_on_copy: bool,
    pub selection_word_chars: Option<Vec<char>>,
    pub scroll_to_bottom: ScrollToBottom,
    pub title_report: bool,
    pub enquiry_response: String,
    /// `None` for the terminal's own name, which the session's host gives it.
    pub term: Option<String>,
    pub shell_integration_features: ShellIntegrationFeatures,
    pub key_remaps: KeyRemaps,
    pub keybinds: Keybinds,
    /// A program failing within this of its start has its pane say so.
    pub abnormal_exit_runtime: Duration,
}

pub(crate) struct ReadSettings {
    pub(crate) settings: TerminalSettings,
    /// The lines whose value this app does not take, though Ghostty may.
    pub(crate) refused: Vec<Setting>,
}

const DEFAULT_ABNORMAL_EXIT_RUNTIME: Duration = Duration::from_millis(250);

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
            cursor_opacity: 1.0,
            cursor_click_to_move: true,
            background: None,
            foreground: None,
            palette: [None; 256],
            selection_background: None,
            selection_foreground: None,
            background_opacity: 1.0,
            has_opacity_in_cells: false,
            background_image: BackgroundImage::default(),
            generates_palette: false,
            is_palette_harmonious: false,
            bold_color: None,
            faint_opacity: 0.5,
            minimum_contrast: 1.0,
            padding_x: Padding::even(8.0),
            padding_y: Padding::even(6.0),
            padding_balance: PaddingBalance::default(),
            padding_color: PaddingColor::default(),
            font: FontSettings::default(),
            adjustments: MetricAdjustments::default(),
            scrollback_bytes: DEFAULT_SCROLLBACK_BYTES,
            scrollback_lines: None,
            compresses_scrollback: true,
            image_storage_limit: DEFAULT_IMAGE_STORAGE_LIMIT,
            joins_graphemes: true,
            color_reports: ColorReports::default(),
            programs_may_lock_keyboard: false,
            copy_on_select: CopyOnSelect::platform_default(),
            clipboard_read: ClipboardAccess::Ask,
            clipboard_write: ClipboardAccess::Allow,
            clipboard_write_limit: DEFAULT_CLIPBOARD_WRITE_LIMIT,
            copy_replacements: CopyReplacements::default(),
            clipboard_paste_protection: true,
            clipboard_paste_bracketed_safe: true,
            clipboard_trim_trailing_spaces: true,
            option_as_alt: None,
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
            link_osc8: true,
            selection_clear_on_typing: true,
            selection_clear_on_copy: false,
            selection_word_chars: None,
            scroll_to_bottom: ScrollToBottom::default(),
            title_report: false,
            enquiry_response: String::new(),
            term: None,
            shell_integration_features: ShellIntegrationFeatures::default(),
            key_remaps: KeyRemaps::default(),
            keybinds: Keybinds::default(),
            abnormal_exit_runtime: DEFAULT_ABNORMAL_EXIT_RUNTIME,
        }
    }
}

impl TerminalSettings {
    /// The user's files, found and read as Ghostty does; a key this app does not
    /// read or a line Ghostty would refuse costs only that line.
    pub(crate) fn load(home: &Path, xdg_config_home: Option<&Path>) -> ReadSettings {
        let files = config_files::default_files(home, xdg_config_home);
        Self::from_settings(&config_files::settings(&files, home))
    }

    pub(crate) fn from_settings(settings: &[Setting]) -> ReadSettings {
        // Parsed once, as the default keybinds take longer than a line does.
        let defaults = Self::default();
        let mut result = defaults.clone();
        let mut refused = Vec::new();
        for setting in settings {
            let is_taken = result
                .apply(&setting.key, &setting.value, &defaults)
                .is_some();
            if !is_taken && defaults.reads_key(&setting.key) {
                refused.push(setting.clone());
            }
        }
        ReadSettings {
            settings: result,
            refused,
        }
    }

    /// Every key read takes an empty value, so one that does not is Ghostty's alone.
    fn reads_key(&self, key: &str) -> bool {
        self.clone().apply(key, "", self).is_some()
    }

    /// What the daemon's terminal, which answers programs, is to go by.
    pub fn told_to_programs(&self, is_on_this_machine: bool) -> TerminalRules {
        TerminalRules {
            image_storage_limit: self.image_storage_limit,
            reads_named_images: is_on_this_machine,
            joins_graphemes: self.joins_graphemes,
            color_reports: self.color_reports,
            scrollback_bytes: self.scrollback_bytes,
            scrollback_lines: self.scrollback_lines,
            compresses_scrollback: self.compresses_scrollback,
            reports_title: self.title_report,
            enquiry_answer: self.enquiry_response.clone(),
            clipboard_write_limit: self.clipboard_write_limit,
            takes_clipboard_writes: self.clipboard_write != ClipboardAccess::Deny,
        }
    }

    /// An empty value puts the key back to its default, as in Ghostty. The keys
    /// here are all a user's file may set, `env` and `command` left off on purpose.
    fn apply(&mut self, key: &str, value: &str, defaults: &Self) -> Option<()> {
        let empty = value.is_empty();
        macro_rules! set {
            ($field:ident, $parsed:expr) => {
                if empty {
                    self.$field.clone_from(&defaults.$field)
                } else {
                    self.$field = $parsed
                }
            };
        }
        match key {
            "cursor-style" => set!(cursor_shape, CursorShape::parse(value)?),
            "cursor-style-blink" => set!(cursor_blinks, Some(parse_bool(value)?)),
            "cursor-color" => set!(cursor_color, Some(Rgb::parse(value).ok()?)),
            "cursor-text" => set!(cursor_text, Some(CellColor::parse(value)?)),
            "cursor-invert-fg-bg" => {
                if !empty && parse_bool(value)? {
                    self.cursor_text = Some(CellColor::CellBackground);
                }
            }
            "cursor-opacity" => set!(cursor_opacity, unit_interval(value)?),
            "cursor-click-to-move" => set!(cursor_click_to_move, parse_bool(value)?),
            "background" => set!(background, Some(Rgb::parse(value).ok()?)),
            "background-opacity" => set!(background_opacity, unit_interval(value)?),
            "background-opacity-cells" => set!(has_opacity_in_cells, parse_bool(value)?),
            _ if key.starts_with("background-image") => self.background_image.apply(key, value)?,
            "foreground" => set!(foreground, Some(Rgb::parse(value).ok()?)),
            "palette" => {
                if empty {
                    self.palette = defaults.palette;
                } else {
                    let (index, color) = Palette::parse_palette_entry(value).ok()?;
                    self.palette[usize::from(index.0)] = Some(color);
                }
            }
            "palette-generate" => set!(generates_palette, parse_bool(value)?),
            "palette-harmonious" => set!(is_palette_harmonious, parse_bool(value)?),
            "selection-background" => set!(selection_background, Some(Rgb::parse(value).ok()?)),
            "selection-foreground" => set!(selection_foreground, Some(CellColor::parse(value)?)),
            "selection-invert-fg-bg" => {
                if !empty && parse_bool(value)? {
                    self.selection_foreground = Some(CellColor::CellBackground);
                }
            }
            "bold-color" => set!(bold_color, Some(BoldColor::parse(value)?)),
            "faint-opacity" => set!(faint_opacity, unit_interval(value)?),
            "minimum-contrast" => set!(minimum_contrast, contrast_ratio(value)?),
            "window-padding-x" => set!(padding_x, Padding::parse(value)?),
            "window-padding-y" => set!(padding_y, Padding::parse(value)?),
            "window-padding-balance" => set!(padding_balance, PaddingBalance::parse(value)?),
            "window-padding-color" => set!(padding_color, PaddingColor::parse(value)?),
            _ if key.starts_with("font-") => self.font.apply(key, value)?,
            _ if key.starts_with("adjust-") => self.adjustments.apply(key, value)?,
            "scrollback-limit" | "scrollback-limit-bytes" => {
                set!(scrollback_bytes, limit(value)?.unwrap_or(usize::MAX))
            }
            "scrollback-limit-lines" => set!(scrollback_lines, limit(value)?),
            "scrollback-compression" => set!(compresses_scrollback, parse_bool(value)?),
            "image-storage-limit" => set!(image_storage_limit, whole_number(value)?),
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
            "clipboard-write-limit-bytes" => {
                set!(clipboard_write_limit, limit(value)?.unwrap_or(usize::MAX))
            }
            "clipboard-codepoint-map" if empty => {
                self.copy_replacements
                    .clone_from(&defaults.copy_replacements);
            }
            "clipboard-codepoint-map" => self.copy_replacements.apply(value)?,
            "clipboard-paste-protection" => set!(clipboard_paste_protection, parse_bool(value)?),
            "clipboard-paste-bracketed-safe" => {
                set!(clipboard_paste_bracketed_safe, parse_bool(value)?)
            }
            "clipboard-trim-trailing-spaces" => {
                set!(clipboard_trim_trailing_spaces, parse_bool(value)?)
            }
            "macos-option-as-alt" => set!(option_as_alt, Some(option_as_alt(value)?)),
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
                match whole_number(value)? {
                    0 => None,
                    milliseconds => Some(Duration::from_millis(milliseconds)),
                }
            ),
            "focus-follows-mouse" => set!(focus_follows_mouse, parse_bool(value)?),
            "link-url" => set!(link_url, parse_bool(value)?),
            "link-osc8" => set!(link_osc8, parse_bool(value)?),
            "selection-clear-on-typing" => set!(selection_clear_on_typing, parse_bool(value)?),
            "selection-clear-on-copy" => set!(selection_clear_on_copy, parse_bool(value)?),
            "selection-word-chars" => {
                set!(selection_word_chars, Some(unescaped_characters(value)?))
            }
            "scroll-to-bottom" => set!(scroll_to_bottom, ScrollToBottom::parse(value)?),
            "title-report" => set!(title_report, parse_bool(value)?),
            "enquiry-response" => self.enquiry_response = value.to_owned(),
            "term" => set!(term, Some(value.to_owned())),
            "shell-integration-features" => set!(
                shell_integration_features,
                ShellIntegrationFeatures::parse(value)?
            ),
            "abnormal-command-exit-runtime" => set!(
                abnormal_exit_runtime,
                Duration::from_millis(whole_number::<u32>(value)?.into())
            ),
            "key-remap" if empty => self.key_remaps.clone_from(&defaults.key_remaps),
            "key-remap" => self.key_remaps.apply(value)?,
            "keybind" => {
                if empty {
                    self.keybinds.clone_from(&defaults.keybinds);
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
        _ => whole_number(value).map(Some),
    }
}

fn unit_interval(value: &str) -> Option<f32> {
    finite_number(value).map(|number| number.clamp(0.0, 1.0))
}

fn contrast_ratio(value: &str) -> Option<f32> {
    finite_number(value).map(|number| number.clamp(1.0, 21.0))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(lines: &[(&str, &str)]) -> TerminalSettings {
        let settings: Vec<Setting> = lines
            .iter()
            .map(|(key, value)| Setting::new(key, value))
            .collect();
        TerminalSettings::from_settings(&settings).settings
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
    fn a_key_that_shapes_the_window_or_the_session_is_dropped() {
        let read = settings(&[
            ("command", "/bin/dash"),
            ("env", "A=1"),
            ("window-decoration", "none"),
            ("custom-shader", "/a.glsl"),
            ("shell-integration", "zsh"),
            ("term", "x"),
        ]);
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

    #[cfg(target_os = "macos")]
    #[test]
    fn on_a_mac_a_selection_copies_nothing_where_the_file_says_nothing_or_leaves_it_empty() {
        for written in [&[][..], &[("copy-on-select", "")]] {
            assert_eq!(settings(written).copy_on_select, CopyOnSelect::None);
        }
        let emptied = settings(&[("copy-on-select", "both"), ("copy-on-select", "")]);
        assert_eq!(emptied.copy_on_select, CopyOnSelect::None);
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
    fn word_characters_are_read_with_their_escapes_and_a_bad_escape_is_refused() {
        let key = "selection-word-chars";
        let read = |value: &str| settings(&[(key, value)]).selection_word_chars;
        assert_eq!(
            read(r#"\t '\"│\\\u{2502}\x3b"#),
            Some(vec!['\t', ' ', '\'', '"', '│', '\\', '│', ';'])
        );
        assert_eq!(read(r"\xe9"), Some(vec!['é']));
        for refused in [r"a\", r"\q", r"\x4", r"\x+4", r"\u{41", r"\u{}", r"\u41"] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_switch_takes_each_of_ghosttys_spellings_of_true_and_false() {
        for (spellings, expected) in [
            (["1", "t", "T", "true"], true),
            (["0", "f", "F", "false"], false),
        ] {
            for spelling in spellings {
                let read = settings(&[
                    ("title-report", if expected { "false" } else { "true" }),
                    ("title-report", spelling),
                    ("scroll-to-bottom", spelling),
                    ("macos-option-as-alt", spelling),
                ]);
                assert_eq!(read.title_report, expected, "{spelling}");
                let scrolls = read.scroll_to_bottom;
                assert_eq!(
                    [scrolls.on_keystroke, scrolls.on_output],
                    [expected; 2],
                    "{spelling}"
                );
                let is_an_option_as_alt = matches!(spelling, "true" | "false");
                assert_eq!(read.option_as_alt.is_some(), is_an_option_as_alt);
            }
        }
        assert!(!settings(&[("title-report", "TRUE")]).title_report);
    }

    #[test]
    fn a_later_line_of_flags_starts_again_from_ghosttys_defaults() {
        let read = settings(&[
            ("scroll-to-bottom", "no-keystroke"),
            ("scroll-to-bottom", "output"),
        ]);
        assert!(read.scroll_to_bottom.on_keystroke);
        assert!(read.scroll_to_bottom.on_output);
        let read = settings(&[
            ("shell-integration-features", "no-title"),
            ("shell-integration-features", "sudo"),
        ]);
        let once = settings(&[("shell-integration-features", "sudo")]);
        assert_eq!(
            read.shell_integration_features,
            once.shell_integration_features
        );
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
    fn the_daemon_is_told_to_keep_as_much_scrollback_as_the_pane_does() {
        let told = settings(&[
            ("scrollback-limit", "1000000"),
            ("scrollback-limit-lines", "300"),
        ])
        .told_to_programs(true);
        assert_eq!(told.scrollback_bytes, 1_000_000);
        assert_eq!(told.scrollback_lines, Some(300));
    }

    #[test]
    fn the_daemon_compresses_scrollback_unless_the_users_file_says_not_to() {
        let is_compressed = |lines| settings(lines).told_to_programs(true).compresses_scrollback;
        assert!(is_compressed(&[]));
        assert!(!is_compressed(&[("scrollback-compression", "false")]));
    }

    #[test]
    fn option_is_left_to_the_keyboard_layout_unless_the_users_file_says() {
        let key = "macos-option-as-alt";
        let read = |lines: &[(&str, &str)]| settings(lines).option_as_alt;
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[(key, "false")]), Some(OptionAsAlt::False));
        assert_eq!(read(&[(key, "left"), (key, "")]), None);
    }

    #[test]
    fn a_program_is_told_the_terminal_takes_clipboard_writes_unless_they_are_denied() {
        let told = |access| {
            let read = settings(&[("clipboard-write", access)]);
            read.told_to_programs(true).takes_clipboard_writes
        };
        assert!(told("allow"));
        assert!(told("ask"));
        assert!(!told("deny"));
    }

    #[test]
    fn a_programs_clipboard_write_is_64_mib_at_most_unless_the_users_file_says() {
        let told = |lines: &[(&str, &str)]| {
            let read = settings(lines);
            read.told_to_programs(true).clipboard_write_limit
        };
        let key = "clipboard-write-limit-bytes";
        assert_eq!(told(&[]), 64 * 1024 * 1024);
        assert_eq!(told(&[(key, "1234")]), 1234);
        assert_eq!(told(&[(key, "0")]), 0);
        assert_eq!(told(&[(key, "unlimited")]), usize::MAX);
        assert_eq!(told(&[(key, "9"), (key, "lots")]), 9);
        assert_eq!(told(&[(key, "9"), (key, "")]), 64 * 1024 * 1024);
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
    fn a_whole_number_is_read_in_each_of_the_ways_ghostty_takes_it() {
        let read = settings(&[
            ("scrollback-limit", "100_000_000"),
            ("scrollback-limit-lines", "0x10"),
            ("clipboard-write-limit-bytes", "0o17"),
            ("image-storage-limit", "0b11"),
            ("click-repeat-interval", "0X1_0"),
            ("abnormal-command-exit-runtime", "1_000"),
        ]);
        assert_eq!(read.scrollback_bytes, 100_000_000);
        assert_eq!(read.scrollback_lines, Some(16));
        assert_eq!(read.clipboard_write_limit, 15);
        assert_eq!(read.image_storage_limit, 3);
        assert_eq!(read.click_repeat_interval, Some(Duration::from_millis(16)));
        assert_eq!(read.abnormal_exit_runtime, Duration::from_secs(1));
    }

    #[test]
    fn ghosttys_former_invert_keys_are_the_cells_own_colours() {
        let read = |value| {
            let read = settings(&[
                ("cursor-invert-fg-bg", value),
                ("selection-invert-fg-bg", value),
            ]);
            [read.cursor_text, read.selection_foreground]
        };
        assert_eq!(read("true"), [Some(CellColor::CellBackground); 2]);
        assert_eq!(read("false"), [None; 2]);
    }

    #[test]
    fn a_former_invert_key_with_a_value_it_does_not_take_is_refused() {
        let line = Setting::new("cursor-invert-fg-bg", "wobbly");
        let read = TerminalSettings::from_settings(std::slice::from_ref(&line));
        assert_eq!(read.refused, [line]);
    }

    #[test]
    fn the_older_scrollback_limit_name_still_sets_the_byte_limit() {
        assert_eq!(
            settings(&[("scrollback-limit", "1000")]).scrollback_bytes,
            1000
        );
        assert_eq!(
            settings(&[("scrollback-limit-bytes", "unlimited")]).scrollback_bytes,
            usize::MAX
        );
    }

    #[test]
    fn a_value_its_key_does_not_take_is_refused_and_a_key_only_ghostty_reads_is_not() {
        let line = Setting::new;
        let read = TerminalSettings::from_settings(&[
            line("cursor-style", "bar"),
            line("cursor-style", "wobbly"),
            line("copy-on-select", "wobbly"),
            line("font-codepoint-map", "wobbly"),
            line("adjust-cell-height", "wobbly"),
            line("background-image-fit", "wobbly"),
            line("keybind", "super+k=wobbly"),
            line("window-vsync", "false"),
            line("command", "wobbly"),
        ]);
        let refused: Vec<&str> = read.refused.iter().map(|it| it.key.as_str()).collect();
        assert_eq!(
            refused,
            [
                "cursor-style",
                "copy-on-select",
                "font-codepoint-map",
                "adjust-cell-height",
                "background-image-fit",
                "keybind",
            ]
        );
        assert_eq!(read.settings.cursor_shape, CursorShape::Bar);
    }
}
