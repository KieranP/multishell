//! What GPUI has no call for on an alert it raised: taking it down, and buttons
//! drawn red.

use gpui::{App, AsyncApp};

/// Answers the alert titled `title` with its button at `answer`. Never called
/// with the app borrowed, as AppKit calls back into it from here.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn dismiss_alert(title: &str, answer: usize, _: &mut AsyncApp) {
    let Ok(answer) = isize::try_from(answer) else {
        return;
    };
    for (window, sheet) in alerts_titled(title) {
        window.endSheet_returnCode(&sheet, answer);
    }
}

/// Draws the alert's `buttons` red, the first still answering Return; see
/// Docs/design/smaller-decisions.md for why it takes more than one pass.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn redden_alert(title: &str, buttons: Vec<String>, cx: &mut App) {
    use std::time::Duration;

    const PASSES_AFTER: [Duration; 3] = [
        Duration::ZERO,
        Duration::from_millis(50),
        Duration::from_millis(400),
    ];
    let title = title.to_owned();
    cx.spawn(async move |cx| {
        for wait in PASSES_AFTER {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            for (_, sheet) in alerts_titled(&title) {
                if let Some(content) = sheet.contentView() {
                    redden_buttons(&buttons, &content);
                }
            }
        }
    })
    .detach();
}

#[cfg(all(target_os = "macos", not(test)))]
fn redden_buttons(titles: &[String], view: &objc2_app_kit::NSView) {
    use objc2_app_kit::{NSButton, NSColor};
    use objc2_foundation::NSString;

    if let Some(button) = view.downcast_ref::<NSButton>() {
        let title = button.title().to_string();
        if titles.contains(&title) {
            button.setHasDestructiveAction(true);
        }
        if titles.first() == Some(&title) {
            button.setKeyEquivalent(&NSString::from_str("\r"));
            button.setBezelColor(Some(&NSColor::systemRedColor()));
        }
    }
    for inner in view.subviews() {
        redden_buttons(titles, &inner);
    }
}

#[cfg(all(target_os = "macos", not(test)))]
type SheetOverWindow = (
    objc2::rc::Retained<objc2_app_kit::NSWindow>,
    objc2::rc::Retained<objc2_app_kit::NSWindow>,
);

#[cfg(all(target_os = "macos", not(test)))]
fn alerts_titled(title: &str) -> Vec<SheetOverWindow> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let Some(main_thread) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let mut alerts = Vec::new();
    for window in NSApplication::sharedApplication(main_thread).windows() {
        for sheet in window.sheets() {
            if sheet.contentView().is_some_and(|it| shows(title, &it)) {
                alerts.push((window.clone(), sheet));
            }
        }
    }
    alerts
}

#[cfg(all(target_os = "macos", not(test)))]
fn shows(text: &str, view: &objc2_app_kit::NSView) -> bool {
    view.downcast_ref::<objc2_app_kit::NSTextField>()
        .is_some_and(|field| field.stringValue().to_string() == text)
        || view.subviews().iter().any(|inner| shows(text, &inner))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn dismiss_alert(title: &str, answer: usize, cx: &mut AsyncApp) {
    cx.update(|cx| crate::components::drawn_alert::answer(title, answer, cx));
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn redden_alert(title: &str, buttons: Vec<String>, cx: &mut App) {
    crate::components::drawn_alert::redden(title, buttons, cx);
}
