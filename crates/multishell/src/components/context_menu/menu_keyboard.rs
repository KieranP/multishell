//! An open menu's keys: walking its items, finding one by typing, choosing and
//! closing; see Docs/design/smaller-decisions.md.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, BorrowAppContext, ClickEvent, Context, Global, Keystroke, ScrollHandle,
    SharedString, Subscription, WeakEntity, Window,
};

use super::MenuPlacement;

/// A pause this long, and the next letter begins a new search.
const FIND_PAUSE: Duration = Duration::from_secs(1);

pub(super) type Choose = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub(super) type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(super) struct MenuRow {
    pub(super) label: SharedString,
    pub(super) is_checked: bool,
    /// `None` for a separator, a heading and an item that is off.
    pub(super) choose: Option<Choose>,
}

enum KeyOutcome {
    Choose(Choose),
    Dismiss(Dismiss),
}

/// Takes the keys before whatever has the keyboard, which keeps it: a pane under
/// a menu reports no focus lost, and Copy still reaches the view it copies from.
pub(super) struct MenuKeyboard {
    placement: MenuPlacement,
    rows: Vec<MenuRow>,
    dismiss: Dismiss,
    highlighted: Option<usize>,
    typed: String,
    typed_at: Instant,
    scroll: ScrollHandle,
    _keys: Subscription,
}

impl MenuKeyboard {
    /// Empty until its first `redraw`.
    pub(super) fn new(window: &mut Window, cx: &mut Context<MenuKeyboard>) -> MenuKeyboard {
        let own_window = window.window_handle();
        let menu = cx.weak_entity();
        note_open(own_window, menu.clone(), cx);
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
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
        });
        MenuKeyboard {
            placement: MenuPlacement::InPlace,
            rows: Vec::new(),
            dismiss: Rc::new(|_, _| {}),
            highlighted: None,
            typed: String::new(),
            typed_at: cx.background_executor().now(),
            scroll: ScrollHandle::new(),
            _keys: keys,
        }
    }

    /// The menu as it draws now; another one drawn in its place begins afresh.
    pub(super) fn redraw(
        &mut self,
        placement: MenuPlacement,
        rows: Vec<MenuRow>,
        dismiss: Dismiss,
    ) {
        let is_another = placement != self.placement || rows.len() != self.rows.len();
        self.placement = placement;
        self.rows = rows;
        self.dismiss = dismiss;
        if is_another {
            self.begin();
        }
    }

    fn begin(&mut self) {
        self.typed.clear();
        self.highlighted = None;
        if self.placement == MenuPlacement::PopUp {
            let chosen = self.rows.iter().position(|row| row.is_checked);
            self.walk_to(chosen.filter(|index| self.can_choose(*index)));
        }
    }

    pub(super) fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    pub(super) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub(super) fn point_at(&mut self, row: Option<usize>, cx: &mut Context<MenuKeyboard>) {
        let row = row.filter(|index| self.can_choose(*index));
        if self.highlighted != row {
            self.highlighted = row;
            cx.notify();
        }
    }

    /// The rows move under a still pointer as the wheel turns.
    pub(super) fn point_at_row_under_pointer(
        &mut self,
        window: &Window,
        cx: &mut Context<MenuKeyboard>,
    ) {
        let pointer = window.mouse_position() - self.scroll.offset();
        let row = (0..self.rows.len()).find(|index| {
            self.scroll
                .bounds_for_item(*index)
                .is_some_and(|bounds| bounds.contains(&pointer))
        });
        self.point_at(row, cx);
    }

    fn can_choose(&self, index: usize) -> bool {
        self.rows.get(index).is_some_and(|row| row.choose.is_some())
    }

    fn walk_to(&mut self, row: Option<usize>) {
        if let Some(row) = row {
            self.highlighted = Some(row);
            self.scroll.scroll_to_item(row);
        }
    }

    fn take_key(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<MenuKeyboard>,
    ) -> Option<KeyOutcome> {
        let now = cx.background_executor().now();
        if now.duration_since(self.typed_at) > FIND_PAUSE {
            self.typed.clear();
        }
        cx.notify();
        match keystroke.key.as_str() {
            "escape" => return Some(KeyOutcome::Dismiss(self.dismiss.clone())),
            "enter" => return Some(self.choose_highlighted()),
            "space" if self.typed.is_empty() => return Some(self.choose_highlighted()),
            "down" => {
                let from = self.highlighted.map_or(0, |row| row + 1);
                let next = (from..self.rows.len()).find(|row| self.can_choose(*row));
                self.walk_to(next);
            }
            "up" => {
                let before = self.highlighted.unwrap_or(self.rows.len());
                let next = (0..before).rev().find(|row| self.can_choose(*row));
                self.walk_to(next);
            }
            _ => self.find(keystroke, now),
        }
        None
    }

    fn choose_highlighted(&self) -> KeyOutcome {
        let row = self.highlighted.and_then(|row| self.rows.get(row));
        match row.and_then(|row| row.choose.clone()) {
            Some(choose) => KeyOutcome::Choose(choose),
            None => KeyOutcome::Dismiss(self.dismiss.clone()),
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
        let found = self.rows.iter().position(|row| {
            row.choose.is_some() && row.label.to_lowercase().starts_with(&self.typed)
        });
        self.walk_to(found);
    }
}

#[derive(Default)]
struct OpenMenus(Vec<(AnyWindowHandle, WeakEntity<MenuKeyboard>)>);

impl Global for OpenMenus {}

fn note_open(window: AnyWindowHandle, menu: WeakEntity<MenuKeyboard>, cx: &mut App) {
    cx.update_default_global(|open: &mut OpenMenus, _| {
        open.0.retain(|(_, menu)| menu.upgrade().is_some());
        open.0.push((window, menu));
    });
}

/// Every interceptor of a key hears it, whichever stops it first, so one that
/// acts on keys asks here whether they are a menu's.
pub(crate) fn has_open_menu(window: &Window, cx: &App) -> bool {
    let own_window = window.window_handle();
    cx.try_global::<OpenMenus>().is_some_and(|open| {
        open.0
            .iter()
            .any(|(window, menu)| *window == own_window && menu.upgrade().is_some())
    })
}

#[cfg(test)]
pub(crate) fn open_menu_for_test(window: &mut Window, cx: &mut App) -> gpui::AnyEntity {
    use gpui::AppContext;
    cx.new(|cx| MenuKeyboard::new(window, cx)).into_any()
}
