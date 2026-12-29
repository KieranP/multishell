//! The chevron a row that opens starts with, turned down while it is open.

use crate::components::icon_glyph::icon_glyph;
use gpui::{Hsla, Svg, Transformation, percentage, prelude::*};

use crate::icons::Icon;

pub const CHEVRON_SELECTOR: &str = "disclosure-chevron";

/// A quarter turn down while what it collapses shows.
fn chevron_turn(is_expanded: bool) -> f32 {
    if is_expanded { 0.25 } else { 0.0 }
}

pub fn disclosure_chevron(is_expanded: bool, size: f32, color: Hsla) -> Svg {
    icon_glyph(Icon::ChevronRight, size, color)
        .debug_selector(|| CHEVRON_SELECTOR.to_owned())
        .with_transformation(Transformation::rotate(percentage(chevron_turn(
            is_expanded,
        ))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chevron_is_a_quarter_turn_down_while_what_it_collapses_shows() {
        assert_eq!((chevron_turn(true), chevron_turn(false)), (0.25, 0.0));
    }
}
