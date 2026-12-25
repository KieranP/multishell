//! Where a click, drag or wheel turn goes: to a program that asked for the
//! mouse, or to selection and the scrollback, by Ghostty's `Surface.zig` rules.

use gpui::{Modifiers, MouseButton, NavigationDirection};
use libghostty_vt::mouse::Button;

use super::config::MouseShiftCapture;

/// Whether the program has the mouse, and whether Shift takes it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseCapture {
    is_reporting: bool,
    is_shift_captured: bool,
}

impl MouseCapture {
    /// Reported only while the user's `mouse-reporting` allows it and the
    /// program asked, as Ghostty's `isMouseReporting`.
    pub fn new(
        mouse_reporting: bool,
        program_tracks_mouse: bool,
        shift_capture: MouseShiftCapture,
        program_asks_for_shift: Option<bool>,
    ) -> Self {
        Self {
            is_reporting: mouse_reporting && program_tracks_mouse,
            is_shift_captured: shift_capture.shift_goes_to_program(program_asks_for_shift),
        }
    }

    #[inline]
    pub fn is_reporting(self) -> bool {
        self.is_reporting
    }

    /// A press or release; with Shift held it selects instead, as in Kitty.
    #[inline]
    pub fn takes_button(self, is_shift_held: bool) -> bool {
        self.is_reporting && !(is_shift_held && !self.is_shift_captured)
    }

    /// Shift keeps only a drag back: a hover with it held still reports.
    #[inline]
    pub fn takes_motion(self, is_shift_held: bool, is_button_down: bool) -> bool {
        self.is_reporting && !(is_shift_held && !self.is_shift_captured && is_button_down)
    }
}

/// Whether the keys held ask for the link under the pointer: `link_key` alone, which a mouse report
/// has no room for, or with the Shift that takes the mouse back from a program.
pub fn asks_for_link(capture: MouseCapture, held: Modifiers, link_key: Modifiers) -> bool {
    let with_shift = Modifiers {
        shift: true,
        ..link_key
    };
    let shift_takes_mouse_back = capture.is_reporting() && !capture.takes_button(true);
    held == link_key || shift_takes_mouse_back && held == with_shift
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelRoute {
    /// Arrow keys, for a program on the other screen with alternate scroll.
    Arrows,
    /// Wheel buttons, for a program that has the mouse.
    Program,
    Scrollback,
}

/// Arrows only where the program did not ask for the mouse itself, whether
/// or not the user lets it be reported.
pub fn wheel_route(
    is_alternate_screen: bool,
    has_alternate_scroll: bool,
    program_tracks_mouse: bool,
    capture: MouseCapture,
) -> WheelRoute {
    if is_alternate_screen && has_alternate_scroll && !program_tracks_mouse {
        WheelRoute::Arrows
    } else if capture.is_reporting() {
        WheelRoute::Program
    } else {
        WheelRoute::Scrollback
    }
}

/// The arrow Ghostty writes for each row the wheel turns, in the program's
/// cursor key mode.
pub fn wheel_arrow(rows: i32, has_application_cursor_keys: bool) -> &'static [u8] {
    match (rows > 0, has_application_cursor_keys) {
        (true, true) => b"\x1bOA",
        (false, true) => b"\x1bOB",
        (true, false) => b"\x1b[A",
        (false, false) => b"\x1b[B",
    }
}

/// The button and keys as they were pressed. GPUI makes a Mac's Control-click a right
/// click, for the menu a pane has none of.
pub fn as_clicked(
    button: MouseButton,
    held: Modifiers,
    is_control_click: bool,
) -> (MouseButton, Modifiers) {
    if !is_control_click {
        return (button, held);
    }
    let with_control = Modifiers {
        control: true,
        ..held
    };
    (MouseButton::Left, with_control)
}

/// Back and forward are xterm's buttons 8 and 9, as Ghostty's macOS app
/// names AppKit's fourth and fifth.
pub fn program_button(button: MouseButton) -> Button {
    match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Navigate(NavigationDirection::Back) => Button::Eight,
        MouseButton::Navigate(NavigationDirection::Forward) => Button::Nine,
    }
}

/// AppKit's sixth button and on, numbered as Ghostty's macOS app numbers them.
#[cfg(any(target_os = "macos", test))]
pub fn extra_program_button(appkit_number: isize) -> Option<Button> {
    match appkit_number {
        5 => Some(Button::Six),
        6 => Some(Button::Seven),
        7 => Some(Button::Four),
        8 => Some(Button::Five),
        9 => Some(Button::Ten),
        10 => Some(Button::Eleven),
        _ => None,
    }
}

/// Ghostty reports motion with the first button held, in its own order.
pub fn first_held(held: &[MouseButton]) -> Option<MouseButton> {
    held.iter()
        .copied()
        .min_by_key(|button| program_button(*button) as i32)
}

/// Held buttons a move with none pressed shows were let go unheard, as over
/// a pane not painted then. X11 never names back or forward in a move.
pub fn released_unheard(held: &[MouseButton], pressed: Option<MouseButton>) -> Vec<MouseButton> {
    if pressed.is_some() {
        return Vec::new();
    }
    held.iter()
        .copied()
        .filter(|button| !matches!(button, MouseButton::Navigate(_)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture(shift_capture: MouseShiftCapture) -> MouseCapture {
        MouseCapture::new(true, true, shift_capture, None)
    }

    #[test]
    fn the_mouse_is_reported_only_when_the_program_asks_and_the_user_allows() {
        assert!(MouseCapture::new(true, true, MouseShiftCapture::False, None).is_reporting());
        assert!(!MouseCapture::new(false, true, MouseShiftCapture::False, None).is_reporting());
        assert!(!MouseCapture::new(true, false, MouseShiftCapture::False, None).is_reporting());
    }

    #[test]
    fn shift_takes_a_click_back_for_selection_unless_the_user_lets_programs_keep_it() {
        assert!(capture(MouseShiftCapture::False).takes_button(false));
        assert!(!capture(MouseShiftCapture::False).takes_button(true));
        assert!(!capture(MouseShiftCapture::Never).takes_button(true));
        assert!(capture(MouseShiftCapture::Always).takes_button(true));
    }

    #[test]
    fn a_program_that_asks_for_shift_or_gives_it_up_is_heard_unless_the_user_says_always_or_never()
    {
        let takes_shift =
            |setting, asks| MouseCapture::new(true, true, setting, Some(asks)).takes_button(true);
        for setting in [MouseShiftCapture::False, MouseShiftCapture::True] {
            assert!(takes_shift(setting, true));
            assert!(!takes_shift(setting, false));
        }
        assert!(takes_shift(MouseShiftCapture::Always, false));
        assert!(!takes_shift(MouseShiftCapture::Never, true));
    }

    #[test]
    fn shift_takes_back_a_drag_but_not_a_hover() {
        let capture = capture(MouseShiftCapture::False);
        assert!(capture.takes_motion(true, false));
        assert!(!capture.takes_motion(true, true));
        assert!(capture.takes_motion(false, true));
    }

    #[test]
    fn only_the_link_key_alone_asks_for_a_link() {
        let free = MouseCapture::new(true, false, MouseShiftCapture::False, None);
        let link_key = Modifiers::command();
        let with_shift = Modifiers {
            shift: true,
            ..link_key
        };
        assert!(asks_for_link(free, link_key, link_key));
        assert!(!asks_for_link(free, Modifiers::none(), link_key));
        assert!(!asks_for_link(free, with_shift, link_key));
    }

    #[test]
    fn a_program_holding_the_mouse_gives_links_up_to_shift_unless_it_keeps_shift() {
        let link_key = Modifiers::command();
        let with_shift = Modifiers {
            shift: true,
            ..link_key
        };
        let gives_shift_up = capture(MouseShiftCapture::False);
        assert!(asks_for_link(gives_shift_up, link_key, link_key));
        assert!(asks_for_link(gives_shift_up, with_shift, link_key));
        let keeps_shift = capture(MouseShiftCapture::Always);
        assert!(asks_for_link(keeps_shift, link_key, link_key));
        assert!(!asks_for_link(keeps_shift, with_shift, link_key));
    }

    #[test]
    fn the_wheel_is_arrows_on_the_other_screen_only_while_no_program_tracks_the_mouse() {
        let reporting = capture(MouseShiftCapture::False);
        let off = MouseCapture::new(false, true, MouseShiftCapture::False, None);
        assert_eq!(wheel_route(true, true, false, off), WheelRoute::Arrows);
        assert_eq!(
            wheel_route(true, true, true, reporting),
            WheelRoute::Program
        );
        assert_eq!(wheel_route(true, true, true, off), WheelRoute::Scrollback);
        assert_eq!(wheel_route(false, true, false, off), WheelRoute::Scrollback);
        assert_eq!(wheel_route(true, false, false, off), WheelRoute::Scrollback);
    }

    #[test]
    fn back_and_forward_are_reported_as_buttons_eight_and_nine() {
        assert_eq!(program_button(MouseButton::Left), Button::Left);
        assert_eq!(
            program_button(MouseButton::Navigate(NavigationDirection::Back)),
            Button::Eight
        );
        assert_eq!(
            program_button(MouseButton::Navigate(NavigationDirection::Forward)),
            Button::Nine
        );
    }

    #[test]
    fn buttons_past_forward_are_numbered_as_ghostty_numbers_them() {
        let numbered: Vec<_> = (4..12).map(extra_program_button).collect();
        assert_eq!(
            numbered,
            [
                None,
                Some(Button::Six),
                Some(Button::Seven),
                Some(Button::Four),
                Some(Button::Five),
                Some(Button::Ten),
                Some(Button::Eleven),
                None,
            ]
        );
    }

    #[test]
    fn motion_reports_the_first_button_held_in_ghosttys_order() {
        let held = [MouseButton::Middle, MouseButton::Left];
        assert_eq!(first_held(&held), Some(MouseButton::Left));
        assert_eq!(first_held(&[]), None);
    }

    #[test]
    fn a_move_with_no_button_pressed_lets_go_of_all_but_back_and_forward() {
        let back = MouseButton::Navigate(NavigationDirection::Back);
        let held = [MouseButton::Left, back, MouseButton::Right];
        assert_eq!(
            released_unheard(&held, None),
            [MouseButton::Left, MouseButton::Right]
        );
        assert!(released_unheard(&held, Some(MouseButton::Left)).is_empty());
    }

    #[test]
    fn a_wheel_arrow_follows_the_programs_cursor_key_mode() {
        assert_eq!(wheel_arrow(1, false), b"\x1b[A");
        assert_eq!(wheel_arrow(-1, false), b"\x1b[B");
        assert_eq!(wheel_arrow(1, true), b"\x1bOA");
        assert_eq!(wheel_arrow(-1, true), b"\x1bOB");
    }
}
