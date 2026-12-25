use gpui::{Bounds, Hsla, Pixels, Point, point};

use super::window_keybinds::Keyed;
use super::*;
use crate::worktrees::{Stage, begin_stage_for_test};

const MID_SHUFFLE_OPACITY: f32 = 0.55;

impl Keyed {
    pub(super) fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        let bounds = self.cx.debug_bounds(selector.to_owned().leak());
        bounds.unwrap_or_else(|| panic!("{selector}"))
    }

    pub(super) fn color(&self, key: InterfaceColorKey, section: InterfaceSection) -> Hsla {
        self.cx.read(|cx| {
            cx.global::<Appearance>()
                .theme
                .interface_color(key, section)
        })
    }

    pub(super) fn is_filled(&mut self, bounds: Bounds<Pixels>, color: Hsla) -> bool {
        self.cx.update(|window, _| {
            let scale = window.scale_factor();
            let wanted = bounds.scale(scale);
            let point = px(1.0).scale(scale);
            let near =
                |a: gpui::ScaledPixels, b: gpui::ScaledPixels| a - b <= point && b - a <= point;
            window.painted_quads().iter().any(|quad| {
                quad.background == color.into()
                    && near(quad.bounds.left(), wanted.left())
                    && near(quad.bounds.right(), wanted.right())
                    && near(quad.bounds.top(), wanted.top())
                    && near(quad.bounds.bottom(), wanted.bottom())
            })
        })
    }

    pub(super) fn let_motion_end(&mut self) {
        self.cx
            .executor()
            .advance_clock(std::time::Duration::from_secs(1));
        self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
    }

    fn over_two_wide_groups() -> Keyed {
        let keyed = Keyed::over_two_groups();
        keyed.cx.simulate_resize(gpui::size(px(1600.0), px(800.0)));
        keyed.cx.run_until_parked();
        keyed
    }

    fn strips(&mut self) -> Vec<Vec<String>> {
        self.strips_of(REPOSITORY)
    }

    fn strips_of(&mut self, worktree: &str) -> Vec<Vec<String>> {
        self.saved(|workspace| {
            let id = WorktreeId::new(worktree);
            let groups = workspace.groups_in(&id);
            let names = groups.map(|group| {
                let tabs = workspace.tabs_in_group(group.id);
                tabs.iter()
                    .map(|tab| match tab {
                        TabRef::Terminal(tab) => tab.custom_title.clone().unwrap(),
                        TabRef::File(tab) => tab.path.clone(),
                        TabRef::AllChanges(_) => "All changes".to_owned(),
                    })
                    .collect()
            });
            names.collect()
        })
    }

    fn drag_to(&mut self, tab: &str, to: Point<Pixels>) {
        self.pick_up(tab);
        self.move_holding(to);
    }

    fn drop_at(&mut self, tab: &str, to: Point<Pixels>) {
        self.drag_to(tab, to);
        self.release(to);
    }

    fn close(&mut self, tab: &str) {
        self.cx.update(|_, cx| {
            change(cx, |store| {
                let tabs = store.workspace().tabs.iter();
                let named = tabs.filter(|it| it.custom_title.as_deref() == Some(tab));
                let ids: Vec<TabId> = named.map(|it| it.id).collect();
                ids.into_iter().for_each(|id| store.close_tab(id));
            });
        });
        self.cx.run_until_parked();
    }
}

fn outside() -> Point<Pixels> {
    point(px(-40.0), px(300.0))
}

#[test]
fn a_tab_dragged_along_its_own_strip_fades_until_it_is_let_go() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let fill = keyed.color(InterfaceColorKey::Background, InterfaceSection::TerminalTab);
    let over_one = keyed.center("tab One") - point(px(20.0), px(0.0));

    keyed.drag_to("tab Three", over_one);
    keyed.let_motion_end();
    assert_eq!(keyed.strips(), [["Three", "One", "Two"]]);
    let held = keyed.bounds("tab Three");
    assert!(keyed.is_filled(held, fill.opacity(MID_SHUFFLE_OPACITY)));

    keyed.release(over_one);
    let dropped = keyed.bounds("tab Three");
    assert!(keyed.is_filled(dropped, fill));
}

#[test]
fn a_dragged_tab_behind_the_shown_one_stays_lit_and_no_tab_it_passes_lights() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let wash = keyed.color(InterfaceColorKey::Fill, InterfaceSection::TabBar);
    let over_one = keyed.center("tab One") - point(px(20.0), px(0.0));

    keyed.drag_to("tab Two", over_one);
    keyed.let_motion_end();

    assert_eq!(keyed.strips(), [["Two", "One", "Three"]]);
    let (held, passed) = (keyed.bounds("tab Two"), keyed.bounds("tab One"));
    assert!(keyed.is_filled(held, wash.opacity(MID_SHUFFLE_OPACITY)));
    assert!(!keyed.is_filled(passed, wash));
}

#[test]
fn a_tab_dragged_along_its_strip_moves_to_either_end_and_the_shown_tab_stays_shown() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let last = keyed.center("tab Three") + point(px(20.0), px(0.0));
    keyed.drop_at("tab One", last);
    assert_eq!(keyed.strips(), [["Two", "Three", "One"]]);

    keyed.let_motion_end();
    let first = keyed.center("tab Two") - point(px(20.0), px(0.0));
    keyed.drop_at("tab One", first);

    assert_eq!(keyed.strips(), [["One", "Two", "Three"]]);
    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("Three"));
}

#[test]
fn a_release_on_a_move_the_drag_already_made_writes_nothing() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let last = keyed.center("tab Three") + point(px(20.0), px(0.0));
    keyed.drag_to("tab One", last);
    keyed.let_motion_end();
    let state = keyed.folder.path().join("state.json");
    std::fs::remove_file(&state).unwrap();

    keyed.release(last);
    keyed.let_motion_end();

    assert_eq!(keyed.strips(), [["Two", "Three", "One"]]);
    assert!(!state.exists());
}

#[test]
fn a_tab_let_go_on_nothing_or_on_its_own_panes_goes_back_where_it_began() {
    for lands_on_its_own_panes in [false, true] {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
        let group = keyed.groups().remove(0);
        let target = if lands_on_its_own_panes {
            keyed.center(&format!("group-body {group}"))
        } else {
            outside()
        };
        let over_three = keyed.center("tab Three");

        keyed.drag_to("tab One", over_three);
        assert_ne!(keyed.strips(), [["One", "Two", "Three"]]);
        keyed.move_holding(target);
        keyed.release(target);

        assert_eq!(
            keyed.strips(),
            [["One", "Two", "Three"]],
            "{lands_on_its_own_panes}"
        );
    }
}

#[test]
fn a_tab_put_back_returns_between_the_neighbours_left_open() {
    let ways: [(&[&str], &[&str]); 4] = [
        (&["Three"], &["One", "Two", "Four"]),
        (&["One"], &["Two", "Three", "Four"]),
        (&["One", "Three"], &["Two", "Four"]),
        (&["Two"], &["One", "Three", "Four"]),
    ];
    for (closed, left) in ways {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three", "Four"]);
        let over_four = keyed.center("tab Four") + point(px(20.0), px(0.0));
        keyed.drag_to("tab Two", over_four);
        assert_eq!(keyed.strips(), [["One", "Three", "Four", "Two"]]);

        closed.iter().for_each(|tab| keyed.close(tab));
        keyed.move_holding(outside());
        keyed.release(outside());

        assert_eq!(keyed.strips(), [left], "{closed:?}");
    }
}

#[test]
fn a_tab_let_go_on_its_own_strip_past_the_tabs_stays_where_the_drag_took_it() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let group = keyed.groups().remove(0);
    let over_two = keyed.center("tab Two") + point(px(20.0), px(0.0));
    let past = keyed.center(&format!("strip-end {group}"));

    keyed.drag_to("tab One", over_two);
    keyed.move_holding(past);
    keyed.release(past);

    assert_eq!(keyed.strips(), [["Two", "One"]]);
}

#[test]
fn a_tab_let_go_on_another_group_joins_it_where_it_was_let_go() {
    let targets: [(&str, &[&[&str]]); 3] = [
        ("strip-end RIGHT", &[&["Two"], &["Right", "One"]]),
        ("group-body RIGHT", &[&["Two"], &["Right", "One"]]),
        ("tab Right", &[&["Two"], &["One", "Right"]]),
    ];
    for (target, strips) in targets {
        let mut keyed = Keyed::over_two_wide_groups();
        let right = keyed.groups().remove(1);
        let at = keyed.center(&target.replace("RIGHT", &right)) - point(px(20.0), px(0.0));

        keyed.drag_to("tab One", at);
        assert_eq!(keyed.strips(), [vec!["One", "Two"], vec!["Right"]]);
        keyed.release(at);

        assert_eq!(keyed.strips(), strips, "{target}");
        assert_eq!(keyed.name_of_active_tab().as_deref(), Some("One"));
        assert!(keyed.has_keyboard_in_focused_pane(), "{target}");
    }
}

#[test]
fn a_tab_let_go_on_a_band_makes_a_group_on_that_side_unless_it_is_alone_in_its_own() {
    let bands: [(&str, &str, &[&[&str]]); 3] = [
        ("tab One", "RIGHT after", &[&["Two"], &["Right"], &["One"]]),
        ("tab One", "LEFT before", &[&["One"], &["Two"], &["Right"]]),
        ("tab Right", "RIGHT after", &[&["One", "Two"], &["Right"]]),
    ];
    for (tab, band, strips) in bands {
        let mut keyed = Keyed::over_two_wide_groups();
        let groups = keyed.groups();
        let (group, side) = band.split_once(' ').unwrap();
        let group = &groups[usize::from(group == "RIGHT")];
        let body = keyed.bounds(&format!("group-body {group}"));
        let x = match side {
            "before" => body.left() + px(20.0),
            _ => body.right() - px(20.0),
        };
        keyed.drop_at(tab, point(x, body.center().y));

        assert_eq!(keyed.strips(), strips, "{tab} on {band}");
    }
}

#[test]
fn a_dragged_tab_closed_before_it_is_let_go_changes_nothing() {
    let mut keyed = Keyed::over_two_wide_groups();
    let right = keyed.groups().remove(1);
    let body = keyed.center(&format!("group-body {right}"));

    keyed.drag_to("tab One", body);
    keyed.close("One");
    keyed.release(body);

    assert_eq!(keyed.strips(), [["Two"], ["Right"]]);
    assert_eq!(keyed.cx.debug_bounds("band Before"), None);
}

#[test]
fn a_tab_let_go_on_another_worktrees_row_moves_there_and_is_shown() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let row = keyed.center("worktree-row /repos/feature");

    keyed.drop_at("tab One", row);

    assert_eq!(keyed.strips(), [["Two"]]);
    assert_eq!(keyed.strips_of(FEATURE), [["One"]]);
    let selected = keyed.saved(|workspace| workspace.selected_worktree_id.clone());
    assert_eq!(selected, Some(WorktreeId::new(FEATURE)));
}

#[test]
fn a_row_that_cannot_take_the_tab_puts_it_back_and_never_lights() {
    for is_busy in [false, true] {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
        let target = if is_busy { FEATURE } else { REPOSITORY };
        if is_busy {
            keyed.cx.update(|_, cx| {
                let project = ProjectId::new(REPOSITORY);
                begin_stage_for_test(
                    &WorktreeId::new(FEATURE),
                    &project,
                    "f",
                    Stage::PreDeleteHook,
                    cx,
                );
            });
            keyed.cx.run_until_parked();
        }
        let row = keyed.center(&format!("worktree-row {target}"));
        let over_two = keyed.center("tab Two") + point(px(20.0), px(0.0));

        keyed.drag_to("tab One", over_two);
        assert_eq!(keyed.strips(), [["Two", "One"]], "{target}");
        keyed.move_holding(row);
        assert!(!keyed.is_row_marked(target));
        keyed.release(row);

        assert_eq!(keyed.strips(), [["One", "Two"]], "{target}");
        assert!(keyed.strips_of(FEATURE).is_empty());
    }
}

impl Keyed {
    fn is_row_marked(&mut self, worktree: &str) -> bool {
        let section = InterfaceSection::ProjectsPanel;
        let wash = self.color(InterfaceColorKey::SelectionBackground, section);
        let selection = self.color(InterfaceColorKey::Selection, section);
        let row = self.bounds(&format!("worktree-row {worktree}"));
        let is_edged = self.cx.update(|window, _| {
            let scale = window.scale_factor();
            window.painted_quads().iter().any(|quad| {
                quad.border_color == selection
                    && quad.border_style == gpui::BorderStyle::Dashed
                    && quad.border_widths.left == px(2.0).scale(scale)
                    && quad.bounds == row.scale(scale)
            })
        });
        is_edged && self.is_filled(row, wash)
    }
}

#[test]
fn another_worktrees_row_under_a_dragged_tab_is_washed_inside_a_dashed_border() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let row = keyed.center("worktree-row /repos/feature");
    assert!(!keyed.is_row_marked(FEATURE));

    keyed.drag_to("tab One", row);
    assert!(keyed.is_row_marked(FEATURE));

    keyed.move_holding(outside());
    assert!(!keyed.is_row_marked(FEATURE));
}

#[test]
fn a_file_tab_shuffles_past_a_terminal_tab_and_no_worktree_row_takes_it() {
    let mut keyed = Keyed::over(|store| {
        let repository = &WorktreeId::new(REPOSITORY);
        store.open_file_tab("src/main.rs", repository).unwrap();
        let tab = store.open_tab(repository, None, None).unwrap();
        store.set_custom_title(tab.id, Some("Shell"));
    });
    let row = keyed.center("worktree-row /repos/feature");
    let over_shell = keyed.center("tab Shell") + point(px(20.0), px(0.0));

    keyed.drag_to("tab main.rs", over_shell);
    assert_eq!(keyed.strips(), [["Shell", "src/main.rs"]]);
    keyed.move_holding(row);
    assert!(!keyed.is_row_marked(FEATURE));
    keyed.release(row);

    assert_eq!(keyed.strips(), [["src/main.rs", "Shell"]]);
    assert!(keyed.strips_of(FEATURE).is_empty());
}

#[test]
fn a_tabs_place_in_another_strip_is_marked_by_an_upright_line_clear_of_the_strips_edges() {
    let mut keyed = Keyed::over_two_wide_groups();
    let color = keyed.color(InterfaceColorKey::Selection, InterfaceSection::TabBar);
    let tab = keyed.bounds("tab Right");
    let line = |x: Pixels| {
        Bounds::from_corners(
            point(x - px(1.0), tab.top() + px(6.0)),
            point(x + px(1.0), tab.bottom() - px(6.0)),
        )
    };
    let nudge = point(px(20.0), px(0.0));

    keyed.drag_to("tab One", tab.center() - nudge);
    assert!(keyed.is_filled(line(tab.left()), color));

    keyed.move_holding(tab.center() + nudge);
    assert!(keyed.is_filled(line(tab.right()), color));
    assert!(!keyed.is_filled(line(tab.left()), color));
}
