//! The font families installed, kept so that a new pane does not wait for a list of them.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Global};

/// Those observing it hear when a family has come or gone.
pub struct InstalledFamilies {
    names: Rc<[String]>,
    is_being_read: Rc<Cell<bool>>,
}

impl Global for InstalledFamilies {}

/// Core Text takes 40 ms to list a few thousand fonts, so they are listed once, and again off the
/// main thread only where one of `wanted` is missing, as it may have been installed since.
pub fn installed_families(wanted: &[&String], cx: &mut App) -> Rc<[String]> {
    if wanted.is_empty() {
        return Rc::default();
    }
    let Some(known) = cx.try_global::<InstalledFamilies>() else {
        let names: Rc<[String]> = cx.text_system().all_font_names().into();
        cx.set_global(InstalledFamilies {
            names: names.clone(),
            is_being_read: Rc::default(),
        });
        return names;
    };
    let names = known.names.clone();
    let is_missing_one = wanted.iter().any(|family| !names.contains(family));
    if is_missing_one && !known.is_being_read.replace(true) {
        read_again(names.clone(), known.is_being_read.clone(), cx);
    }
    names
}

fn read_again(before: Rc<[String]>, is_being_read: Rc<Cell<bool>>, cx: &App) {
    let text_system = cx.text_system().clone();
    let reading = cx
        .background_executor()
        .spawn(async move { text_system.all_font_names() });
    cx.spawn(async move |cx| {
        let names = reading.await;
        is_being_read.set(false);
        if names[..] != before[..] {
            cx.update(|cx| {
                cx.set_global(InstalledFamilies {
                    names: names.into(),
                    is_being_read,
                });
            });
        }
    })
    .detach();
}
