use gpui::{Context, Window, div, prelude::*};

/// The window's root: the sidebar, the tab area and the panel.
pub(crate) struct Workspace {}

impl Workspace {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}
