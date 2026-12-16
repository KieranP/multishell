//! What a pane draws over its terminal to say where the keyboard is: a fade
//! on every other pane, a ring on this one. See appearance/window-chrome.md.

use gpui::{Div, Hsla, div, prelude::*};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FocusMarks {
    pub(crate) fade: Option<Hsla>,
    pub(crate) ring: Option<Hsla>,
}

impl FocusMarks {
    pub(super) fn layers(self) -> impl Iterator<Item = Div> {
        let layer = || div().absolute().top_0().left_0().size_full();
        let fade = self.fade.map(|color| layer().bg(color));
        let ring = self
            .ring
            .map(|color| layer().border_1().border_color(color));
        fade.into_iter().chain(ring)
    }
}
