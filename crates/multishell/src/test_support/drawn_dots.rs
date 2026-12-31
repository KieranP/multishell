use gpui::{Bounds, Pixels, VisualTestContext, px};

/// Whether the last frame holds a filled shape `side` wide centred in `area`.
pub(crate) fn draws_a_dot(area: Bounds<Pixels>, side: f32, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let area = area.scale(scale);
        window.painted_quads().iter().any(|quad| {
            let width = quad.bounds.size.width - px(side).scale(scale);
            let is_side = width < px(0.5).scale(scale) && width > px(-0.5).scale(scale);
            is_side && area.contains(&quad.bounds.center())
        })
    })
}
