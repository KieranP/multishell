//! The base themes, then editors' themes ported, each setting every key; licences in
//! Licenses/Themes/. Files, so an example is a byte copy of what the app draws.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use gpui::App;

use super::Theme;

macro_rules! builtin_files {
    ($($id:literal),+ $(,)?) => {
        &[$(($id, include_str!(concat!("../../resources/themes/", $id, ".json")))),+]
    };
}

/// Each built-in's id and its file's bytes, the two base themes first.
pub(super) const FILES: &[(&str, &str)] = builtin_files![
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
    FILES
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
pub(crate) fn default_theme() -> &'static Theme {
    base(true)
}

/// What the state file's theme id draws in: the user's theme of that id,
/// else that built-in, else the default, as a theme since removed does.
pub(crate) fn theme_or_default(id: &str, cx: &App) -> &'static Theme {
    known_theme(id, cx).unwrap_or_else(default_theme)
}

/// A theme the user installed, or a built-in, that a request may name.
pub(crate) fn known_theme(id: &str, cx: &App) -> Option<&'static Theme> {
    super::user_themes::user_theme(id, cx).or_else(|| builtin_theme(id))
}

/// What Settings > Appearance lists: the built-ins, a user theme standing in
/// for the built-in of its id, then the user's others.
pub(crate) fn every_theme(cx: &App) -> Vec<&'static Theme> {
    let users = super::user_themes::user_themes(cx);
    let builtins = BUILTINS.iter().map(|builtin| {
        users
            .iter()
            .copied()
            .find(|it| it.id == builtin.id)
            .unwrap_or(builtin)
    });
    let others = users
        .iter()
        .copied()
        .filter(|user| BUILTINS.iter().all(|builtin| builtin.id != user.id));
    builtins.chain(others).collect()
}

/// The built-in whose id the state file and `config global set themeID` name.
fn builtin_theme(id: &str) -> Option<&'static Theme> {
    let index = FILES.iter().position(|(file_id, _)| *file_id == id)?;
    Some(&BUILTINS[index])
}

/// Multishell Dark or Light: every key set, so each is what a user theme of
/// its `is_dark` falls back on.
pub(crate) fn base(is_dark: bool) -> &'static Theme {
    &BUILTINS[if is_dark { 0 } else { 1 }]
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_core::model::settings::DEFAULT_THEME_ID;

    use super::super::{InterfaceSection, Rgb, TerminalColorKey};
    use super::*;

    #[test]
    fn every_theme_lists_each_built_in_once_with_the_bases_first() {
        let ids: Vec<&str> = TestAppContext::single()
            .read(every_theme)
            .iter()
            .map(|it| it.id())
            .collect();
        assert_eq!(ids[..2], [DEFAULT_THEME_ID, "multishell.light"]);
        assert_eq!(ids.len(), FILES.len());
    }

    #[test]
    fn every_built_in_file_loads() {
        for (id, text) in FILES {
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
                        .map(|it| (false, it)),
                );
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
        assert_eq!(base(true).id, "multishell.dark");
        assert!(!base(false).is_dark);
        assert_eq!(base(false).id, "multishell.light");
        assert_eq!(default_theme(), base(true));
    }

    #[test]
    fn a_saved_theme_id_draws_its_builtin_and_one_no_builtin_has_draws_the_default() {
        assert_eq!(default_theme().id, DEFAULT_THEME_ID);
        TestAppContext::single().read(|cx| {
            assert_eq!(theme_or_default("nord", cx).id, "nord");
            assert_eq!(
                theme_or_default("a-theme-since-removed", cx),
                default_theme()
            );
        });
    }

    #[test]
    fn each_built_in_rings_in_its_own_colour() {
        for theme in BUILTINS.iter() {
            let ring = theme.terminal_rgb(TerminalColorKey::FocusRing);
            assert!(ring.is_some(), "{} draws no focus ring", theme.id);
            assert_ne!(
                ring,
                theme.terminal_rgb(TerminalColorKey::SelectionBackground),
                "{} rings in its selection colour, which is mixed to sit under text",
                theme.id
            );
        }
    }

    #[test]
    fn ten_editor_themes_ship_after_the_two_base_ones() {
        let ids: Vec<&str> = BUILTINS.iter().map(|it| it.id.as_str()).collect();
        let files: Vec<&str> = FILES.iter().map(|(id, _)| *id).collect();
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
