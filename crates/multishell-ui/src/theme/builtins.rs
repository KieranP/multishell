//! The base themes, then editors' themes ported, each setting every key; licences in
//! licenses/Themes/. Files, so an example is a byte copy of what the app draws.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use super::Theme;

macro_rules! builtin_files {
    ($($id:literal),+ $(,)?) => {
        &[$(($id, include_str!(concat!("../../resources/themes/", $id, ".json")))),+]
    };
}

/// Each built-in's id and its file's bytes, the two base themes first.
pub const BUILTIN_FILES: &[(&str, &str)] = builtin_files![
    "multishell.dark",
    "multishell.light",
    "dracula",
    "one-dark",
    "nord",
    "solarized-light",
    "github-dark-default",
    "github-light-default",
    "catppuccin-mocha",
    "catppuccin-macchiato",
    "catppuccin-frappe",
    "catppuccin-latte",
];

/// A built-in that will not load is a broken build, which the tests below
/// show; it draws with no colours of its own rather than stop the app.
static BUILTINS: LazyLock<Vec<Theme>> = LazyLock::new(|| {
    BUILTIN_FILES
        .iter()
        .map(|(id, text)| Theme::from_json(text).unwrap_or_else(|_| unloaded(id)))
        .collect()
});

fn unloaded(id: &str) -> Theme {
    Theme {
        id: id.to_owned(),
        name: id.to_owned(),
        is_dark: true,
        terminal_colors: BTreeMap::new(),
        ansi_colors: BTreeMap::new(),
        project_icon_colors: BTreeMap::new(),
        interface_colors: BTreeMap::new(),
        file_colors: BTreeMap::new(),
        own_state_dot_scale: None,
        own_inactive_pane_opacity: None,
        agent_mark_colors: BTreeMap::new(),
    }
}

/// Multishell Dark: what a new state file starts with, and what a saved id
/// that no longer resolves falls back on.
pub fn default_theme() -> &'static Theme {
    base(true)
}

pub fn builtin_themes() -> &'static [Theme] {
    &BUILTINS
}

/// The built-in whose id the state file and `config global set themeID` name.
pub fn builtin_theme(id: &str) -> Option<&'static Theme> {
    let index = BUILTIN_FILES
        .iter()
        .position(|(file_id, _)| *file_id == id)?;
    BUILTINS.get(index)
}

/// Multishell Dark or Light: every key set, so each is what a user theme of
/// its `is_dark` falls back on.
#[expect(
    clippy::indexing_slicing,
    reason = "BUILTIN_FILES names the two base themes first"
)]
pub fn base(is_dark: bool) -> &'static Theme {
    &BUILTINS[if is_dark { 0 } else { 1 }]
}

#[cfg(test)]
mod tests {
    use multishell_core::integrations::agents::{AGENTS, CUSTOM_ID};
    use multishell_core::model::settings::DEFAULT_THEME_ID;

    use super::super::{
        ANSI_SLOT_COUNT, FileColorKey, INACTIVE_PANE_OPACITIES, InterfaceSection, Rgb,
        STATE_DOT_SCALES, TerminalColorKey,
    };
    use super::*;

    #[test]
    fn every_built_in_file_loads() {
        for (id, text) in BUILTIN_FILES {
            assert!(Theme::from_json(text).is_ok(), "{id}");
        }
    }

    #[test]
    fn a_built_in_is_found_by_its_id_and_another_id_finds_none() {
        assert!(std::ptr::eq(
            builtin_theme("multishell.light").unwrap(),
            base(false)
        ));
        assert!(builtin_theme("nord").is_some());
        assert!(builtin_theme("no-such-theme").is_none());
    }

    #[test]
    fn each_built_in_theme_sets_every_key_every_section_takes() {
        for theme in BUILTINS.iter() {
            let id = &theme.id;
            assert!(!theme.name.is_empty(), "{id}");
            assert!(
                TerminalColorKey::ALL
                    .iter()
                    .all(|it| theme.terminal_colors.contains_key(it)),
                "{id}"
            );
            for &section in InterfaceSection::ALL {
                let set: Vec<_> = theme
                    .interface_colors
                    .get(&section)
                    .map(|it| it.keys().copied().collect())
                    .unwrap_or_default();
                let mut taken = section.color_keys().to_vec();
                taken.sort();
                assert_eq!(set, taken, "{id} {section:?}");
            }
            assert!(
                FileColorKey::ALL
                    .iter()
                    .all(|it| theme.file_colors.contains_key(it)),
                "{id}"
            );
            assert_eq!(theme.ansi_colors.len(), ANSI_SLOT_COUNT, "{id}");
            assert_eq!(theme.project_icon_colors.len(), ANSI_SLOT_COUNT, "{id}");
            let own_dot_scale = theme.own_state_dot_scale.unwrap();
            assert!(STATE_DOT_SCALES.contains(&own_dot_scale), "{id}");
            let mut agents: Vec<&str> = AGENTS.iter().map(|it| it.id).collect();
            agents.push(CUSTOM_ID);
            agents.sort();
            let marked: Vec<&str> = theme
                .agent_mark_colors
                .keys()
                .map(|it| it.as_str())
                .collect();
            assert_eq!(marked, agents, "{id}");
        }
    }

    #[test]
    fn every_built_in_colour_parses_or_is_an_empty_that_means_none() {
        for theme in BUILTINS.iter() {
            let colors = theme
                .terminal_colors
                .iter()
                .map(|(key, text)| (key.takes_none(), text))
                .chain(
                    theme
                        .interface_colors
                        .values()
                        .flat_map(|it| it.values())
                        .chain(theme.ansi_colors.values())
                        .chain(theme.file_colors.values())
                        .chain(theme.project_icon_colors.values())
                        .map(|it| (false, it)),
                )
                .chain(theme.agent_mark_colors.values().map(|it| (true, it)));
            for (takes_none, text) in colors {
                assert!(
                    Rgb::parse_hex(text).is_some() || (takes_none && text.is_empty()),
                    "{}: {text}",
                    theme.id
                );
            }
        }
    }

    #[test]
    fn each_base_theme_is_the_darkness_its_name_says_and_dark_is_the_default() {
        assert!(base(true).is_dark);
        assert_eq!(base(true).id, DEFAULT_THEME_ID);
        assert!(!base(false).is_dark);
        assert_eq!(base(false).id, "multishell.light");
        assert_eq!(default_theme(), base(true));
    }

    #[test]
    fn each_built_in_rings_in_its_own_colour_and_fades_its_other_panes_by_some() {
        for theme in BUILTINS.iter() {
            let ring = theme.optional_terminal_rgb(TerminalColorKey::FocusRing);
            assert!(ring.is_some(), "{} draws no focus ring", theme.id);
            assert_ne!(
                ring,
                Some(theme.terminal_rgb(TerminalColorKey::SelectionBackground)),
                "{} rings in its selection colour, which is mixed to sit under text",
                theme.id
            );
            let faded_to = theme.own_inactive_pane_opacity.unwrap();
            assert!(
                *INACTIVE_PANE_OPACITIES.start() < faded_to && faded_to < 1.0,
                "{} fades its other panes by nothing, or by all",
                theme.id
            );
        }
    }

    #[test]
    fn ten_editor_themes_ship_after_the_two_base_ones() {
        let ids: Vec<&str> = BUILTINS.iter().map(|it| it.id.as_str()).collect();
        let files: Vec<&str> = BUILTIN_FILES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, files);
        assert_eq!(
            ids,
            [
                "multishell.dark",
                "multishell.light",
                "dracula",
                "one-dark",
                "nord",
                "solarized-light",
                "github-dark-default",
                "github-light-default",
                "catppuccin-mocha",
                "catppuccin-macchiato",
                "catppuccin-frappe",
                "catppuccin-latte",
            ]
        );
    }
}
