use gpui::Modifiers;
use libghostty_vt::key::Key;

/// A modifier key as `keybind` and `key-remap` name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Modifier {
    Shift,
    Control,
    Alt,
    Platform,
}

pub(super) const MODIFIERS: [Modifier; 4] = [
    Modifier::Shift,
    Modifier::Control,
    Modifier::Alt,
    Modifier::Platform,
];

impl Modifier {
    pub(super) fn named(name: &str) -> Option<Self> {
        match name {
            "shift" => Some(Self::Shift),
            "ctrl" | "control" => Some(Self::Control),
            "alt" | "opt" | "option" => Some(Self::Alt),
            "super" | "cmd" | "command" => Some(Self::Platform),
            _ => None,
        }
    }

    pub(super) fn flag(self, modifiers: &mut Modifiers) -> &mut bool {
        match self {
            Self::Shift => &mut modifiers.shift,
            Self::Control => &mut modifiers.control,
            Self::Alt => &mut modifiers.alt,
            Self::Platform => &mut modifiers.platform,
        }
    }

    pub(super) fn right_key(self) -> Key {
        match self {
            Self::Shift => Key::ShiftRight,
            Self::Control => Key::ControlRight,
            Self::Alt => Key::AltRight,
            Self::Platform => Key::MetaRight,
        }
    }
}
