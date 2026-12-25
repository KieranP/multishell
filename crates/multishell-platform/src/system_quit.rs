//! A quit from the Dock or at log out, held until the user answers: GPUI's delegate has no
//! say in one. docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "GPUI's delegate takes no method of ours")]

use std::cell::{Cell, OnceCell};
use std::mem;
use std::ptr;

use dispatch2::DispatchQueue;
use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use objc2_app_kit::NSApplicationTerminateReply;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::shared_application::shared_application;

#[derive(Clone, Copy, Debug, PartialEq)]
enum QuitState {
    Running,
    /// AppKit waits for the answer.
    Asking,
    Quitting,
}

thread_local! {
    static STATE: Cell<QuitState> = const { Cell::new(QuitState::Running) };
    static QUESTIONS: OnceCell<UnboundedSender<()>> = const { OnceCell::new() };
}

type ShouldTerminate =
    extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply;

/// Each message is a quit to answer, by `allow` or `refuse`. `None` where GPUI's delegate is not
/// as expected, which leaves such a quit unasked.
pub fn take_system_quits() -> Option<UnboundedReceiver<()>> {
    let delegate = AnyClass::get(c"GPUIApplicationDelegate")?;
    let (sender, questions) = unbounded_channel();
    QUESTIONS.with(|it| it.set(sender)).ok()?;
    let answer: ShouldTerminate = should_terminate;
    // SAFETY: the runtime calls it by the types below, which are its own.
    let implementation: Imp = unsafe { mem::transmute(answer) };
    // SAFETY: the class is registered, and one that has the method keeps its own.
    let is_added = unsafe {
        class_addMethod(
            ptr::from_ref(delegate).cast_mut(),
            sel!(applicationShouldTerminate:),
            implementation,
            c"Q@:@".as_ptr(),
        )
    };
    is_added.as_bool().then_some(questions)
}

extern "C-unwind" fn should_terminate(
    _: *mut AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    match STATE.get() {
        QuitState::Quitting => NSApplicationTerminateReply::TerminateNow,
        QuitState::Asking => NSApplicationTerminateReply::TerminateCancel,
        QuitState::Running => {
            let is_asked = QUESTIONS.with(|it| it.get().is_some_and(|it| it.send(()).is_ok()));
            if !is_asked {
                return NSApplicationTerminateReply::TerminateNow;
            }
            STATE.set(QuitState::Asking);
            NSApplicationTerminateReply::TerminateLater
        }
    }
}

/// `true` where AppKit was waiting and quits by itself.
pub(super) fn allow() -> bool {
    let was_asking = STATE.replace(QuitState::Quitting) == QuitState::Asking;
    if was_asking {
        reply(true);
    }
    was_asking
}

pub(super) fn refuse() {
    if STATE.get() == QuitState::Asking {
        STATE.set(QuitState::Running);
        reply(false);
    }
}

/// On a later turn, as quitting calls back into an app this turn still holds.
fn reply(quits: bool) {
    DispatchQueue::main().exec_async(move || {
        if let Some(app) = shared_application() {
            app.replyToApplicationShouldTerminate(quits);
        }
    });
}

#[cfg(test)]
mod tests {
    // Linked for the delegate class it registers as the program loads.
    use gpui_platform as _;
    use objc2::msg_send;
    use objc2::rc::Retained;

    use super::*;

    fn system_asks_to_quit(delegate: &AnyObject) -> NSApplicationTerminateReply {
        let sender = ptr::null_mut::<AnyObject>();
        // SAFETY: the method `take_system_quits` added, called by its own types.
        unsafe { msg_send![delegate, applicationShouldTerminate: sender] }
    }

    #[test]
    fn a_quit_from_the_system_waits_for_its_answer_and_one_allowed_is_not_asked_again() {
        let class = AnyClass::get(c"GPUIApplicationDelegate").unwrap();
        let mut questions = take_system_quits().unwrap();
        // SAFETY: a plain responder, whose other methods are never called.
        let delegate: Retained<AnyObject> = unsafe { msg_send![class, new] };

        let later = NSApplicationTerminateReply::TerminateLater;
        assert_eq!(system_asks_to_quit(&delegate), later);
        assert!(questions.try_recv().is_ok());
        let cancelled = NSApplicationTerminateReply::TerminateCancel;
        assert_eq!(system_asks_to_quit(&delegate), cancelled);
        assert!(questions.try_recv().is_err());

        refuse();
        assert_eq!(system_asks_to_quit(&delegate), later);
        assert!(allow());

        let now = NSApplicationTerminateReply::TerminateNow;
        assert_eq!(system_asks_to_quit(&delegate), now);
        assert!(!allow());
    }
}
