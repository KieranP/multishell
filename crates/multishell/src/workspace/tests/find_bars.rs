use gpui::{Bounds, Hsla, Pixels, Quad, ScaledPixels, point, size};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::shared::layout::SplitAxis;
use multishell_ui::appearance::Appearance;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, TerminalColorKey};

use super::window_keybinds::Keyed;
use super::*;
use crate::find::HasFindBar;
use crate::menus::{MenuCommand, menu_items_now, perform};
use crate::terminal::TerminalPane;

impl Keyed {
    fn over_two_panes_wide(width: f32) -> Keyed {
        let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal]);
        keyed.cx.simulate_resize(size(px(width), px(800.0)));
        keyed.cx.run_until_parked();
        assert_eq!(keyed.tab().focused_session_id, keyed.pane_ids()[1]);
        keyed
    }

    fn pane_ids(&mut self) -> Vec<PaneId> {
        self.tab().root.session_ids()
    }

    fn in_pane<R>(
        &mut self,
        index: usize,
        act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> R,
    ) -> R {
        let id = self.pane_ids()[index];
        let done = self.window.update(&mut self.cx, |workspace, window, cx| {
            let pane = workspace.panes().read(cx).pane(id).unwrap().clone();
            pane.update(cx, |pane, cx| act(pane, window, cx))
        });
        self.cx.run_until_parked();
        done.unwrap()
    }

    fn bars_up(&mut self) -> [bool; 2] {
        [0, 1].map(|index| self.in_pane(index, |pane, _, _| pane.find_bar_text().is_some()))
    }

    fn find_color(&self, key: InterfaceColorKey) -> Hsla {
        self.color(key, InterfaceSection::FindBar)
    }

    fn quads(&mut self) -> Vec<Quad> {
        self.cx.update(|window, _| window.painted_quads())
    }

    fn scaled(&mut self, bounds: Bounds<Pixels>) -> Bounds<ScaledPixels> {
        self.cx
            .update(|window, _| bounds.scale(window.scale_factor()))
    }

    /// The last one's place in the paint order, as the theme gives a field's
    /// well the terminal's own colour, and its bounds in points.
    fn painted_in(&mut self, pane: Bounds<Pixels>, color: Hsla) -> Option<(usize, Bounds<Pixels>)> {
        let within = self.scaled(pane);
        let scale = self.cx.update(|window, _| window.scale_factor());
        let quads = self.quads();
        let place = quads.iter().rposition(|quad| {
            quad.background == color.into() && within.contains(&quad.bounds.center())
        })?;
        let points = |length: ScaledPixels| px(length.0 / scale);
        let drawn = quads[place].bounds;
        Some((
            place,
            Bounds::new(
                point(points(drawn.left()), points(drawn.top())),
                size(points(drawn.size.width), points(drawn.size.height)),
            ),
        ))
    }
}

#[test]
fn a_panes_find_bar_has_its_full_width_and_shrinks_with_a_narrow_pane() {
    for window_width in [1800.0, 760.0] {
        let mut keyed = Keyed::over_two_panes_wide(window_width);
        keyed.in_pane(0, |pane, window, cx| pane.show_find_text("x", window, cx));
        let pane = keyed.pane_bounds()[0];
        let background = keyed.find_color(InterfaceColorKey::Background);
        let (_, bar) = keyed.painted_in(pane, background).unwrap();

        let room = f32::from(pane.size.width) - 24.0;
        assert_eq!(room < 340.0, window_width < 1000.0, "{pane:?}");
        assert!((f32::from(bar.size.width) - room.min(340.0)).abs() <= 1.0);
        assert!((bar.top() - pane.top() - px(12.0)).abs() <= px(1.0));
        assert!((pane.right() - bar.right() - px(12.0)).abs() <= px(1.0));
    }
}

#[test]
fn a_find_bar_and_its_well_grow_with_the_ui_font() {
    for (font_size, well_height) in [(13.0, 29.0), (20.0, 44.0)] {
        let mut keyed = Keyed::over_two_panes_wide(1800.0);
        keyed.cx.update(|window, cx| {
            cx.global_mut::<Appearance>().metrics = Metrics::new(font_size);
            window.refresh();
        });
        keyed.in_pane(0, |pane, window, cx| pane.show_find_text("x", window, cx));
        let pane = keyed.pane_bounds()[0];
        let height_of = |keyed: &mut Keyed, key| {
            let color = keyed.find_color(key);
            keyed.painted_in(pane, color).unwrap().1.size.height
        };

        let well = height_of(&mut keyed, InterfaceColorKey::FieldBackground);
        assert_eq!(well, px(well_height));
        let bar = height_of(&mut keyed, InterfaceColorKey::Background);
        assert_eq!(bar, px(well_height + 14.0));
    }
}

#[test]
fn a_find_bar_is_drawn_over_its_panes_fade_and_over_the_focus_ring() {
    let mut keyed = Keyed::over_two_panes_wide(1800.0);
    for index in [0, 1] {
        keyed.in_pane(index, |pane, window, cx| {
            pane.show_find_text("x", window, cx);
        });
    }
    let (fade, ring) = keyed.cx.read(|cx| {
        let theme = cx.global::<Appearance>().theme;
        let washed_out = 1.0 - theme.inactive_pane_opacity();
        (
            theme.terminal_background().opacity(washed_out),
            Hsla::from(theme.terminal_rgb(TerminalColorKey::FocusRing).unwrap()),
        )
    });
    let [faded, focused] = keyed.pane_bounds()[..] else {
        panic!("two panes")
    };
    let background = keyed.find_color(InterfaceColorKey::Background);

    let (fade, washed) = keyed.painted_in(faded, fade).unwrap();
    let (bar, _) = keyed.painted_in(faded, background).unwrap();
    assert_eq!(washed.size.width.round(), faded.size.width.round());
    assert!(fade < bar, "fade {fade}, bar {bar}");

    let (bar, _) = keyed.painted_in(focused, background).unwrap();
    let within = keyed.scaled(focused);
    let ring = keyed
        .quads()
        .iter()
        .position(|quad| quad.border_color == ring && within.contains(&quad.bounds.center()));
    assert!(ring.unwrap() < bar, "ring {ring:?}, bar {bar}");
}

#[test]
fn the_menus_find_items_act_on_the_bar_whose_field_has_the_keyboard() {
    let mut keyed = Keyed::over_two_panes_wide(1800.0);
    keyed.in_pane(0, |pane, window, cx| pane.open_find(window, cx));
    assert_eq!(keyed.bars_up(), [true, false]);
    let close = MenuCommand::Shortcut(ShortcutCommand::CloseFind);
    let can_close = |keyed: &mut Keyed| {
        let items = TestAppContext::update(&keyed.cx, menu_items_now);
        items.iter().find(|it| it.command == close).unwrap().can_act
    };
    assert!(can_close(&mut keyed));

    TestAppContext::update(&keyed.cx, |cx| perform(close.clone(), cx));
    keyed.cx.run_until_parked();

    assert_eq!(keyed.bars_up(), [false, false]);
    assert!(!can_close(&mut keyed));
}
