//! A project icon's tint, as its own settings and its repository's file hold it: the number
//! of a slot in the theme's palette, or one that means no tint.

use serde::{Deserializer, Serialize};

use crate::shared::decoding::tolerant;

/// The numbered colours of a theme's palette, normal 0-7 then bright 8-15,
/// which a project's icon tint names one of.
pub const ANSI_SLOT_COUNT: usize = 16;

const SAVED_NO_TINT: i64 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(into = "i64")]
pub(super) enum IconTint {
    /// A project's own, saved to stand over its repository's tint, as nothing
    /// would let that show through. Drawn as none.
    NoTint,
    Slot(u8),
}

impl IconTint {
    /// `None` for a slot the palette lacks.
    pub(super) fn of_slot(slot: usize) -> Option<IconTint> {
        let slot = u8::try_from(slot).ok()?;
        (usize::from(slot) < ANSI_SLOT_COUNT).then_some(IconTint::Slot(slot))
    }

    /// The slot it is drawn in.
    pub(super) fn slot(self) -> Option<usize> {
        match self {
            IconTint::NoTint => None,
            IconTint::Slot(slot) => Some(usize::from(slot)),
        }
    }

    fn of_saved(number: i64) -> Option<IconTint> {
        match number {
            SAVED_NO_TINT => Some(IconTint::NoTint),
            _ => IconTint::of_slot(usize::try_from(number).ok()?),
        }
    }
}

impl From<IconTint> for i64 {
    fn from(tint: IconTint) -> i64 {
        match tint {
            IconTint::NoTint => SAVED_NO_TINT,
            IconTint::Slot(slot) => i64::from(slot),
        }
    }
}

/// Whatever the state file holds past the palette is no choice at all.
pub(super) fn own_tint<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<IconTint>, D::Error> {
    let number: Option<i64> = tolerant(deserializer)?;
    Ok(number.and_then(IconTint::of_saved))
}

/// A number past the palette is the file's "no tint", which an export leaves out; a value of
/// another type is absent, which an export puts back as a newer build's.
pub(super) fn repository_file_tint<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<IconTint>, D::Error> {
    let number: Option<i64> = tolerant(deserializer)?;
    Ok(number.map(|it| IconTint::of_saved(it).unwrap_or(IconTint::NoTint)))
}
