//! Secure keyboard entry: while it is on, no other app can read what is typed.

/// The system's calls, so that a test turns nothing on. Each says whether the
/// system did as asked.
pub(super) trait KeyboardSwitch {
    fn turn_on(&self) -> bool;
    fn turn_off(&self) -> bool;
}

/// The system counts every time it is turned on, so this keeps to one, and
/// turns it off when dropped.
pub struct SecureKeyboard {
    /// `None` where the system has no such thing, as on Linux.
    switch: Option<Box<dyn KeyboardSwitch>>,
    is_on: bool,
}

impl SecureKeyboard {
    pub fn of_the_system() -> SecureKeyboard {
        Self::turned_by(system_switch())
    }

    fn turned_by(switch: Option<Box<dyn KeyboardSwitch>>) -> SecureKeyboard {
        SecureKeyboard {
            switch,
            is_on: false,
        }
    }

    /// One the system refuses is asked for again the next time.
    pub fn set_on(&mut self, is_wanted: bool) {
        if is_wanted == self.is_on {
            return;
        }
        let has_turned = self.switch.as_ref().is_some_and(|switch| match is_wanted {
            true => switch.turn_on(),
            false => switch.turn_off(),
        });
        if has_turned {
            self.is_on = is_wanted;
        }
    }

    #[cfg(feature = "test-support")]
    pub fn is_on(&self) -> bool {
        self.is_on
    }
}

impl Drop for SecureKeyboard {
    fn drop(&mut self) {
        self.set_on(false);
    }
}

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
fn system_switch() -> Option<Box<dyn KeyboardSwitch>> {
    let switch = super::secure_event_input::SecureEventInput::new()?;
    Some(Box::new(switch))
}

#[cfg(all(not(target_os = "macos"), not(feature = "test-support")))]
fn system_switch() -> Option<Box<dyn KeyboardSwitch>> {
    None
}

#[cfg(feature = "test-support")]
fn system_switch() -> Option<Box<dyn KeyboardSwitch>> {
    Some(Box::new(FakeSwitch))
}

/// Does as asked, and nothing to the system.
#[cfg(feature = "test-support")]
struct FakeSwitch;

#[cfg(feature = "test-support")]
impl KeyboardSwitch for FakeSwitch {
    fn turn_on(&self) -> bool {
        true
    }

    fn turn_off(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct CountedSwitch {
        turns: RefCell<Vec<&'static str>>,
        refuses: Cell<bool>,
    }

    impl KeyboardSwitch for Rc<CountedSwitch> {
        fn turn_on(&self) -> bool {
            self.turns.borrow_mut().push("on");
            !self.refuses.get()
        }

        fn turn_off(&self) -> bool {
            self.turns.borrow_mut().push("off");
            !self.refuses.get()
        }
    }

    fn counted() -> (Rc<CountedSwitch>, SecureKeyboard) {
        let switch = Rc::<CountedSwitch>::default();
        let keyboard = SecureKeyboard::turned_by(Some(Box::new(Rc::clone(&switch))));
        (switch, keyboard)
    }

    #[test]
    fn asking_twice_turns_it_once_each_way() {
        let (switch, mut keyboard) = counted();
        for is_wanted in [false, true, true, false, false] {
            keyboard.set_on(is_wanted);
        }
        assert_eq!(*switch.turns.borrow(), ["on", "off"]);
    }

    #[test]
    fn dropping_it_turns_off_only_what_it_turned_on() {
        let (switch, mut keyboard) = counted();
        keyboard.set_on(true);
        drop(keyboard);
        assert_eq!(*switch.turns.borrow(), ["on", "off"]);

        let (unused, keyboard) = counted();
        drop(keyboard);
        assert!(unused.turns.borrow().is_empty());
    }

    #[test]
    fn a_turn_the_system_refuses_is_tried_again_the_next_time() {
        let (switch, mut keyboard) = counted();
        switch.refuses.set(true);
        keyboard.set_on(true);
        assert!(!keyboard.is_on());
        switch.refuses.set(false);
        keyboard.set_on(true);
        assert!(keyboard.is_on());

        switch.refuses.set(true);
        keyboard.set_on(false);
        assert!(keyboard.is_on());
        switch.refuses.set(false);
        keyboard.set_on(false);

        assert!(!keyboard.is_on());
        assert_eq!(*switch.turns.borrow(), ["on", "on", "off", "off"]);
    }

    #[test]
    fn a_system_without_it_is_never_on() {
        let mut keyboard = SecureKeyboard::turned_by(None);
        keyboard.set_on(true);
        assert!(!keyboard.is_on());
    }
}
