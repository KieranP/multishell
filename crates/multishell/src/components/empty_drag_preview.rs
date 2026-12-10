//! What follows the pointer through a drag that moves the thing itself.

use gpui::{Context, IntoElement, Render, Window, div};

pub(crate) struct EmptyDragPreview;

impl Render for EmptyDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<EmptyDragPreview>) -> impl IntoElement {
        div()
    }
}
