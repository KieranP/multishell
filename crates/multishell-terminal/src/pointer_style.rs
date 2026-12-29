//! The pointer drawn over a pane: the one its program names (OSC 22), unless
//! the keys held say what a drag would select, by Ghostty's `surface_mouse.zig`.

use gpui::{CursorStyle, Modifiers};
use libghostty_vt::mouse::Shape;

/// Whether a drag with these keys selects a block of columns.
pub fn selects_rectangle(held: Modifiers) -> bool {
    match cfg!(target_os = "macos") {
        true => held.alt,
        false => held.alt && (held.control || held.platform),
    }
}

/// A program holding the mouse keeps it from a drag unless Shift is held too.
pub fn style_for_keys(held: Modifiers, program_tracks_mouse: bool) -> Option<CursorStyle> {
    if selects_rectangle(held) && (held.shift || !program_tracks_mouse) {
        Some(CursorStyle::Crosshair)
    } else if held.shift {
        Some(CursorStyle::IBeam)
    } else {
        None
    }
}

/// How a link under the pointer is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkLook {
    pub is_underlined: bool,
    pub pointer: CursorStyle,
}

/// A program hearing the click keeps its own text and any pointer it chose,
/// so there the hand goes only over the arrow it has by default.
pub fn link_look(program_hears_click: bool, pointer: CursorStyle) -> LinkLook {
    let keeps_pointer = program_hears_click && pointer != CursorStyle::Arrow;
    LinkLook {
        is_underlined: !program_hears_click,
        pointer: match keeps_pointer {
            true => pointer,
            false => CursorStyle::PointingHand,
        },
    }
}

/// `None` for a shape GPUI has no cursor for, which leaves the one before it.
pub fn style_for_shape(shape: Shape) -> Option<CursorStyle> {
    Some(match shape {
        Shape::Default => CursorStyle::Arrow,
        Shape::Text => CursorStyle::IBeam,
        Shape::VerticalText => CursorStyle::IBeamCursorForVerticalLayout,
        Shape::Pointer => CursorStyle::PointingHand,
        Shape::Crosshair => CursorStyle::Crosshair,
        Shape::ContextMenu => CursorStyle::ContextualMenu,
        Shape::Alias => CursorStyle::DragLink,
        Shape::Copy => CursorStyle::DragCopy,
        Shape::NotAllowed | Shape::NoDrop => CursorStyle::OperationNotAllowed,
        Shape::Grab => CursorStyle::OpenHand,
        Shape::Grabbing => CursorStyle::ClosedHand,
        Shape::EResize | Shape::WResize | Shape::EwResize => CursorStyle::ResizeLeftRight,
        Shape::NResize | Shape::SResize | Shape::NsResize => CursorStyle::ResizeUpDown,
        Shape::ColResize => CursorStyle::ResizeColumn,
        Shape::RowResize => CursorStyle::ResizeRow,
        Shape::NwResize | Shape::SeResize | Shape::NwseResize => CursorStyle::ResizeUpLeftDownRight,
        Shape::NeResize | Shape::SwResize | Shape::NeswResize => CursorStyle::ResizeUpRightDownLeft,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_over_a_program_holding_the_mouse_needs_shift() {
        let alt = Modifiers {
            alt: true,
            control: true,
            ..Modifiers::none()
        };
        let with_shift = Modifiers { shift: true, ..alt };
        assert_eq!(style_for_keys(alt, false), Some(CursorStyle::Crosshair));
        assert_eq!(style_for_keys(alt, true), None);
        let over_program = style_for_keys(with_shift, true);
        assert_eq!(over_program, Some(CursorStyle::Crosshair));
    }

    #[test]
    fn each_shape_the_mac_has_a_cursor_for_gets_it_and_another_none() {
        for (shape, cursor) in [
            (Shape::Default, Some(CursorStyle::Arrow)),
            (Shape::Text, Some(CursorStyle::IBeam)),
            (
                Shape::VerticalText,
                Some(CursorStyle::IBeamCursorForVerticalLayout),
            ),
            (Shape::Pointer, Some(CursorStyle::PointingHand)),
            (Shape::Grab, Some(CursorStyle::OpenHand)),
            (Shape::Grabbing, Some(CursorStyle::ClosedHand)),
            (Shape::Crosshair, Some(CursorStyle::Crosshair)),
            (Shape::ContextMenu, Some(CursorStyle::ContextualMenu)),
            (Shape::NotAllowed, Some(CursorStyle::OperationNotAllowed)),
            (Shape::WResize, Some(CursorStyle::ResizeLeftRight)),
            (Shape::EResize, Some(CursorStyle::ResizeLeftRight)),
            (Shape::EwResize, Some(CursorStyle::ResizeLeftRight)),
            (Shape::ColResize, Some(CursorStyle::ResizeColumn)),
            (Shape::NResize, Some(CursorStyle::ResizeUpDown)),
            (Shape::SResize, Some(CursorStyle::ResizeUpDown)),
            (Shape::NsResize, Some(CursorStyle::ResizeUpDown)),
            (Shape::RowResize, Some(CursorStyle::ResizeRow)),
            (Shape::Wait, None),
        ] {
            assert_eq!(style_for_shape(shape), cursor, "{shape:?}");
        }
    }

    #[test]
    fn a_link_is_underlined_under_a_hand_but_over_a_program_only_turns_its_arrow_to_one() {
        let look = |program_hears_click, pointer| {
            let look = link_look(program_hears_click, pointer);
            (look.is_underlined, look.pointer)
        };
        assert_eq!(
            look(false, CursorStyle::IBeam),
            (true, CursorStyle::PointingHand)
        );
        assert_eq!(
            look(true, CursorStyle::Arrow),
            (false, CursorStyle::PointingHand)
        );
        assert_eq!(look(true, CursorStyle::IBeam), (false, CursorStyle::IBeam));
    }
}
