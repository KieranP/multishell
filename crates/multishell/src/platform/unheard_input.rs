//! What AppKit or GPUI hands to no view: a key let go while Command is held, and a mouse button
//! past forward. Docs/develop/rust-port.md lists the safe ways tried.
#![expect(unsafe_code, reason = "no crate wraps an event monitor safely")]

use std::ptr::{self, NonNull};

use block2::RcBlock;
use gpui::{App, Global};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// AppKit's number for the first button GPUI drops.
const FIRST_UNHEARD_BUTTON: isize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UnheardButton {
    pub(crate) number: isize,
    pub(crate) is_down: bool,
}

struct EventMonitor(#[expect(dead_code, reason = "kept as the monitor lasts")] Retained<AnyObject>);

impl Global for EventMonitor {}

/// `None` where AppKit gives no monitor.
pub(crate) fn hear_unheard_input(cx: &mut App) -> Option<UnboundedReceiver<UnheardButton>> {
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
        .filter(|responder| responder.class().name() == c"GPUIView");
    if let Some(view) = &view {
        view.keyUp(event);
    }
    view.is_some()
}
