//! What the stand-ins were asked of the desktop, oldest first.

use std::path::PathBuf;

use gpui::{App, Global};

pub(crate) enum DesktopAsk {
    Beep,
    BringForward,
    DiscardComposition,
    OpenAsText(PathBuf),
    OpenInApplication(&'static str, PathBuf),
    OpenInBrowser(PathBuf),
    OpenInDefaultApplication(PathBuf),
    OpenUrl(String),
    Quit,
    Reveal(PathBuf),
}

#[derive(Default)]
struct DesktopAsks(Vec<DesktopAsk>);

impl Global for DesktopAsks {}

pub(crate) fn note_desktop_ask(ask: DesktopAsk, cx: &mut App) {
    cx.default_global::<DesktopAsks>().0.push(ask);
}

/// What `of_one_kind` takes from each ask of its kind.
fn asked<T>(cx: &App, of_one_kind: impl Fn(&DesktopAsk) -> Option<T>) -> Vec<T> {
    cx.try_global::<DesktopAsks>()
        .map(|asks| asks.0.iter().filter_map(of_one_kind).collect())
        .unwrap_or_default()
}

fn count_of(cx: &App, is_counted: impl Fn(&DesktopAsk) -> bool) -> usize {
    asked(cx, |ask| is_counted(ask).then_some(())).len()
}

pub fn application_opens_for_test(cx: &App) -> Vec<(&'static str, PathBuf)> {
    asked(cx, |ask| match ask {
        DesktopAsk::OpenInApplication(id, target) => Some((*id, target.clone())),
        _ => None,
    })
}

pub fn beeps_for_test(cx: &App) -> usize {
    count_of(cx, |ask| matches!(ask, DesktopAsk::Beep))
}

pub fn brings_forward_for_test(cx: &App) -> usize {
    count_of(cx, |ask| matches!(ask, DesktopAsk::BringForward))
}

pub fn browser_opens_for_test(cx: &App) -> Vec<PathBuf> {
    asked(cx, |ask| match ask {
        DesktopAsk::OpenInBrowser(target) => Some(target.clone()),
        _ => None,
    })
}

pub fn default_application_opens_for_test(cx: &App) -> Vec<PathBuf> {
    asked(cx, |ask| match ask {
        DesktopAsk::OpenInDefaultApplication(target) => Some(target.clone()),
        _ => None,
    })
}

pub fn discarded_compositions_for_test(cx: &App) -> usize {
    count_of(cx, |ask| matches!(ask, DesktopAsk::DiscardComposition))
}

pub fn opened_urls_for_test(cx: &App) -> Vec<String> {
    asked(cx, |ask| match ask {
        DesktopAsk::OpenUrl(url) => Some(url.clone()),
        _ => None,
    })
}

pub fn quits_for_test(cx: &App) -> usize {
    count_of(cx, |ask| matches!(ask, DesktopAsk::Quit))
}

pub fn revealed_paths_for_test(cx: &App) -> Vec<PathBuf> {
    asked(cx, |ask| match ask {
        DesktopAsk::Reveal(path) => Some(path.clone()),
        _ => None,
    })
}

pub fn text_editor_opens_for_test(cx: &App) -> Vec<PathBuf> {
    asked(cx, |ask| match ask {
        DesktopAsk::OpenAsText(target) => Some(target.clone()),
        _ => None,
    })
}
