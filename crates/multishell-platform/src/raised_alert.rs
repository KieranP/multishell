//! What GPUI has no call for on an alert AppKit drew for it: taking it down, and
//! buttons drawn red.

use std::time::Duration;

use gpui::{App, AsyncApp, Window};
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSButton, NSColor, NSTextField, NSView, NSWindow};
use objc2_foundation::NSString;

use crate::native_window::native_window;

/// The alert of one title over one window, which another window may have too.
#[derive(Clone)]
pub struct RaisedAlert {
    /// Weak, as an alert may outlast its window.
    window: Weak<NSWindow>,
    title: String,
}

impl RaisedAlert {
    pub fn over(window: &Window, title: &str) -> RaisedAlert {
        let window = native_window(window);
        RaisedAlert {
            window: window.as_ref().map(Weak::from_retained).unwrap_or_default(),
            title: title.to_owned(),
        }
    }

    /// Answers it with its button at `answer`. Takes the app unborrowed, as
    /// AppKit calls back into it from here.
    pub fn dismiss(&self, answer: usize, _: &mut AsyncApp) {
        let (Ok(answer), Some(window)) = (isize::try_from(answer), self.window.load()) else {
            return;
        };
        for sheet in self.sheets_over(&window) {
            window.endSheet_returnCode(&sheet, answer);
        }
    }

    /// Draws its `buttons` red, the first still answering Return; see
    /// docs/design/smaller-decisions.md for why it takes more than one pass.
    pub fn redden(&self, buttons: Vec<String>, cx: &mut App) {
        const PASSES_AFTER: [Duration; 3] = [
            Duration::ZERO,
            Duration::from_millis(50),
            Duration::from_millis(400),
        ];
        let alert = self.clone();
        cx.spawn(async move |cx| {
            for wait in PASSES_AFTER {
                if !wait.is_zero() {
                    cx.background_executor().timer(wait).await;
                }
                let Some(window) = alert.window.load() else {
                    return;
                };
                for sheet in alert.sheets_over(&window) {
                    if let Some(content) = sheet.contentView() {
                        redden_buttons(&buttons, &content);
                    }
                }
            }
        })
        .detach();
    }

    fn sheets_over(&self, window: &NSWindow) -> Vec<Retained<NSWindow>> {
        let mut sheets = window.sheets().to_vec();
        sheets.retain(|sheet| {
            let content = sheet.contentView();
            content.is_some_and(|it| shows(&self.title, &it))
        });
        sheets
    }
}

fn redden_buttons(titles: &[String], view: &NSView) {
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

fn shows(text: &str, view: &NSView) -> bool {
    view.downcast_ref::<NSTextField>()
        .is_some_and(|field| field.stringValue().to_string() == text)
        || view.subviews().iter().any(|inner| shows(text, &inner))
}
