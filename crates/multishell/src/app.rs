use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions, actions,
    prelude::*, px, size,
};

use crate::workspace::Workspace;

actions!(multishell, [Quit]);

const APP_NAME: &str = "Multishell";
const INITIAL_WINDOW_WIDTH: f32 = 1200.0;
const INITIAL_WINDOW_HEIGHT: f32 = 800.0;

/// Starts the app and opens the workspace window; returns when the app quits.
pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        bind_keys(cx);
        cx.set_menus([Menu::new(APP_NAME).items([MenuItem::action("Quit Multishell", Quit)])]);
        open_workspace_window(cx);
        cx.activate(true);
    });
}

fn bind_keys(cx: &mut App) {
    // `secondary` is Cmd on macOS and Ctrl elsewhere.
    match KeyBinding::load("secondary-q", Box::new(Quit), None, false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(error) => log_error("binding Quit", &error),
    }
}

fn open_workspace_window(cx: &mut App) {
    let bounds = Bounds::centered(
        None,
        size(px(INITIAL_WINDOW_WIDTH), px(INITIAL_WINDOW_HEIGHT)),
        cx,
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            ..Default::default()
        }),
        app_id: Some(APP_NAME.to_lowercase()),
        ..Default::default()
    };
    cx.open_window(options, |_, cx| cx.new(|_| Workspace::new()))
        .detach_and_log_err(cx);
}

fn log_error(doing: &str, error: &dyn std::fmt::Display) {
    eprintln!("multishell: {doing}: {error}");
}
