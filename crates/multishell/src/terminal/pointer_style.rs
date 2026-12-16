//! The pointer drawn over a pane: the one its program names (OSC 22), unless
//! the keys held say what a drag would select, by Ghostty's `surface_mouse.zig`.

use gpui::{CursorStyle, Modifiers};
use libghostty_vt::mouse::Shape;

/// Whether a drag with these keys selects a block of columns.
pub(crate) fn selects_rectangle(held: Modifiers) -> bool {
    match cfg!(target_os = "macos") {
        true => held.alt,
        false => held.alt && (held.control || held.platform),
    }
}

/// A program holding the mouse keeps it from a drag unless Shift is held too.
pub(crate) fn style_for_keys(held: Modifiers, program_tracks_mouse: bool) -> Option<CursorStyle> {
    if selects_rectangle(held) && (held.shift || !program_tracks_mouse) {
        Some(CursorStyle::Crosshair)
    } else if held.shift {
        Some(CursorStyle::IBeam)
    } else {
        None
    }
}

/// `None` for a shape GPUI has no cursor for, which leaves the one before it.
pub(crate) fn style_for_shape(shape: Shape) -> Option<CursorStyle> {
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
}
