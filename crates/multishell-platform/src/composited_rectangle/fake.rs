use std::cell::Cell;
use std::rc::{Rc, Weak};

use gpui::{App, Global, Window};

use super::PlacedRectangle;

struct FakeRectangle {
    place: PlacedRectangle,
    is_shown: Cell<bool>,
}

#[derive(Default)]
struct Rectangles(Vec<Weak<FakeRectangle>>);

impl Global for Rectangles {}

pub struct CompositedRectangle(Rc<FakeRectangle>);

impl CompositedRectangle {
    pub fn hidden(place: PlacedRectangle, _: &Window, cx: &mut App) -> Option<Self> {
        let fake = Rc::new(FakeRectangle {
            place,
            is_shown: Cell::new(false),
        });
        let rectangles = &mut cx.default_global::<Rectangles>().0;
        rectangles.push(Rc::downgrade(&fake));
        Some(Self(fake))
    }

    pub fn place(&self) -> PlacedRectangle {
        self.0.place
    }

    pub fn set_shown(&self, is_shown: bool) {
        self.0.is_shown.set(is_shown);
    }
}

/// Each the compositor has now, and whether it shows.
pub fn composited_rectangles_for_test(cx: &App) -> Vec<(PlacedRectangle, bool)> {
    cx.try_global::<Rectangles>()
        .map_or_else(Vec::new, |rectangles| {
            let held = rectangles.0.iter().filter_map(Weak::upgrade);
            held.map(|it| (it.place, it.is_shown.get())).collect()
        })
}
