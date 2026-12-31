use gpui::Modifiers;
use libghostty_vt::key::Key;

/// One of the four modifiers, each with a key on either side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modifier {
    Shift,
    Control,
    Alt,
    Platform,
}

pub(crate) const MODIFIERS: [Modifier; 4] = [
    Modifier::Shift,
    Modifier::Control,
    Modifier::Alt,
    Modifier::Platform,
];

impl Modifier {
    /// As `keybind` and `key-remap` name it.
    pub(crate) fn named(name: &str) -> Option<Self> {
        match name {
            "shift" => Some(Self::Shift),
            "ctrl" | "control" => Some(Self::Control),
            "alt" | "opt" | "option" => Some(Self::Alt),
            "super" | "cmd" | "command" => Some(Self::Platform),
            _ => None,
        }
    }

    pub(crate) fn flag(self, modifiers: &mut Modifiers) -> &mut bool {
        match self {
            Self::Shift => &mut modifiers.shift,
            Self::Control => &mut modifiers.control,
            Self::Alt => &mut modifiers.alt,
            Self::Platform => &mut modifiers.platform,
        }
    }

    pub(crate) fn is_held(self, mut modifiers: Modifiers) -> bool {
        *self.flag(&mut modifiers)
    }

    pub(super) fn of_key(key: Key) -> Option<Self> {
        MODIFIERS
            .into_iter()
            .find(|it| key == it.left_key() || key == it.right_key())
    }

    pub(super) fn left_key(self) -> Key {
        match self {
            Self::Shift => Key::ShiftLeft,
            Self::Control => Key::ControlLeft,
            Self::Alt => Key::AltLeft,
            Self::Platform => Key::MetaLeft,
        }
    }

    pub(crate) fn right_key(self) -> Key {
        match self {
            Self::Shift => Key::ShiftRight,
            Self::Control => Key::ControlRight,
            Self::Alt => Key::AltRight,
            Self::Platform => Key::MetaRight,
        }
    }
}
