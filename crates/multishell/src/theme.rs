//! A theme file's colours, each optional: one left out, of the wrong type or that
//! will not parse is its base theme's. See Docs/design/appearance/themes.md.

mod builtins;
mod keys;
mod rgb;
mod user_themes;

use std::collections::BTreeMap;

use gpui::Hsla;
use serde_json::{Map, Value};

pub(crate) use builtins::{
    base as base_theme, default_theme, every_theme, known_theme, theme_or_default,
};
pub(crate) use keys::{FileColorKey, InterfaceColorKey, InterfaceSection, TerminalColorKey};
pub(crate) use rgb::Rgb;
pub(crate) use user_themes::{open_themes_folder, reload_user_themes, watch_user_themes};

/// A key no theme sets: one its section does not list. The base themes set
/// every listed key.
const MISSING: Rgb = Rgb::new(128, 128, 128);

pub(crate) use multishell_core::model::settings::ANSI_SLOT_COUNT;

/// How far `ui.state_dot_scale` may enlarge a state dot: past this a badge
/// covers more of its glyph than the glyph shows.
const STATE_DOT_SCALES: std::ops::RangeInclusive<f32> = 1.0..=1.4;
/// Fainter than this, an unfocused pane looks broken rather than unfocused.
const INACTIVE_PANE_OPACITIES: std::ops::RangeInclusive<f32> = 0.25..=1.0;

/// What the `ansi` map is keyed by, in palette order: normal 0-7 then bright 8-15.
const ANSI_SLOT_NAMES: [&str; ANSI_SLOT_COUNT] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright_black",
    "bright_red",
    "bright_green",
    "bright_yellow",
    "bright_blue",
    "bright_magenta",
    "bright_cyan",
    "bright_white",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Theme {
    id: String,
    name: String,
    /// Picks the base theme the rest falls back on, and the window's appearance.
    is_dark: bool,
    terminal_colors: BTreeMap<TerminalColorKey, String>,
    ansi_colors: BTreeMap<usize, String>,
    /// A project's icon tint, by the palette slot its settings name.
    project_icon_colors: BTreeMap<usize, String>,
    interface_colors: BTreeMap<InterfaceSection, BTreeMap<InterfaceColorKey, String>>,
    file_colors: BTreeMap<FileColorKey, String>,
    own_state_dot_scale: Option<f32>,
    own_inactive_pane_opacity: Option<f32>,
    /// By agent id; `""` draws that agent's mark in the text colour.
    agent_mark_colors: BTreeMap<String, String>,
}

/// Why a theme file would not load.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ThemeError {
    #[error("not JSON: {0}")]
    NotJson(#[from] serde_json::Error),
    #[error("a theme is a JSON object")]
    NotAnObject,
    #[error("`{0}` is missing or not a string")]
    MissingText(&'static str),
    /// Loaded, it would draw as its base theme under its own name, which
    /// reads as the theme having been ignored.
    #[error("written before themes had sections; see the examples folder")]
    WrittenBeforeSections,
}

impl Theme {
    pub(crate) fn from_json(text: &str) -> Result<Theme, ThemeError> {
        Theme::try_from(serde_json::from_str::<Value>(text)?)
    }
}

impl TryFrom<Value> for Theme {
    type Error = ThemeError;

    fn try_from(value: Value) -> Result<Theme, ThemeError> {
        let Value::Object(file) = value else {
            return Err(ThemeError::NotAnObject);
        };
        if ["ansi", "background", "foreground"]
            .iter()
            .any(|key| file.contains_key(*key))
        {
            return Err(ThemeError::WrittenBeforeSections);
        }
        let text = |key: &'static str| match file.get(key) {
            Some(Value::String(text)) => Ok(text.clone()),
            _ => Err(ThemeError::MissingText(key)),
        };
        let interface = section(&file, "ui");
        let mut interface_colors = BTreeMap::new();
        for &area in InterfaceSection::ALL {
            let colors = colors(
                area.color_keys(),
                |key| key.name(),
                section(interface, area.name()),
            );
            if !colors.is_empty() {
                interface_colors.insert(area, colors);
            }
        }
        Ok(Theme {
            id: text("id")?,
            name: text("name")?,
            is_dark: file.get("is_dark").and_then(Value::as_bool).unwrap_or(true),
            terminal_colors: colors(
                TerminalColorKey::ALL,
                |key| key.name(),
                section(&file, "terminal"),
            ),
            ansi_colors: colors(
                &std::array::from_fn::<usize, ANSI_SLOT_COUNT, _>(|slot| slot),
                |slot| ANSI_SLOT_NAMES[slot],
                section(section(&file, "terminal"), "ansi"),
            ),
            project_icon_colors: colors(
                &std::array::from_fn::<usize, ANSI_SLOT_COUNT, _>(|slot| slot),
                |slot| ANSI_SLOT_NAMES[slot],
                section(interface, "project_icons"),
            ),
            interface_colors,
            file_colors: colors(FileColorKey::ALL, |key| key.name(), section(&file, "file")),
            own_state_dot_scale: interface
                .and_then(|interface| interface.get("state_dot_scale")?.as_f64())
                .map(|scale| scale as f32),
            own_inactive_pane_opacity: section(&file, "terminal")
                .and_then(|terminal| terminal.get("inactive_pane_opacity")?.as_f64())
                .map(|opacity| opacity as f32),
            agent_mark_colors: section(interface, "agent_marks")
                .into_iter()
                .flatten()
                .filter_map(|(id, text)| Some((id.clone(), text.as_str()?.to_owned())))
                .collect(),
        })
    }
}

/// A section that is not an object sets nothing.
fn section<'a>(
    parent: impl Into<Option<&'a Map<String, Value>>>,
    key: &str,
) -> Option<&'a Map<String, Value>> {
    parent.into()?.get(key)?.as_object()
}

/// The keys `keys` lists that `section` sets to a string; any other key is
/// never read.
fn colors<K: Ord + Copy>(
    keys: &[K],
    name: impl Fn(K) -> &'static str,
    section: Option<&Map<String, Value>>,
) -> BTreeMap<K, String> {
    let Some(section) = section else {
        return BTreeMap::new();
    };
    keys.iter()
        .filter_map(|&key| Some((key, section.get(name(key))?.as_str()?.to_owned())))
        .collect()
}

/// Every colour the app draws: the theme's own where it sets one that parses,
/// else its base theme's, so a user theme need only write what it changes.
impl Theme {
    /// Multishell Dark or Light, whichever matches `is_dark`: what every key
    /// the theme leaves out, or sets badly, falls back on.
    fn base(&self) -> &'static Theme {
        builtins::base(self.is_dark)
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.is_dark
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// `None` for a key set to `""`, which only the keys that take none allow.
    pub(crate) fn terminal_rgb(&self, key: TerminalColorKey) -> Option<Rgb> {
        let own = self.terminal_colors.get(&key);
        for text in [own, self.base().terminal_colors.get(&key)]
            .into_iter()
            .flatten()
        {
            if key.takes_none() && is_blank(text) {
                return None;
            }
            if let Some(rgb) = Rgb::parse_hex(text) {
                return Some(rgb);
            }
        }
        Some(MISSING)
    }

    /// One of the sixteen colours programs name by number.
    pub(crate) fn ansi_rgb(&self, slot: usize) -> Rgb {
        resolved(
            self.ansi_colors.get(&slot),
            self.base().ansi_colors.get(&slot),
        )
    }

    pub(crate) fn project_icon_rgb(&self, slot: usize) -> Rgb {
        resolved(
            self.project_icon_colors.get(&slot),
            self.base().project_icon_colors.get(&slot),
        )
    }

    pub(crate) fn interface_rgb(&self, key: InterfaceColorKey, section: InterfaceSection) -> Rgb {
        resolved(
            self.interface_text(key, section),
            self.base().interface_text(key, section),
        )
    }

    pub(crate) fn interface_color(
        &self,
        key: InterfaceColorKey,
        section: InterfaceSection,
    ) -> Hsla {
        self.interface_rgb(key, section).into()
    }

    /// What sits a shade off an area's fill: the fill again where translucent, else
    /// the selection, as an opaque fill drawn twice reads as none.
    pub(crate) fn chip_on_fill(&self, section: InterfaceSection) -> Hsla {
        let fill = self.interface_color(InterfaceColorKey::Fill, section);
        if fill.a < 1.0 {
            fill
        } else {
            self.interface_color(InterfaceColorKey::SelectionBackground, section)
        }
    }

    pub(crate) fn file_color(&self, key: FileColorKey) -> Hsla {
        resolved(
            self.file_colors.get(&key),
            self.base().file_colors.get(&key),
        )
        .into()
    }

    /// What every state dot's design size is multiplied by.
    pub(crate) fn state_dot_scale(&self) -> f32 {
        self.own_state_dot_scale
            .or(self.base().own_state_dot_scale)
            .unwrap_or(*STATE_DOT_SCALES.start())
            .clamp(*STATE_DOT_SCALES.start(), *STATE_DOT_SCALES.end())
    }

    /// The colour an agent's mark is drawn in; `None` draws it in the text
    /// colour beside it, as a blank entry asks.
    pub(crate) fn agent_mark_rgb(&self, agent_id: &str) -> Option<Rgb> {
        let own = self.agent_mark_colors.get(agent_id);
        for text in [own, self.base().agent_mark_colors.get(agent_id)]
            .into_iter()
            .flatten()
        {
            if is_blank(text) {
                return None;
            }
            if let Some(rgb) = Rgb::parse_hex(text) {
                return Some(rgb);
            }
        }
        None
    }

    /// What every pane but its tab's focused one draws at, where the tab is split.
    pub(crate) fn inactive_pane_opacity(&self) -> f32 {
        self.own_inactive_pane_opacity
            .filter(|it| it.is_finite())
            .or(self.base().own_inactive_pane_opacity)
            .unwrap_or(1.0)
            .clamp(
                *INACTIVE_PANE_OPACITIES.start(),
                *INACTIVE_PANE_OPACITIES.end(),
            )
    }

    /// A pane's own background, which a tab's body is drawn in; opaque, as
    /// libghostty draws it.
    pub(crate) fn terminal_background(&self) -> Hsla {
        self.terminal_rgb(TerminalColorKey::Background)
            .unwrap_or(Rgb::BLACK)
            .opaque()
            .into()
    }

    fn interface_text(&self, key: InterfaceColorKey, section: InterfaceSection) -> Option<&String> {
        self.interface_colors.get(&section)?.get(&key)
    }
}

fn resolved(own: Option<&String>, fallback: Option<&String>) -> Rgb {
    own.and_then(|it| Rgb::parse_hex(it))
        .or_else(|| fallback.and_then(|it| Rgb::parse_hex(it)))
        .unwrap_or(MISSING)
}

/// Nothing but spaces: a line break is text, as every typed value's trim keeps it.
fn is_blank(text: &str) -> bool {
    text.chars().all(|character| {
        character.is_whitespace()
            && !matches!(
                character,
                '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
    })
}

#[cfg(test)]
mod tests {
    use gpui::Rgba;

    use super::*;

    const MINT: Rgb = Rgb::new(0xa0, 0xf0, 0xc0);

    fn dark() -> &'static Theme {
        builtins::base(true)
    }

    fn light() -> &'static Theme {
        builtins::base(false)
    }

    fn theme(keys: &str) -> Theme {
        try_theme(keys).unwrap()
    }

    fn try_theme(keys: &str) -> Result<Theme, ThemeError> {
        let separator = if keys.is_empty() { "" } else { ", " };
        Theme::from_json(&format!(r#"{{ "id": "x", "name": "X"{separator}{keys} }}"#))
    }

    fn with_terminal(key: TerminalColorKey, text: Option<&str>) -> Theme {
        let mut theme = dark().clone();
        match text {
            Some(text) => theme.terminal_colors.insert(key, text.to_owned()),
            None => theme.terminal_colors.remove(&key),
        };
        theme
    }

    #[test]
    fn a_chip_shows_on_a_file_tabs_fill_in_every_built_in_theme() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            let section = InterfaceSection::FileTab;
            let fill = theme.interface_color(InterfaceColorKey::Fill, section);
            let is_lost = fill.a >= 1.0 && theme.chip_on_fill(section) == fill;
            assert!(!is_lost, "{}", theme.id());
        }
    }

    /// Multishell Light's 6% wash: a hover wash, a lit square, a button's edge.
    const FAINTEST_READABLE: f32 = 1.1;
    /// Multishell Light's 18% selection wash, which carries a row with no outline.
    const FAINTEST_SELECTION: f32 = 1.25;
    /// WCAG's for large text.
    const READABLE_LARGE_TEXT: f32 = 3.0;

    fn luminance(color: Rgba) -> f32 {
        let linear = |channel: f32| match channel <= 0.04045 {
            true => channel / 12.92,
            false => ((channel + 0.055) / 1.055).powf(2.4),
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast(one: Rgba, other: Rgba) -> f32 {
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    fn drawn(theme: &Theme, key: InterfaceColorKey, section: InterfaceSection) -> Rgba {
        theme.interface_color(key, section).to_rgb()
    }

    fn assert_stands_off(theme: &Theme, what: &str, one: Rgba, other: Rgba, floor: f32) {
        let ratio = contrast(one, other);
        assert!(ratio >= floor, "{} {what}: {ratio}", theme.id());
    }

    #[test]
    fn a_lit_square_stands_off_each_area_it_lights_in_under_every_built_in_theme() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            for section in [
                InterfaceSection::ProjectsPanel,
                InterfaceSection::Header,
                InterfaceSection::FileTab,
                InterfaceSection::FindBar,
                InterfaceSection::TabBar,
            ] {
                let ground = drawn(theme, InterfaceColorKey::Background, section);
                let square = ground.blend(drawn(theme, InterfaceColorKey::Fill, section));
                let what = format!("{section:?}");
                assert_stands_off(theme, &what, square, ground, FAINTEST_READABLE);
            }
        }
    }

    #[test]
    fn a_hovered_tab_stands_off_the_strip_the_shown_tab_and_the_x_on_it() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            let background = |section| drawn(theme, InterfaceColorKey::Background, section);
            let strip = background(InterfaceSection::TabBar);
            let fill = drawn(theme, InterfaceColorKey::Fill, InterfaceSection::TabBar);
            let wash = strip.blend(fill);
            let shown = background(InterfaceSection::TerminalTab);
            assert_stands_off(theme, "on its strip", wash, strip, FAINTEST_READABLE);
            assert_stands_off(theme, "beside the shown", wash, shown, FAINTEST_READABLE);
            assert_stands_off(theme, "its X", wash.blend(fill), wash, FAINTEST_READABLE);
            for section in [InterfaceSection::TerminalTab, InterfaceSection::FileTab] {
                let ground = background(section);
                let lit = ground.blend(fill);
                assert_stands_off(theme, "a shown tab's X", lit, ground, FAINTEST_READABLE);
            }
        }
    }

    #[test]
    fn a_selected_row_stands_off_its_sidebar_with_no_outline_under_every_built_in_theme() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            let section = InterfaceSection::ProjectsPanel;
            let panel = drawn(theme, InterfaceColorKey::Background, section);
            let wash = drawn(theme, InterfaceColorKey::SelectionBackground, section);
            let selected = panel.blend(wash);
            assert_stands_off(theme, "selected", selected, panel, FAINTEST_SELECTION);
        }
    }

    #[test]
    fn a_placeholder_buttons_edge_stands_off_its_ground_and_its_block() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            let color = |key| drawn(theme, key, InterfaceSection::Detail);
            let ground = color(InterfaceColorKey::Background);
            let block = ground.blend(color(InterfaceColorKey::BlockBackground));
            let edge = block.blend(color(InterfaceColorKey::Border));
            assert_stands_off(theme, "its ground", edge, ground, FAINTEST_READABLE);
            assert_stands_off(theme, "its block", edge, block, FAINTEST_READABLE);
        }
    }

    #[test]
    fn a_find_matchs_text_can_be_read_under_every_built_in_theme() {
        for theme in gpui::TestAppContext::single().read(every_theme) {
            for (text, behind) in [
                (
                    TerminalColorKey::SearchForeground,
                    TerminalColorKey::SearchBackground,
                ),
                (
                    TerminalColorKey::SearchSelectedForeground,
                    TerminalColorKey::SearchSelectedBackground,
                ),
            ] {
                let [text, behind] =
                    [text, behind].map(|key| Hsla::from(theme.terminal_rgb(key).unwrap()).to_rgb());
                assert_stands_off(theme, "a match", text, behind, READABLE_LARGE_TEXT);
            }
        }
    }

    #[test]
    fn a_theme_with_only_an_id_and_name_draws_as_multishell_dark() {
        let bare = theme("");
        assert!(bare.is_dark);
        for &section in InterfaceSection::ALL {
            for &key in section.color_keys() {
                assert_eq!(
                    bare.interface_rgb(key, section),
                    dark().interface_rgb(key, section)
                );
            }
        }
        for &key in TerminalColorKey::ALL {
            assert_eq!(bare.terminal_rgb(key), dark().terminal_rgb(key));
        }
    }

    #[test]
    fn a_project_icon_tint_is_read_by_slot_name_and_a_slot_left_out_is_the_bases() {
        let theme = theme(r##""ui": { "project_icons": { "bright_white": "#a0f0c0" } }"##);
        assert_eq!(theme.project_icon_rgb(15), MINT);
        assert_eq!(theme.project_icon_rgb(1), dark().project_icon_rgb(1));
        assert_ne!(dark().project_icon_rgb(1), MISSING);
    }

    #[test]
    fn the_ansi_map_is_read_by_name_and_a_slot_left_out_is_the_bases() {
        let theme = theme(r##""terminal": { "ansi": { "bright_white": "#a0f0c0" } }"##);
        assert_eq!(theme.ansi_rgb(15), MINT);
        assert_eq!(theme.ansi_rgb(0), dark().ansi_rgb(0));
        assert_ne!(dark().ansi_rgb(1), MISSING);
    }

    #[test]
    fn a_theme_written_before_sections_is_refused_rather_than_drawn_as_the_base() {
        let error =
            try_theme(r##""isDark": true, "background": "#000000", "ansi": []"##).unwrap_err();
        assert!(
            error.to_string().contains("before themes had sections"),
            "{error}"
        );
    }

    #[test]
    fn a_theme_without_an_id_or_name_or_that_is_not_an_object_is_refused() {
        assert!(Theme::from_json(r#"{ "name": "No id" }"#).is_err());
        assert!(Theme::from_json(r#"{ "id": "x", "name": 3 }"#).is_err());
        assert!(Theme::from_json("[]").is_err());
        assert!(Theme::from_json("{").is_err());
    }

    #[test]
    fn a_light_theme_falls_back_on_multishell_light() {
        let theme = theme(r#""is_dark": false"#);
        let working = (InterfaceColorKey::Working, InterfaceSection::States);
        assert_eq!(
            theme.interface_rgb(working.0, working.1),
            light().interface_rgb(working.0, working.1)
        );
        assert_eq!(
            theme.terminal_rgb(TerminalColorKey::Background),
            light().terminal_rgb(TerminalColorKey::Background)
        );
    }

    #[test]
    fn an_is_dark_of_the_wrong_type_reads_as_dark() {
        assert!(theme(r#""is_dark": "no""#).is_dark);
    }

    #[test]
    fn ui_colours_never_follow_the_themes_own_terminal() {
        let theme = theme(r##""terminal": { "background": "#a0f0c0", "foreground": "#a0f0c0" }"##);
        assert_eq!(theme.terminal_rgb(TerminalColorKey::Background), Some(MINT));
        for (key, section) in [
            (InterfaceColorKey::Added, InterfaceSection::Git),
            (
                InterfaceColorKey::Background,
                InterfaceSection::ProjectsPanel,
            ),
        ] {
            assert_eq!(
                theme.interface_rgb(key, section),
                dark().interface_rgb(key, section)
            );
        }
    }

    #[test]
    fn one_area_set_leaves_every_other_at_the_base() {
        let theme = theme(r##""ui": { "projects_panel": { "background": "#a0f0c0" } }"##);
        let background = InterfaceColorKey::Background;
        assert_eq!(
            theme.interface_rgb(background, InterfaceSection::ProjectsPanel),
            MINT
        );
        assert_eq!(
            theme.interface_rgb(background, InterfaceSection::FilesPanel),
            dark().interface_rgb(background, InterfaceSection::FilesPanel)
        );
        assert_eq!(
            theme.interface_rgb(InterfaceColorKey::Text, InterfaceSection::ProjectsPanel),
            dark().interface_rgb(InterfaceColorKey::Text, InterfaceSection::ProjectsPanel)
        );
    }

    #[test]
    fn an_eight_digit_colour_keeps_its_alpha_and_a_six_digit_one_is_opaque() {
        let theme =
            theme(r##""ui": { "tab_bar": { "fill": "#a0f0c080", "background": "#a0f0c0" } }"##);
        assert_eq!(
            theme.interface_rgb(InterfaceColorKey::Fill, InterfaceSection::TabBar),
            Rgb::with_alpha(0xa0, 0xf0, 0xc0, 0x80)
        );
        assert_eq!(
            theme.interface_rgb(InterfaceColorKey::Background, InterfaceSection::TabBar),
            MINT
        );
    }

    #[test]
    fn a_colour_that_will_not_parse_or_is_of_the_wrong_type_is_the_bases() {
        let theme =
            theme(r#""ui": { "header": { "text": 12, "border": "teal", "background": "" } }"#);
        for key in [
            InterfaceColorKey::Text,
            InterfaceColorKey::Border,
            InterfaceColorKey::Background,
        ] {
            assert_eq!(
                theme.interface_rgb(key, InterfaceSection::Header),
                dark().interface_rgb(key, InterfaceSection::Header),
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_key_its_section_does_not_take_is_never_read() {
        let theme =
            theme(r##""ui": { "agents_panel": { "fill": "#a0f0c0", "border": "#a0f0c0" } }"##);
        let expected = BTreeMap::from([(InterfaceColorKey::Border, "#a0f0c0".to_owned())]);
        assert_eq!(
            theme.interface_colors.get(&InterfaceSection::AgentsPanel),
            Some(&expected)
        );
    }

    #[test]
    fn a_section_that_is_not_an_object_sets_nothing() {
        let theme = theme(r##""terminal": [1], "ui": { "header": 3 }"##);
        assert!(theme.terminal_colors.is_empty());
        assert!(theme.interface_colors.is_empty());
    }

    #[test]
    fn a_hex_ring_reads_as_its_colour_with_or_without_the_hash_and_spaces() {
        let green = Some(Rgb::new(0x6c, 0xc7, 0x63));
        let ring = TerminalColorKey::FocusRing;
        assert_eq!(
            with_terminal(ring, Some("#6cc763")).terminal_rgb(ring),
            green
        );
        assert_eq!(
            with_terminal(ring, Some(" 6cc763 ")).terminal_rgb(ring),
            green
        );
    }

    #[test]
    fn an_empty_ring_is_no_ring_though_the_base_draws_one() {
        let ring = TerminalColorKey::FocusRing;
        assert_eq!(with_terminal(ring, Some("")).terminal_rgb(ring), None);
        assert_eq!(with_terminal(ring, Some("   ")).terminal_rgb(ring), None);
        assert!(dark().terminal_rgb(ring).is_some());
    }

    #[test]
    fn a_cursor_or_selection_text_colour_set_over_the_bases_none_is_drawn() {
        let green = Some(Rgb::new(0x6c, 0xc7, 0x63));
        for key in [
            TerminalColorKey::CursorText,
            TerminalColorKey::SelectionForeground,
        ] {
            assert_eq!(dark().terminal_rgb(key), None, "{key:?}");
            assert_eq!(with_terminal(key, Some("#6cc763")).terminal_rgb(key), green);
        }
    }

    #[test]
    fn an_empty_string_for_a_colour_every_terminal_needs_is_the_bases() {
        let background = TerminalColorKey::Background;
        assert_eq!(
            with_terminal(background, Some("")).terminal_rgb(background),
            dark().terminal_rgb(background)
        );
    }

    #[test]
    fn a_ring_that_will_not_parse_is_the_bases_rather_than_none() {
        let ring = TerminalColorKey::FocusRing;
        assert_eq!(
            with_terminal(ring, Some("cornflower")).terminal_rgb(ring),
            dark().terminal_rgb(ring)
        );
        assert_eq!(
            with_terminal(ring, None).terminal_rgb(ring),
            dark().terminal_rgb(ring)
        );
    }

    #[test]
    fn the_inactive_pane_opacity_is_the_themes_own_kept_readable_else_the_bases() {
        assert_eq!(dark().inactive_pane_opacity(), 0.8);
        assert_eq!(
            theme(r#""terminal": { "inactive_pane_opacity": 0.6 }"#).inactive_pane_opacity(),
            0.6
        );
        assert_eq!(
            theme(r#""terminal": { "inactive_pane_opacity": 0.1 }"#).inactive_pane_opacity(),
            0.25
        );
        assert_eq!(
            theme(r#""terminal": { "inactive_pane_opacity": 2 }"#).inactive_pane_opacity(),
            1.0
        );
    }

    #[test]
    fn the_dot_scale_is_the_themes_own_kept_within_its_range_else_the_bases() {
        assert_eq!(dark().state_dot_scale(), 1.3);
        assert_eq!(
            theme(r#""ui": { "state_dot_scale": 1.1 }"#).state_dot_scale(),
            1.1
        );
        assert_eq!(
            theme(r#""ui": { "state_dot_scale": 3 }"#).state_dot_scale(),
            1.4
        );
        assert_eq!(
            theme(r#""ui": { "state_dot_scale": 0.5 }"#).state_dot_scale(),
            1.0
        );
        assert_eq!(
            theme(r#""ui": { "state_dot_scale": "big" }"#).state_dot_scale(),
            1.3
        );
    }

    #[test]
    fn an_agent_mark_is_the_themes_own_colour_else_the_bases_and_blank_is_none() {
        let own = theme(r##""ui": { "agent_marks": { "codex": "#a0f0c0", "claude": "" } }"##);
        assert_eq!(own.agent_mark_rgb("codex"), Some(MINT));
        assert_eq!(own.agent_mark_rgb("claude"), None);
        assert_eq!(
            own.agent_mark_rgb("gemini"),
            dark().agent_mark_rgb("gemini")
        );
        assert!(dark().agent_mark_rgb("claude").is_some());
        assert_eq!(dark().agent_mark_rgb("codex"), None);
        assert_eq!(dark().agent_mark_rgb("wezterm-agent"), None);
    }

    #[test]
    fn an_agent_mark_that_will_not_parse_is_the_bases() {
        let theme = theme(r##""ui": { "agent_marks": { "claude": "orange" } }"##);
        assert_eq!(
            theme.agent_mark_rgb("claude"),
            dark().agent_mark_rgb("claude")
        );
    }

    #[test]
    fn a_tab_body_is_the_terminal_background_without_its_alpha() {
        let theme = theme(r##""terminal": { "background": "#a0f0c080" }"##);
        assert_eq!(theme.terminal_background(), Hsla::from(MINT));
    }
}
