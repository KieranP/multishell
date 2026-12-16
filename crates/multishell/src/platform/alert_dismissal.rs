//! Takes down an alert GPUI raised, which it has no call for.

use gpui::AsyncApp;

/// Answers the alert titled `title` with its button at `answer`. Never called
/// with the app borrowed, as AppKit calls back into it from here.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn dismiss_alert(title: &str, answer: usize, _: &mut AsyncApp) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let (Some(main_thread), Ok(answer)) = (MainThreadMarker::new(), isize::try_from(answer)) else {
        return;
    };
    for window in NSApplication::sharedApplication(main_thread).windows() {
        for sheet in window.sheets() {
            if sheet.contentView().is_some_and(|it| shows(title, &it)) {
                window.endSheet_returnCode(&sheet, answer);
            }
        }
    }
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
