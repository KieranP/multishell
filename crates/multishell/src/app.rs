use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    Action, App, Bounds, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, TitlebarOptions,
    WindowBounds, WindowOptions, actions, point, prelude::*, px, size,
};

use crate::appearance::{Appearance, ui_font_family};
use crate::components::text_field;
use crate::icons::Icons;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::screenshot;
use crate::tabs;
use crate::theme::default_theme;
use crate::workspace::Workspace;

actions!(multishell, [Quit]);

const APP_NAME: &str = "Multishell";
const INITIAL_WINDOW_WIDTH: f32 = 1200.0;
const INITIAL_WINDOW_HEIGHT: f32 = 800.0;
/// Centres macOS's 14 pt buttons in the 40 pt header band, and sets them as
/// far in from the window's left edge.
const TRAFFIC_LIGHT_INSET: f32 = 13.0;

/// Starts the app and opens the workspace window; returns when the app quits.
pub fn run() {
    let application = gpui_platform::application().with_assets(Icons);
    application.run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_global(Appearance {
            theme: default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            ui_font_family: ui_font_family(cx),
        });
        bind_keys(cx);
        cx.set_menus([Menu::new(APP_NAME).items([MenuItem::action("Quit Multishell", Quit)])]);
        let screenshot_path = screenshot::requested_path();
        let is_shooting = screenshot_path.is_some();
        open_workspace_window(cx, screenshot_path);
        // A shot runs beside the user's work, so it never takes focus from them.
        if !is_shooting {
            cx.activate(true);
        }
    });
}

fn bind_keys(cx: &mut App) {
    // `secondary` is Cmd on macOS and Ctrl elsewhere.
    match KeyBinding::load("secondary-q", Box::new(Quit), None, false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(error) => log_error("binding Quit", &error),
    }
    bind_keys_in(tabs::KEY_CONTEXT, tabs::shortcuts(), cx);
    bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
}

/// Keys as GPUI spells them and the action they run.
pub(crate) type Shortcut = (&'static str, Box<dyn Action>);

/// Binds each shortcut where the focused view's key context is `context`.
fn bind_keys_in(context: &str, shortcuts: Vec<Shortcut>, cx: &mut App) {
    let predicate = Rc::new(KeyBindingContextPredicate::Identifier(context.into()));
    for (keys, action) in shortcuts {
        match KeyBinding::load(keys, action, Some(predicate.clone()), false, None, cx) {
            Ok(binding) => cx.bind_keys([binding]),
            Err(error) => log_error(&format!("binding {keys}"), &error),
        }
    }
}

fn open_workspace_window(cx: &mut App, screenshot_path: Option<PathBuf>) {
    let window_size = screenshot::requested_window_size()
        .unwrap_or_else(|| size(px(INITIAL_WINDOW_WIDTH), px(INITIAL_WINDOW_HEIGHT)));
    let bounds = Bounds::centered(None, window_size, cx);
    let is_shooting = screenshot_path.is_some();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(TRAFFIC_LIGHT_INSET), px(TRAFFIC_LIGHT_INSET))),
        }),
        focus: !is_shooting,
        show: !is_shooting || screenshot::SHOWS_WINDOW_FOR_SHOT,
        app_id: Some(APP_NAME.to_lowercase()),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        // macOS 27 opens the content a point taller than asked; a resize holds.
        window.resize(window_size);
        if let Some(path) = screenshot_path {
            let handle = window.window_handle();
            // Queued behind the resize, which the platform applies on a later turn.
            cx.spawn(async move |cx| {
                let shot = handle.update(cx, |_, window, cx| {
                    screenshot::save_when_drawn_and_quit(window, cx, path);
                });
                if let Err(error) = shot {
                    log_error("taking the screenshot", &error);
                }
            })
            .detach();
        }
        cx.new(|cx| Workspace::new(window, cx))
    })
    .detach_and_log_err(cx);
}

pub(crate) fn log_error(doing: &str, error: &dyn std::fmt::Display) {
    eprintln!("multishell: {doing}: {error}");
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, OperatingSystem};

    use super::*;

    #[test]
    fn every_shortcut_parses_on_macos_and_linux() {
        for (keys, _) in tabs::shortcuts().iter().chain(&text_field::shortcuts()) {
            for os in [OperatingSystem::Mac, OperatingSystem::Linux] {
                assert!(
                    Keystroke::parse_with_os(keys, os).is_ok(),
                    "{keys} on {os:?}"
                );
            }
        }
    }
}
