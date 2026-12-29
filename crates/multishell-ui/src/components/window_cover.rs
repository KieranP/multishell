//! What is drawn over the rest of a window says so while it is up: the compositor's glyphs are
//! above all GPUI draws. See docs/design/appearance/moving-glyphs.md.

use gpui::{App, Context, Global, IntoElement, Window, div, prelude::*};

#[derive(Default)]
struct CoversUp(usize);

impl Global for CoversUp {}

struct CoverUp;

impl CoverUp {
    fn new(cx: &mut Context<CoverUp>) -> CoverUp {
        cx.default_global::<CoversUp>().0 += 1;
        cx.refresh_windows();
        cx.on_release(|_, cx| {
            cx.default_global::<CoversUp>().0 -= 1;
            cx.refresh_windows();
        })
        .detach();
        CoverUp
    }
}

pub fn is_a_cover_up(cx: &App) -> bool {
    cx.try_global::<CoversUp>()
        .is_some_and(|covers| covers.0 > 0)
}

/// A child of whatever covers the window, taking no room there. One to an element with an id.
#[derive(IntoElement)]
pub struct WindowCover;

impl RenderOnce for WindowCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.use_keyed_state("window-cover", cx, |_, cx| CoverUp::new(cx));
        div().absolute().size_0()
    }
}
