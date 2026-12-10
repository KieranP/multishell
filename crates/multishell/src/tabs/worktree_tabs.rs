//! A worktree's tabs in strip order and the one shown, with every rule for what
//! opening, closing, showing, moving and renaming a tab does to them.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

impl TabId {
    /// Unique among a worktree's tabs for as long as it runs, so a view can
    /// key an element by it.
    pub(super) fn number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tab {
    id: TabId,
    /// The user's name for the tab; `None` shows what the shell reports.
    custom_title: Option<String>,
}

impl Tab {
    pub(crate) fn id(&self) -> TabId {
        self.id
    }

    pub(crate) fn custom_title(&self) -> Option<&str> {
        self.custom_title.as_deref()
    }
}

/// Which side of another tab a moved one lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Next,
    Previous,
}

/// A tab picked by its place in the strip, as Cmd+1 to Cmd+9 pick one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPosition {
    /// Counted from one.
    Number(usize),
    Last,
}

/// The tabs either side of a dragged one as its drag began, nearest first. A
/// drag moves only the dragged tab, so the rest still say where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabHome {
    earlier: Vec<TabId>,
    later: Vec<TabId>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WorktreeTabs {
    tabs: Vec<Tab>,
    /// `None` only while there are no tabs.
    shown: Option<TabId>,
    next_id: u64,
}

impl WorktreeTabs {
    pub(crate) fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub(crate) fn shown(&self) -> Option<TabId> {
        self.shown
    }

    pub(crate) fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub(crate) fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// A new tab lands last in the strip and is shown.
    pub(crate) fn open_tab(&mut self) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            custom_title: None,
        });
        self.shown = Some(id);
        id
    }

    /// `false` where the tab has gone already. A shown tab's place goes to
    /// the tab that slid into it, the one to its right, else the new last.
    pub(crate) fn close_tab(&mut self, id: TabId) -> bool {
        let Some(slot) = self.index_of(id) else {
            return false;
        };
        self.tabs.remove(slot);
        if self.shown == Some(id) {
            self.shown = self
                .tabs
                .get(slot.min(self.tabs.len().saturating_sub(1)))
                .map(Tab::id);
        }
        true
    }

    pub(crate) fn show_tab(&mut self, id: TabId) -> bool {
        if self.tab(id).is_none() {
            return false;
        }
        self.shown = Some(id);
        true
    }

    /// A number past the last tab shows nothing, as a browser's does.
    pub(crate) fn show_tab_at(&mut self, position: TabPosition) -> bool {
        let tab = match position {
            TabPosition::Number(number) => number.checked_sub(1).and_then(|it| self.tabs.get(it)),
            TabPosition::Last => self.tabs.last(),
        };
        match tab.map(Tab::id) {
            Some(id) => self.show_tab(id),
            None => false,
        }
    }

    /// The tab one place along the strip from the shown one, wrapping at
    /// either end.
    pub(crate) fn show_neighbour(&mut self, direction: Direction) -> bool {
        let Some(current) = self.shown.and_then(|id| self.index_of(id)) else {
            return false;
        };
        let count = self.tabs.len();
        let next = match direction {
            Direction::Next => (current + 1) % count,
            Direction::Previous => (current + count - 1) % count,
        };
        self.show_tab(self.tabs[next].id)
    }

    /// Moves `moving` beside `anchor`; `true` where the order changed. A drag
    /// asks on every pointer move, mostly for the place the tab already holds.
    pub(crate) fn move_tab(&mut self, moving: TabId, placement: Placement, anchor: TabId) -> bool {
        match self.reordered(moving, placement, anchor) {
            Some(order) if order != self.tabs => {
                self.tabs = order;
                true
            }
            _ => false,
        }
    }

    fn reordered(&self, moving: TabId, placement: Placement, anchor: TabId) -> Option<Vec<Tab>> {
        if moving == anchor {
            return None;
        }
        let from = self.index_of(moving)?;
        let to = self.index_of(anchor)?;
        let mut order = self.tabs.clone();
        let tab = order.remove(from);
        // Taking the tab out shifts the anchor down by one where it sat after it.
        let slot = if to > from { to - 1 } else { to };
        let landing = match placement {
            Placement::Before => slot,
            Placement::After => slot + 1,
        };
        order.insert(landing, tab);
        Some(order)
    }

    /// Where `id` sits now, for `put_back` should its drag land nowhere.
    pub(crate) fn home_of(&self, id: TabId) -> Option<TabHome> {
        let index = self.index_of(id)?;
        Some(TabHome {
            earlier: self.tabs[..index].iter().rev().map(Tab::id).collect(),
            later: self.tabs[index + 1..].iter().map(Tab::id).collect(),
        })
    }

    /// Puts `id` back between the neighbours it had, skipping any that have
    /// closed since.
    pub(crate) fn put_back(&mut self, id: TabId, home: &TabHome) {
        let is_open = |other: &&TabId| self.tab(**other).is_some();
        if let Some(&next) = home.later.iter().find(is_open) {
            self.move_tab(id, Placement::Before, next);
        } else if let Some(&previous) = home.earlier.iter().find(is_open) {
            self.move_tab(id, Placement::After, previous);
        }
    }

    /// A name that is blank once trimmed clears the user's name, so the
    /// shell's title takes over again.
    pub(crate) fn set_custom_title(&mut self, id: TabId, title: &str) {
        let trimmed = title.trim();
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.custom_title = (!trimmed.is_empty()).then(|| trimmed.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_tabs(count: usize) -> (WorktreeTabs, Vec<TabId>) {
        let mut tabs = WorktreeTabs::default();
        let ids = (0..count).map(|_| tabs.open_tab()).collect();
        (tabs, ids)
    }

    fn order(tabs: &WorktreeTabs) -> Vec<TabId> {
        tabs.tabs().iter().map(Tab::id).collect()
    }

    #[test]
    fn a_new_tab_lands_last_and_is_shown() {
        let (mut tabs, ids) = with_tabs(2);
        tabs.show_tab(ids[0]);
        let new = tabs.open_tab();
        assert_eq!(order(&tabs), [ids[0], ids[1], new]);
        assert_eq!(tabs.shown(), Some(new));
    }

    #[test]
    fn every_new_tab_has_an_id_of_its_own_even_after_a_close() {
        let (mut tabs, ids) = with_tabs(2);
        tabs.close_tab(ids[1]);
        let new = tabs.open_tab();
        assert!(!ids.contains(&new));
    }

    #[test]
    fn closing_the_shown_tab_shows_the_one_that_slid_into_its_place() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.show_tab(ids[1]);
        assert!(tabs.close_tab(ids[1]));
        assert_eq!(tabs.shown(), Some(ids[2]));
    }

    #[test]
    fn closing_the_shown_last_tab_shows_the_new_last() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.close_tab(ids[2]);
        assert_eq!(tabs.shown(), Some(ids[1]));
    }

    #[test]
    fn closing_a_tab_behind_the_shown_one_keeps_it_shown() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.show_tab(ids[2]);
        tabs.close_tab(ids[0]);
        assert_eq!(tabs.shown(), Some(ids[2]));
        assert_eq!(order(&tabs), [ids[1], ids[2]]);
    }

    #[test]
    fn closing_the_only_tab_leaves_none_shown() {
        let (mut tabs, ids) = with_tabs(1);
        tabs.close_tab(ids[0]);
        assert!(tabs.tabs().is_empty());
        assert_eq!(tabs.shown(), None);
    }

    #[test]
    fn closing_a_tab_that_has_gone_changes_nothing() {
        let (mut tabs, ids) = with_tabs(2);
        tabs.close_tab(ids[0]);
        let before = tabs.clone();
        assert!(!tabs.close_tab(ids[0]));
        assert_eq!(tabs, before);
    }

    #[test]
    fn a_tab_number_shows_that_tab_and_one_past_the_end_shows_nothing() {
        let (mut tabs, ids) = with_tabs(3);
        assert!(tabs.show_tab_at(TabPosition::Number(1)));
        assert_eq!(tabs.shown(), Some(ids[0]));
        assert!(tabs.show_tab_at(TabPosition::Number(2)));
        assert_eq!(tabs.shown(), Some(ids[1]));
        assert!(!tabs.show_tab_at(TabPosition::Number(4)));
        assert!(!tabs.show_tab_at(TabPosition::Number(0)));
        assert_eq!(tabs.shown(), Some(ids[1]));
    }

    #[test]
    fn the_last_position_shows_the_last_tab_however_many_there_are() {
        let (mut tabs, ids) = with_tabs(11);
        tabs.show_tab(ids[0]);
        assert!(tabs.show_tab_at(TabPosition::Last));
        assert_eq!(tabs.shown(), Some(ids[10]));
        assert!(!WorktreeTabs::default().show_tab_at(TabPosition::Last));
    }

    #[test]
    fn next_and_previous_step_one_tab_and_wrap_at_either_end() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.show_neighbour(Direction::Next);
        assert_eq!(tabs.shown(), Some(ids[0]), "wrapped from the last");
        tabs.show_neighbour(Direction::Next);
        assert_eq!(tabs.shown(), Some(ids[1]));
        tabs.show_neighbour(Direction::Previous);
        tabs.show_neighbour(Direction::Previous);
        assert_eq!(tabs.shown(), Some(ids[2]), "wrapped from the first");
    }

    #[test]
    fn next_with_no_tabs_does_nothing() {
        let mut tabs = WorktreeTabs::default();
        assert!(!tabs.show_neighbour(Direction::Next));
        assert_eq!(tabs.shown(), None);
    }

    #[test]
    fn a_tab_moved_before_or_after_another_lands_on_that_side() {
        let (mut tabs, ids) = with_tabs(4);
        assert!(tabs.move_tab(ids[0], Placement::After, ids[2]));
        assert_eq!(order(&tabs), [ids[1], ids[2], ids[0], ids[3]]);
        assert!(tabs.move_tab(ids[3], Placement::Before, ids[1]));
        assert_eq!(order(&tabs), [ids[3], ids[1], ids[2], ids[0]]);
    }

    #[test]
    fn moving_a_tab_keeps_which_tab_is_shown() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.move_tab(ids[2], Placement::Before, ids[0]);
        assert_eq!(tabs.shown(), Some(ids[2]));
    }

    #[test]
    fn a_move_onto_itself_or_into_the_place_it_holds_reorders_nothing() {
        let (mut tabs, ids) = with_tabs(3);
        assert!(!tabs.move_tab(ids[1], Placement::Before, ids[1]));
        assert!(!tabs.move_tab(ids[1], Placement::After, ids[0]));
        assert!(!tabs.move_tab(ids[1], Placement::Before, ids[2]));
        assert_eq!(order(&tabs), ids);
        assert!(tabs.move_tab(ids[1], Placement::After, ids[2]));
    }

    #[test]
    fn a_move_naming_a_closed_tab_changes_nothing() {
        let (mut tabs, ids) = with_tabs(3);
        tabs.close_tab(ids[2]);
        assert!(!tabs.move_tab(ids[0], Placement::After, ids[2]));
        assert!(!tabs.move_tab(ids[2], Placement::Before, ids[0]));
        assert_eq!(order(&tabs), [ids[0], ids[1]]);
    }

    #[test]
    fn a_dragged_tab_put_back_returns_between_its_old_neighbours() {
        let (mut tabs, ids) = with_tabs(4);
        let home = tabs.home_of(ids[1]).unwrap();
        tabs.move_tab(ids[1], Placement::After, ids[3]);
        tabs.put_back(ids[1], &home);
        assert_eq!(order(&tabs), ids);
    }

    #[test]
    fn a_put_back_skips_a_neighbour_that_closed_during_the_drag() {
        let (mut tabs, ids) = with_tabs(4);
        let home = tabs.home_of(ids[1]).unwrap();
        tabs.move_tab(ids[1], Placement::After, ids[3]);
        tabs.close_tab(ids[2]);
        tabs.put_back(ids[1], &home);
        assert_eq!(order(&tabs), [ids[0], ids[1], ids[3]]);
    }

    #[test]
    fn a_last_tab_put_back_returns_after_its_earlier_neighbour() {
        let (mut tabs, ids) = with_tabs(3);
        let home = tabs.home_of(ids[2]).unwrap();
        tabs.move_tab(ids[2], Placement::Before, ids[0]);
        tabs.put_back(ids[2], &home);
        assert_eq!(order(&tabs), ids);
    }

    #[test]
    fn a_name_is_kept_trimmed_and_a_blank_one_clears_it() {
        let (mut tabs, ids) = with_tabs(1);
        tabs.set_custom_title(ids[0], "  build \n");
        assert_eq!(tabs.tab(ids[0]).unwrap().custom_title(), Some("build"));
        tabs.set_custom_title(ids[0], " \t\n ");
        assert_eq!(tabs.tab(ids[0]).unwrap().custom_title(), None);
    }
}
