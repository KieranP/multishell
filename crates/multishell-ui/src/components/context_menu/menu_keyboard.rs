//! An open menu's keys: walking its items, finding one by typing, choosing and
//! closing; see docs/design/smaller-decisions.md.

use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, BorrowAppContext, ClickEvent, Context, Global, Keystroke, Subscription,
    WeakEntity, Window,
};

use super::menu_state::{Choose, Dismiss, MenuRow, MenuState, RowAct, can_be_lit};

/// A pause this long, and the next letter begins a new search.
const FIND_PAUSE: Duration = Duration::from_secs(1);

enum KeyOutcome {
    Choose(Choose),
    Dismiss(Dismiss),
}

impl MenuState {
    /// Takes the keys before whatever has the keyboard, which keeps it: a pane
    /// under a menu reports no focus lost, and Copy still reaches its view.
    pub(super) fn take_keys(window: &Window, cx: &mut Context<MenuState>) -> Subscription {
        let own_window = window.window_handle();
        let menu = cx.weak_entity();
        note_open(own_window, menu.clone(), cx);
        cx.intercept_keystrokes(move |event, window, cx| {
            // A pane with the keyboard has yet to see a modifier let go.
            let is_for_menu = window.window_handle() == own_window
                && !window.has_active_prompt()
                && !event.keystroke.is_modifier_key();
            if !is_for_menu {
                return;
            }
            let Ok(outcome) = menu.update(cx, |menu, cx| menu.take_key(&event.keystroke, cx))
            else {
                return;
            };
            cx.stop_propagation();
            match outcome {
                Some(KeyOutcome::Choose(choose)) => choose(&ClickEvent::default(), window, cx),
                Some(KeyOutcome::Dismiss(dismiss)) => dismiss(window, cx),
                None => {}
            }
        })
    }

    fn take_key(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<MenuState>,
    ) -> Option<KeyOutcome> {
        let now = cx.background_executor().now();
        if now.duration_since(self.typed_at) > FIND_PAUSE {
            self.typed.clear();
        }
        cx.notify();
        match keystroke.key.as_str() {
            "escape" | "left" if self.submenu.is_some() => {
                self.submenu = None;
                self.typed.clear();
                self.say_highlighted();
            }
            "escape" => return Some(KeyOutcome::Dismiss(self.dismiss.clone())),
            "enter" => return self.act_on_highlighted(cx),
            "space" if self.typed.is_empty() => return self.act_on_highlighted(cx),
            "right" => {
                let (rows, highlighted) = self.rows_with_keys();
                let row = highlighted.and_then(|row| rows.get(row));
                if row.is_some_and(|row| matches!(row.act, RowAct::OpenSubmenu(_))) {
                    self.enter_submenu(cx);
                }
            }
            "down" => {
                let (rows, highlighted) = self.rows_with_keys();
                let from = highlighted.map_or(0, |row| row + 1);
                let next = (from..rows.len()).find(|row| can_be_lit(rows, *row));
                next.into_iter().for_each(|row| self.walk_to(row));
            }
            "up" => {
                let (rows, highlighted) = self.rows_with_keys();
                let before = highlighted.unwrap_or(rows.len());
                let next = (0..before).rev().find(|row| can_be_lit(rows, *row));
                next.into_iter().for_each(|row| self.walk_to(row));
            }
            _ => self.find(keystroke, now),
        }
        None
    }

    fn act_on_highlighted(&mut self, cx: &mut Context<MenuState>) -> Option<KeyOutcome> {
        let (rows, highlighted) = self.rows_with_keys();
        match highlighted.and_then(|row| rows.get(row)).map(|it| &it.act) {
            Some(RowAct::Choose(choose)) => Some(KeyOutcome::Choose(choose.clone())),
            Some(RowAct::OpenSubmenu(_)) => {
                self.enter_submenu(cx);
                None
            }
            Some(RowAct::Inert) | None => Some(KeyOutcome::Dismiss(self.dismiss.clone())),
        }
    }

    /// Opens the lit row's, or takes the keys into the one the pointer opened.
    fn enter_submenu(&mut self, cx: &mut Context<MenuState>) {
        let Some(row) = self.highlighted else {
            return;
        };
        self.open_submenu(row, cx);
        self.typed.clear();
        if let Some(open) = &mut self.submenu {
            open.has_keys = true;
        }
        let rows = self.rows_with_keys().0;
        if let Some(first) = rows.iter().position(MenuRow::can_be_lit) {
            self.walk_to(first);
        }
    }

    fn find(&mut self, keystroke: &Keystroke, now: Instant) {
        let held = keystroke.modifiers;
        let Some(text) = keystroke
            .key_char
            .as_ref()
            .filter(|_| !held.platform && !held.control)
        else {
            return;
        };
        self.typed.push_str(&text.to_lowercase());
        self.typed_at = now;
        let begins_with_typed =
            |row: &MenuRow| row.can_be_lit() && row.label.to_lowercase().starts_with(&self.typed);
        if let Some(row) = self.rows_with_keys().0.iter().position(begins_with_typed) {
            self.walk_to(row);
        }
    }
}

#[derive(Default)]
struct OpenMenus(Vec<(AnyWindowHandle, WeakEntity<MenuState>)>);

impl Global for OpenMenus {}

fn note_open(window: AnyWindowHandle, menu: WeakEntity<MenuState>, cx: &mut App) {
    cx.update_default_global(|open: &mut OpenMenus, _| {
        open.0.retain(|(_, menu)| menu.upgrade().is_some());
        open.0.push((window, menu));
    });
}

/// Every interceptor of a key hears it, whichever stops it first, so one that
/// acts on keys asks here whether they are a menu's.
pub fn has_open_menu(window: &Window, cx: &App) -> bool {
    let own_window = window.window_handle();
    cx.try_global::<OpenMenus>().is_some_and(|open| {
        open.0
            .iter()
            .any(|(window, menu)| *window == own_window && menu.upgrade().is_some())
    })
}

#[cfg(any(test, feature = "test-support"))]
pub fn open_menu_for_test(window: &mut Window, cx: &mut App) -> gpui::AnyEntity {
    use gpui::AppContext;
    cx.new(|cx| MenuState::new(window, cx)).into_any()
}
