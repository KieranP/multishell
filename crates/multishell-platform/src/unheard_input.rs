//! What AppKit or GPUI hands to no view: a key let go while Command is held, and a mouse button
//! past forward. docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "no crate wraps an event monitor safely")]

use std::ffi::CStr;
use std::ptr::{self, NonNull};

use block2::RcBlock;
use gpui::{App, Global};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// What GPUI names the class of the view it draws a window in.
const GPUI_VIEW: &CStr = c"GPUIView";
/// AppKit's number for the first button GPUI drops.
const FIRST_UNHEARD_BUTTON: isize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnheardButton {
    pub number: isize,
    pub is_down: bool,
}

struct EventMonitor(#[expect(dead_code, reason = "kept as the monitor lasts")] Retained<AnyObject>);

impl Global for EventMonitor {}

/// `None` where AppKit gives no monitor, and once one is there: a second would hear each event too.
pub fn hear_unheard_input(cx: &mut App) -> Option<UnboundedReceiver<UnheardButton>> {
    if cx.has_global::<EventMonitor>() {
        return None;
    }
    let (sender, buttons) = unbounded_channel();
    let hear = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit holds the event until this returns.
        match is_taken(unsafe { event.as_ref() }, &sender) {
            true => ptr::null_mut(),
            false => event.as_ptr(),
        }
    });
    let mask = NSEventMask::KeyUp | NSEventMask::OtherMouseDown | NSEventMask::OtherMouseUp;
    // SAFETY: the block returns the event it was given or null.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &hear) };
    cx.set_global(EventMonitor(monitor?));
    Some(buttons)
}

/// AppKit sees no more of an event that is taken.
fn is_taken(event: &NSEvent, buttons: &UnboundedSender<UnheardButton>) -> bool {
    let kind = event.r#type();
    if kind != NSEventType::KeyUp {
        let button = UnheardButton {
            number: event.buttonNumber(),
            is_down: kind == NSEventType::OtherMouseDown,
        };
        return button.number >= FIRST_UNHEARD_BUTTON && buttons.send(button).is_ok();
    }
    if !event
        .modifierFlags()
        .contains(NSEventModifierFlags::Command)
    {
        return false;
    }
    let view = MainThreadMarker::new()
        .and_then(|main_thread| event.window(main_thread))
        .and_then(|window| window.firstResponder())
        .filter(|responder| responder.class().name() == GPUI_VIEW);
    if let Some(view) = &view {
        view.keyUp(event);
    }
    view.is_some()
}

#[cfg(test)]
mod tests {
    // Linked for the view class it registers as the program loads.
    use gpui::TestAppContext;
    use gpui_platform as _;
    use objc2::runtime::AnyClass;
    use objc2_foundation::{NSObject, NSPoint, NSString};

    use super::*;

    fn is_key_up_taken(held: NSEventModifierFlags) -> bool {
        let nothing_typed = NSString::new();
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyUp,
            NSPoint::ZERO,
            held,
            0.0,
            0,
            None,
            &nothing_typed,
            &nothing_typed,
            false,
            0,
        )
        .unwrap();
        let (sender, _buttons) = unbounded_channel();
        is_taken(&event, &sender)
    }

    #[test]
    fn gpui_draws_a_window_in_a_view_of_the_class_looked_for() {
        assert!(AnyClass::get(GPUI_VIEW).is_some());
    }

    #[test]
    fn a_key_let_go_without_command_or_in_no_window_is_left_to_appkit() {
        assert!(!is_key_up_taken(NSEventModifierFlags::empty()));
        assert!(!is_key_up_taken(NSEventModifierFlags::Command));
    }

    #[test]
    fn a_second_call_adds_no_second_monitor() {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            let monitor = NSObject::new();
            cx.set_global(EventMonitor(Retained::into_super(monitor)));
            assert!(hear_unheard_input(cx).is_none());
        });
    }
}
