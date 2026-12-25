//! A header band that stands in for the title bar the window hides, and the
//! controls it carries.

use gpui::{ClickEvent, StatefulInteractiveElement};
use multishell_core::process_log::log_error;
use multishell_platform::title_bar_double_clicked;

pub trait TitleBarElement: StatefulInteractiveElement + Sized {
    /// A double click on the band does what one on a title bar does.
    fn acts_as_title_bar(self) -> Self {
        self.on_click(|event: &ClickEvent, window, cx| {
            if event.click_count() == 2 && !window.default_prevented() {
                title_bar_double_clicked(window, log_error, cx);
            }
        })
    }

    /// For what sits on the band and has clicks of its own. The click is marked,
    /// not stopped, as a pane under a panel's edge still waits for the release.
    fn keeps_clicks_from_title_bar(self) -> Self {
        self.on_click(|_, window, _| window.prevent_default())
    }
}

impl<E: StatefulInteractiveElement> TitleBarElement for E {}
