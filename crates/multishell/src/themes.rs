//! The themes there are to draw in: the built-ins, and the user's own beside or in place of them.

#[cfg(test)]
pub(crate) mod test_support;
mod user_themes;

use gpui::{App, Window};
use multishell_platform::set_native_controls_dark;
use multishell_ui::appearance::{Appearance, draw_window_in_theme};
use multishell_ui::theme::{Theme, builtin_theme, builtin_themes, default_theme};

pub(crate) use user_themes::{open_themes_folder, reload_user_themes, watch_user_themes};

use crate::finder_order::finder_order;
use crate::workspace::workspace_window;
use crate::workspace_state::change;

/// What the state file's theme id draws in: the user's theme of that id,
/// else that built-in, else the default, as a theme since removed does.
pub(crate) fn theme_or_default(id: &str, cx: &App) -> &'static Theme {
    known_theme(id, cx).unwrap_or_else(default_theme)
}

/// A theme the user installed, or a built-in, that a request may name.
pub(crate) fn known_theme(id: &str, cx: &App) -> Option<&'static Theme> {
    user_themes::user_theme(id, cx).or_else(|| builtin_theme(id))
}

/// What Settings > Appearance lists, by name: the built-ins, a user theme
/// standing in for the built-in of its id, and the user's others.
pub(crate) fn every_theme(cx: &App) -> Vec<&'static Theme> {
    user_themes::listed_themes(cx).map_or_else(|| by_name_with_builtins(&[]), <[_]>::to_vec)
}

fn by_name_with_builtins(users: &[&'static Theme]) -> Vec<&'static Theme> {
    let builtins = builtin_themes().iter().map(|builtin| {
        users
            .iter()
            .copied()
            .find(|it| it.id() == builtin.id())
            .unwrap_or(builtin)
    });
    let others = users.iter().copied().filter(|user| {
        builtin_themes()
            .iter()
            .all(|builtin| builtin.id() != user.id())
    });
    let mut themes: Vec<&'static Theme> = builtins.chain(others).collect();
    themes.sort_by(|a, b| finder_order(a.name(), b.name()).then_with(|| a.id().cmp(b.id())));
    themes
}

pub(crate) fn apply_theme(theme: &'static Theme, cx: &mut App) {
    change(cx, |store| store.set_theme_id(theme.id()));
    draw_in_theme(theme, cx);
}

/// The workspace window's sheets, alerts and menus take the theme's light or dark; another
/// window's follow the system.
pub(crate) fn follow_theme(window: &Window, cx: &mut App) {
    draw_window_in_theme(window, cx);
    set_native_controls_dark(cx.global::<Appearance>().theme.is_dark(), window, cx);
}

/// The chrome and every pane.
fn draw_in_theme(theme: &'static Theme, cx: &mut App) {
    cx.global_mut::<Appearance>().theme = theme;
    if let Some(handle) = workspace_window(cx) {
        let _closed = handle.update(cx, |workspace, window, cx| {
            follow_theme(window, cx);
            let panes = workspace.panes().clone();
            panes.update(cx, |panes, cx| panes.set_theme(theme, cx));
        });
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn every_theme_lists_each_built_in_once_by_name() {
        let cx = TestAppContext::single();
        let names: Vec<&str> = cx.read(every_theme).iter().map(|it| it.name()).collect();
        assert_eq!(
            names,
            [
                "Catppuccin Frappé",
                "Catppuccin Latte",
                "Catppuccin Macchiato",
                "Catppuccin Mocha",
                "Dracula",
                "GitHub Dark Default",
                "GitHub Light Default",
                "Multishell Dark",
                "Multishell Light",
                "Nord",
                "One Dark",
                "Solarized Light",
            ]
        );
    }

    #[test]
    fn a_saved_theme_id_draws_its_builtin_and_one_no_builtin_has_draws_the_default() {
        TestAppContext::single().read(|cx| {
            assert_eq!(theme_or_default("nord", cx).id(), "nord");
            assert_eq!(
                theme_or_default("a-theme-since-removed", cx),
                default_theme()
            );
        });
    }
}
