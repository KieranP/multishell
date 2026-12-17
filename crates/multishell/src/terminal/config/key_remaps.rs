use gpui::Modifiers;
use libghostty_vt::key::Key;

/// `key-remap`: modifiers a pane takes for others, in its keybinds and in what it
/// tells programs. The app's own menus keep theirs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyRemaps(Vec<KeyRemap>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyRemap {
    from: Modifier,
    /// Either where none is named.
    from_side: Option<Side>,
    to: Modifier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modifier {
    Shift,
    Control,
    Alt,
    Platform,
}

const MODIFIERS: [Modifier; 4] = [
    Modifier::Shift,
    Modifier::Control,
    Modifier::Alt,
    Modifier::Platform,
];

impl Modifier {
    fn named(name: &str) -> Option<(Modifier, Option<Side>)> {
        let (side, name) = if let Some(name) = name.strip_prefix("left_") {
            (Some(Side::Left), name)
        } else if let Some(name) = name.strip_prefix("right_") {
            (Some(Side::Right), name)
        } else {
            (None, name)
        };
        let modifier = match name {
            "shift" => Modifier::Shift,
            "ctrl" | "control" => Modifier::Control,
            "alt" | "opt" | "option" => Modifier::Alt,
            "super" | "cmd" | "command" => Modifier::Platform,
            _ => return None,
        };
        Some((modifier, side))
    }

    fn flag(self, modifiers: &mut Modifiers) -> &mut bool {
        match self {
            Modifier::Shift => &mut modifiers.shift,
            Modifier::Control => &mut modifiers.control,
            Modifier::Alt => &mut modifiers.alt,
            Modifier::Platform => &mut modifiers.platform,
        }
    }

    fn right_key(self) -> Key {
        match self {
            Modifier::Shift => Key::ShiftRight,
            Modifier::Control => Key::ControlRight,
            Modifier::Alt => Key::AltRight,
            Modifier::Platform => Key::MetaRight,
        }
    }
}

impl KeyRemaps {
    pub(crate) fn apply(&mut self, value: &str) -> Option<()> {
        let (from, to) = value.split_once('=')?;
        let (from, from_side) = Modifier::named(from.trim())?;
        let (to, _) = Modifier::named(to.trim())?;
        self.0.push(KeyRemap {
            from,
            from_side,
            to,
        });
        Some(())
    }

    /// The last line about a modifier decides, and what it gives is not remapped again.
    pub(crate) fn remapped(&self, mut held: Modifiers, is_held: impl Fn(Key) -> bool) -> Modifiers {
        let mut remapped = Modifiers {
            function: held.function,
            ..Modifiers::default()
        };
        for modifier in MODIFIERS {
            if !*modifier.flag(&mut held) {
                continue;
            }
            let side = match is_held(modifier.right_key()) {
                true => Side::Right,
                false => Side::Left,
            };
            let takes = |remap: &&KeyRemap| {
                remap.from == modifier && remap.from_side.is_none_or(|named| named == side)
            };
            let drawn_as = self.0.iter().rev().find(takes).map_or(modifier, |it| it.to);
            *drawn_as.flag(&mut remapped) = true;
        }
        remapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remaps(lines: &[&str]) -> KeyRemaps {
        let mut remaps = KeyRemaps::default();
        for line in lines {
            remaps.apply(line).unwrap();
        }
        remaps
    }

    #[test]
    fn two_modifiers_change_places_rather_than_both_becoming_one() {
        let swapped = remaps(&["ctrl=super", "super=ctrl"]);
        let remapped = |held| swapped.remapped(held, |_| false);
        assert_eq!(remapped(Modifiers::control()), Modifiers::command());
        assert_eq!(remapped(Modifiers::command()), Modifiers::control());
        assert_eq!(remapped(Modifiers::shift()), Modifiers::shift());
    }

    #[test]
    fn a_side_named_leaves_the_other_key_alone() {
        let right = remaps(&["right_alt=ctrl"]);
        let is_right = |key| key == Key::AltRight;
        assert_eq!(
            right.remapped(Modifiers::alt(), is_right),
            Modifiers::control()
        );
        assert_eq!(
            right.remapped(Modifiers::alt(), |_| false),
            Modifiers::alt()
        );
    }

    #[test]
    fn the_last_line_about_a_modifier_decides_and_a_key_that_is_none_is_refused() {
        let twice = remaps(&["ctrl=super", "ctrl=alt"]);
        assert_eq!(
            twice.remapped(Modifiers::control(), |_| false),
            Modifiers::alt()
        );
        assert_eq!(KeyRemaps::default().apply("a=ctrl"), None);
    }
}
