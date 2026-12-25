//! What an open menu has lit and which submenu is out, for its keys and for the
//! pointer. Read from where things were drawn, as GPUI's hover ends at a key.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, Context, Pixels, Point, ScrollHandle, SharedString, Subscription,
    Task, Window,
};

use super::MenuPlacement;

/// For the pointer to cross to the panel by way of another row.
const SUBMENU_CLOSES_AFTER: Duration = Duration::from_millis(250);

/// A click shakes by this much; a menu opened over the pointer would otherwise
/// take the item there as the click that opened it ends.
const CLICK_SHAKE: f64 = 4.0;

pub(super) type Choose = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub(super) type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(super) struct MenuRow {
    pub(super) label: SharedString,
    /// Its label and all else its row shows.
    pub(super) spoken: SharedString,
    pub(super) is_checked: bool,
    pub(super) act: RowAct,
}

#[derive(Default)]
pub(super) enum RowAct {
    /// A separator, a heading and an item that is off.
    #[default]
    Inert,
    Choose(Choose),
    OpenSubmenu(Vec<MenuRow>),
}

impl MenuRow {
    pub(super) fn can_be_lit(&self) -> bool {
        !matches!(self.act, RowAct::Inert)
    }

    fn submenu(&self) -> Option<&[MenuRow]> {
        match &self.act {
            RowAct::OpenSubmenu(rows) => Some(rows),
            RowAct::Inert | RowAct::Choose(_) => None,
        }
    }
}

/// The panel beside the row it opened from.
pub(super) struct OpenSubmenu {
    pub(super) row: usize,
    pub(super) highlighted: Option<usize>,
    /// Else the menu around it still has them, as when the pointer only passes.
    pub(super) has_keys: bool,
    pub(super) drawn: ScrollHandle,
    closing: Option<Task<()>>,
}

#[derive(Clone, Copy, PartialEq)]
struct RowPlace {
    is_in_submenu: bool,
    row: usize,
}

/// Where the mouse button now held went down.
enum Press {
    /// It may have opened the menu.
    Outside(Point<Pixels>),
    OnMenu(Option<RowPlace>),
}

pub(super) struct MenuState {
    placement: MenuPlacement,
    pub(super) rows: Vec<MenuRow>,
    pub(super) dismiss: Dismiss,
    pub(super) highlighted: Option<usize>,
    /// Where the pointer was last, so that one at rest reopens no submenu a key
    /// has closed.
    pointed_at: Option<usize>,
    pub(super) submenu: Option<OpenSubmenu>,
    /// The item the last key lit, counted so that one lit twice is said twice.
    pub(super) said: Option<(usize, SharedString)>,
    said_count: usize,
    pub(super) typed: String,
    pub(super) typed_at: Instant,
    pub(super) drawn: ScrollHandle,
    press: Option<Press>,
    _keys: Subscription,
    _activation: Subscription,
}

impl MenuState {
    /// Empty until its first `redraw`.
    pub(super) fn new(window: &mut Window, cx: &mut Context<MenuState>) -> MenuState {
        let activation = cx.observe_window_activation(window, |menu, window, cx| {
            if !window.is_window_active() {
                let dismiss = menu.dismiss.clone();
                window.defer(cx, move |window, cx| dismiss(window, cx));
            }
        });
        MenuState {
            placement: MenuPlacement::InPlace,
            rows: Vec::new(),
            dismiss: Rc::new(|_, _| {}),
            highlighted: None,
            pointed_at: None,
            submenu: None,
            said: None,
            said_count: 0,
            typed: String::new(),
            typed_at: cx.background_executor().now(),
            drawn: ScrollHandle::new(),
            press: Some(Press::Outside(window.mouse_position())),
            _keys: MenuState::take_keys(window, cx),
            _activation: activation,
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
        if let Some(open) = &self.submenu
            && self.submenu_of(open.row).is_none()
        {
            self.submenu = None;
        }
    }

    fn begin(&mut self) {
        self.typed.clear();
        self.highlighted = None;
        self.pointed_at = None;
        self.submenu = None;
        self.said = None;
        if self.placement == MenuPlacement::PopUp {
            let chosen = self.rows.iter().position(|row| row.is_checked);
            if let Some(row) = chosen.filter(|row| can_be_lit(&self.rows, *row)) {
                self.walk_to(row);
            }
        }
    }

    fn submenu_of(&self, row: usize) -> Option<&[MenuRow]> {
        self.rows.get(row)?.submenu()
    }

    pub(super) fn open_submenu(&mut self, row: usize, cx: &mut Context<MenuState>) {
        if self.submenu_of(row).is_none() {
            return;
        }
        self.highlighted = Some(row);
        match &mut self.submenu {
            Some(open) if open.row == row => open.closing = None,
            _ => {
                self.submenu = Some(OpenSubmenu {
                    row,
                    highlighted: None,
                    has_keys: false,
                    drawn: ScrollHandle::new(),
                    closing: None,
                });
            }
        }
        cx.notify();
    }

    /// The rows the keys are on, and the one lit there.
    pub(super) fn rows_with_keys(&self) -> (&[MenuRow], Option<usize>) {
        if let Some(open) = self.submenu.as_ref().filter(|open| open.has_keys)
            && let Some(rows) = self.submenu_of(open.row)
        {
            return (rows, open.highlighted);
        }
        (&self.rows, self.highlighted)
    }

    pub(super) fn walk_to(&mut self, row: usize) {
        if let Some(open) = self.submenu.as_mut().filter(|open| open.has_keys) {
            open.highlighted = Some(row);
        } else {
            self.highlighted = Some(row);
            self.drawn.scroll_to_item(row);
            if self.submenu.as_ref().is_some_and(|open| open.row != row) {
                self.submenu = None;
            }
        }
        self.say_highlighted();
    }

    pub(super) fn say_highlighted(&mut self) {
        let (rows, highlighted) = self.rows_with_keys();
        let spoken = highlighted
            .and_then(|row| rows.get(row))
            .map(|row| row.spoken.clone());
        self.said_count += 1;
        self.said = spoken.map(|spoken| (self.said_count, spoken));
    }

    /// Where the open submenu's row and panel were last drawn.
    pub(super) fn submenu_row_bounds(&self) -> Option<Bounds<Pixels>> {
        let mut bounds = self.drawn.bounds_for_item(self.submenu.as_ref()?.row)?;
        bounds.origin += self.drawn.offset();
        Some(bounds)
    }

    pub(super) fn is_over_submenu(&self, position: Point<Pixels>) -> bool {
        self.submenu
            .as_ref()
            .is_some_and(|open| open.drawn.bounds().contains(&position))
    }

    pub(super) fn note_press(&mut self, position: Point<Pixels>) {
        let is_on_menu = self.drawn.bounds().contains(&position) || self.is_over_submenu(position);
        self.press = Some(match is_on_menu {
            true => Press::OnMenu(self.row_under(position)),
            false => Press::Outside(position),
        });
    }

    /// The item the button is let go over, unless its own click takes it.
    pub(super) fn let_go(&mut self, position: Point<Pixels>) -> Option<Choose> {
        let press = self.press.take()?;
        let under = self.row_under(position)?;
        let is_dragged_there = match press {
            Press::Outside(pressed_at) => (position - pressed_at).magnitude() > CLICK_SHAKE,
            Press::OnMenu(pressed) => pressed != Some(under),
        };
        let rows = match under.is_in_submenu {
            true => self.submenu_of(self.submenu.as_ref()?.row)?,
            false => &self.rows,
        };
        match &rows.get(under.row)?.act {
            RowAct::Choose(choose) if is_dragged_there => Some(choose.clone()),
            _ => None,
        }
    }

    fn row_under(&self, position: Point<Pixels>) -> Option<RowPlace> {
        let over = self.submenu.as_ref();
        let over = over.filter(|open| open.drawn.bounds().contains(&position));
        let row = match over {
            Some(open) => row_at(position, self.submenu_of(open.row)?, &open.drawn),
            None => row_at(position, &self.rows, &self.drawn),
        }?;
        Some(RowPlace {
            is_in_submenu: over.is_some(),
            row,
        })
    }

    /// Safe to call twice for one move, in either order, as the menu and its
    /// submenu's panel each do when the pointer goes between them.
    pub(super) fn follow_pointer(&mut self, position: Point<Pixels>, cx: &mut Context<MenuState>) {
        let before = self.lit();
        if self.is_over_submenu(position) {
            self.point_in_submenu(position);
        } else {
            self.point_in_menu(position, cx);
        }
        if self.lit() != before {
            self.said = None;
            cx.notify();
        }
    }

    fn lit(&self) -> (Option<usize>, Option<(usize, Option<usize>)>) {
        let submenu = self.submenu.as_ref();
        (
            self.highlighted,
            submenu.map(|open| (open.row, open.highlighted)),
        )
    }

    fn point_in_submenu(&mut self, position: Point<Pixels>) {
        let Some(open) = &self.submenu else {
            return;
        };
        let rows = self.submenu_of(open.row).unwrap_or_default();
        let row = row_at(position, rows, &open.drawn);
        self.pointed_at = None;
        self.highlighted = Some(open.row);
        if let Some(open) = &mut self.submenu {
            open.highlighted = row;
            open.has_keys = true;
            open.closing = None;
        }
    }

    fn point_in_menu(&mut self, position: Point<Pixels>, cx: &mut Context<MenuState>) {
        let row = row_at(position, &self.rows, &self.drawn);
        let has_moved_row = row != self.pointed_at;
        self.pointed_at = row;
        self.highlighted = row;
        if let Some(row) = row
            && has_moved_row
        {
            self.open_submenu(row, cx);
        }
        if let Some(open) = &mut self.submenu {
            open.highlighted = None;
            open.has_keys = false;
            if row == Some(open.row) {
                open.closing = None;
            } else if open.closing.is_none() {
                open.closing = Some(closing_submenu(cx));
            }
        }
    }
}

fn closing_submenu(cx: &mut Context<MenuState>) -> Task<()> {
    cx.spawn(async move |menu, cx| {
        cx.background_executor().timer(SUBMENU_CLOSES_AFTER).await;
        let _menu_gone = menu.update(cx, |menu, cx| {
            menu.submenu = None;
            cx.notify();
        });
    })
}

pub(super) fn can_be_lit(rows: &[MenuRow], row: usize) -> bool {
    rows.get(row).is_some_and(MenuRow::can_be_lit)
}

/// `None` too over a row that cannot be lit, or one scrolled out of the panel.
fn row_at(position: Point<Pixels>, rows: &[MenuRow], drawn: &ScrollHandle) -> Option<usize> {
    if !drawn.bounds().contains(&position) {
        return None;
    }
    let unscrolled = position - drawn.offset();
    (0..rows.len())
        .find(|row| {
            drawn
                .bounds_for_item(*row)
                .is_some_and(|bounds| bounds.contains(&unscrolled))
        })
        .filter(|row| can_be_lit(rows, *row))
}
