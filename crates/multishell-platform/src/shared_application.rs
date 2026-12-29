//! AppKit's one object for the app, and the event it is handling.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSEvent, NSEventType};

/// `None` off the main thread, the only one AppKit is used on.
pub(crate) fn shared_application() -> Option<Retained<NSApplication>> {
    MainThreadMarker::new().map(NSApplication::sharedApplication)
}

/// What AppKit still has as its current event while GPUI hands it on, where it is of `kinds`.
pub(crate) fn current_event_of(kinds: &[NSEventType]) -> Option<Retained<NSEvent>> {
    let event = shared_application()?.currentEvent()?;
    kinds.contains(&event.r#type()).then_some(event)
}
