//! The mouse over a pane: clicks, drags and the wheel, to a program that
//! asked for the mouse or to selection and the scrollback.

use gpui::{
    App, Context, CursorHideMode, CursorStyle, EntityId, Global, Hitbox, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Task,
    Window,
};
use libghostty_vt::mouse::{Action, Button};
use multishell_platform::{is_control_click, selection_clipboard};
use multishell_terminal::config::{MiddleClickAction, RightClickAction};
use multishell_terminal::grid_geometry::{GridCell, GridPoint};
use multishell_terminal::input::ghostty_mods;
use multishell_terminal::links::{LinkTarget, PaneLink};
use multishell_terminal::pointer_routing::{
    MouseCapture, WheelRoute, as_clicked, asks_for_link, first_held, program_button,
    released_unheard, wheel_arrow, wheel_route,
};
use multishell_terminal::pointer_style::{selects_rectangle, style_for_keys, style_for_shape};
use multishell_terminal::screen::{ClipboardKind, PointerReport, Screen};
use multishell_terminal::wheel_scroll::{
    WheelDelta, WheelRule, WheelScroll, sideways_wheel_button, viewport_scroll, wheel_button,
};
use multishell_ui::autoscroll::follow_autoscroll;
use multishell_ui::clipboard::copy_text;
use multishell_ui::components::tab_stepping::is_keyboard_free;

use super::keyboard::InputSource;
use super::{KEY_CONTEXT, TerminalPane};
use crate::terminal::link_clicks::{ClickedPane, follow_click, names_a_file};

#[derive(Default)]
pub(super) struct PointerState {
    /// Buttons pressed over this pane and not yet released; their drags and
    /// releases are the pane's wherever in the window they happen.
    held: Vec<MouseButton>,
    /// The same of buttons GPUI has no name for.
    held_extra: Vec<Button>,
    /// The pane as last painted, which says whether something lies over it.
    pub(super) hitbox: Option<Hitbox>,
    /// Where the pointer last was, in the window.
    position: Option<Point<Pixels>>,
    is_selecting: bool,
    /// The keys held at the drag's last move make it a block of columns.
    is_rectangle: bool,
    /// Where the left button went down, while it is held: a
    /// link is clicked only where it was pressed.
    pressed_cell: Option<GridCell>,
    /// The program holding the mouse never hears of a press on a link, nor
    /// of the drag or release after it.
    is_press_kept_from_program: bool,
    /// The link last painted as hovered.
    shown_link: Option<PaneLink>,
    /// The pointer last drawn for the program, kept over a shape with no cursor.
    program_style: Option<CursorStyle>,
    shown_style: Option<CursorStyle>,
    rows: WheelScroll,
    columns: WheelScroll,
    autoscroll: Option<Task<()>>,
}

impl PointerState {
    pub(super) fn is_holding_a_button(&self) -> bool {
        !self.held.is_empty() || !self.held_extra.is_empty()
    }

    /// A pane not painted hears no release that would end it.
    pub(super) fn stop_autoscroll(&mut self) {
        self.autoscroll = None;
    }

    #[cfg(test)]
    pub(super) fn shown_link_for_test(&self) -> Option<&PaneLink> {
        self.shown_link.as_ref()
    }
}

/// The pane whose setting the app's pointer follows. The pane losing the
/// keyboard may hear of it after the one getting it.
struct PointerHidingPane(Option<EntityId>);

impl Global for PointerHidingPane {}

pub(super) fn give_up_pointer_hiding(pane: EntityId, cx: &mut App) {
    let holder = cx.try_global::<PointerHidingPane>().and_then(|it| it.0);
    if holder == Some(pane) {
        cx.set_global(PointerHidingPane(None));
        cx.set_cursor_hide_mode(CursorHideMode::default());
    }
}

impl TerminalPane {
    pub(crate) fn is_under_pointer(&self, window: &Window) -> bool {
        let hitbox = self.pointer.hitbox.as_ref();
        hitbox.is_some_and(|hitbox| hitbox.is_hovered(window))
    }

    /// The file's `mouse-reporting`, unless the pane's toggle has turned it.
    pub(super) fn reports_mouse(&self) -> bool {
        self.mouse_reporting_toggle
            .unwrap_or(self.settings.mouse_reporting)
    }

    fn capture(&self) -> Option<MouseCapture> {
        let screen = self.screen.as_ref()?;
        Some(MouseCapture::new(
            self.reports_mouse(),
            screen.program_tracks_mouse(),
            self.settings.mouse_shift_capture,
            screen.program_asks_for_shift(),
        ))
    }

    /// It tracks the mouse, and the keys held do not take the mouse back.
    pub(super) fn program_hears_click(&self, held: Modifiers) -> bool {
        self.capture()
            .is_some_and(|capture| capture.takes_button(held.shift))
    }

    /// Right and middle clicks take the keyboard as a left one does.
    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let is_control_click = is_control_click(event.button);
        // GPUI marks no Control-click as the one that brings the window forward.
        if is_control_click && !window.is_window_active() {
            return;
        }
        let (button, modifiers) = as_clicked(event.button, event.modifiers, is_control_click);
        let event = &MouseDownEvent {
            button,
            modifiers,
            ..event.clone()
        };
        self.pointer.position = Some(event.position);
        if !self.pointer.held.contains(&event.button) {
            self.pointer.held.push(event.button);
        }
        let (Some(capture), Some(point)) = (self.capture(), self.grid_point(event.position)) else {
            return;
        };
        if event.button == MouseButton::Left {
            self.pointer.pressed_cell = Some(point.cell);
            self.pointer.is_press_kept_from_program = capture.takes_button(event.modifiers.shift)
                && self
                    .link_under(event.position, event.modifiers, cx)
                    .is_some();
            if self.pointer.is_press_kept_from_program {
                return;
            }
        }
        if capture.takes_button(event.modifiers.shift) {
            let button = program_button(event.button);
            self.report_press(button, event.position, event.modifiers, cx);
            return;
        }
        match event.button {
            MouseButton::Left => {
                let third_selects_output = event.modifiers.secondary(cx);
                if let Some(screen) = &mut self.screen {
                    if event.modifiers.shift && screen.extends_selection() {
                        self.pointer.is_rectangle = selects_rectangle(event.modifiers);
                        screen.selection_drag(point, self.pointer.is_rectangle);
                    } else {
                        screen.selection_press(point, third_selects_output);
                    }
                    self.pointer.is_selecting = true;
                }
            }
            MouseButton::Middle => self.paste_on_middle_click(cx),
            MouseButton::Right => {
                let link = self.link_under(event.position, event.modifiers, cx);
                self.act_on_right_click(point, link, cx);
            }
            MouseButton::Navigate(_) => {}
        }
        cx.notify();
    }

    fn report_press(
        &mut self,
        button: Button,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if let Some(screen) = &mut self.screen {
            screen.clear_selection();
            screen.cancel_selection_gesture();
        }
        self.report(Action::Press, Some(button), position, modifiers);
        cx.notify();
    }

    /// A press is the pane's the pointer last moved over, and its release that pane's too.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn extra_button(
        &mut self,
        button: Button,
        is_down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = window.mouse_position();
        let held = self.pointer.held_extra.iter().position(|it| *it == button);
        match (is_down, held) {
            (true, None) => {
                if !window.is_window_active() || self.pointer.position != Some(position) {
                    return;
                }
                window.focus(&self.focus_handle, cx);
                self.pointer.held_extra.push(button);
            }
            (false, Some(index)) => {
                self.pointer.held_extra.remove(index);
            }
            _ => return,
        }
        let modifiers = window.modifiers();
        if !self.program_hears_click(modifiers) {
            return;
        }
        match is_down {
            true => self.report_press(button, position, modifiers, cx),
            false => self.report(Action::Release, Some(button), position, modifiers),
        }
    }

    fn paste_on_middle_click(&mut self, cx: &mut Context<Self>) {
        let (text, origin) = match self.settings.middle_click_action {
            MiddleClickAction::ClipboardPaste => (
                self.clipboard_text(InputSource::User, cx),
                ClipboardKind::Clipboard,
            ),
            MiddleClickAction::PrimaryPaste => {
                (selection_clipboard::read(cx), ClipboardKind::Selection)
            }
            MiddleClickAction::Ignore => return,
        };
        let _nothing_to_paste = self.paste_copied(text, origin, cx);
    }

    fn act_on_right_click(
        &mut self,
        point: GridPoint,
        link: Option<PaneLink>,
        cx: &mut Context<Self>,
    ) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let has_selection = screen.selected_text().is_some();
        match self.settings.right_click_action {
            RightClickAction::ContextMenu => {
                if !screen.is_selected(point) {
                    match link {
                        Some(link) => screen.select_cells(&link.cells),
                        None => screen.select_word_at(point),
                    }
                    self.copy_on_select(cx);
                }
            }
            RightClickAction::Copy => self.copy_and_clear_selection(cx),
            RightClickAction::CopyOrPaste if has_selection => self.copy_and_clear_selection(cx),
            RightClickAction::Paste | RightClickAction::CopyOrPaste => {
                screen.clear_selection();
                self.paste_from_clipboard(InputSource::User, cx);
            }
            RightClickAction::Ignore => {}
        }
    }

    fn copy_and_clear_selection(&mut self, cx: &mut Context<Self>) {
        self.copy_selection(cx);
        if let Some(screen) = &mut self.screen {
            screen.clear_selection();
        }
    }

    /// Ghostty's `focus-follows-mouse`, which moves the keyboard between
    /// panes and never out of a field being typed in.
    fn take_keyboard_under_mouse(
        &self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings.focus_follows_mouse
            || event.pressed_button.is_some()
            || !window.is_window_active()
            || self.focus_handle.is_focused(window)
        {
            return;
        }
        let is_held_by_pane = window
            .context_stack()
            .iter()
            .any(|context| context.contains(KEY_CONTEXT));
        if is_held_by_pane || is_keyboard_free(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
    }

    /// GPUI hides the pointer at every key typed, which over a pane is
    /// Ghostty's `mouse-hide-while-typing` to say.
    pub(super) fn follow_pointer_hiding(&self, cx: &mut Context<Self>) {
        let pane = cx.entity_id();
        if !self.keyboard.has_keyboard() {
            return give_up_pointer_hiding(pane, cx);
        }
        cx.set_global(PointerHidingPane(Some(pane)));
        cx.set_cursor_hide_mode(match self.settings.mouse_hide_while_typing {
            true => CursorHideMode::OnTyping,
            false => CursorHideMode::Never,
        });
    }

    /// The pointer to draw while `held` is down, with no link under it.
    fn pointer_style(&self, held: Modifiers) -> CursorStyle {
        let program_tracks_mouse = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.program_tracks_mouse());
        style_for_keys(held, program_tracks_mouse)
            .or(self.pointer.program_style)
            .unwrap_or(CursorStyle::IBeam)
    }

    pub(super) fn pointer_to_show(&mut self, held: Modifiers) -> CursorStyle {
        let program_style = self
            .screen
            .as_ref()
            .and_then(|screen| style_for_shape(screen.pointer_shape()));
        self.pointer.program_style = program_style.or(self.pointer.program_style);
        let style = self.pointer_style(held);
        self.pointer.shown_style = Some(style);
        style
    }

    /// A move over the pane with no button of its held.
    pub(super) fn hover(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.take_keyboard_under_mouse(event, window, cx);
        self.take_unheard_releases(event, cx);
        if !self.pointer.is_holding_a_button() {
            self.pointer_moved(event, window, cx);
        }
    }

    /// A move anywhere in the window while a button pressed on the pane is held.
    pub(super) fn drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.take_unheard_releases(event, cx);
        if self.pointer.is_holding_a_button() {
            self.pointer_moved(event, window, cx);
        }
    }

    /// A pane not painted when a button went up hears no release, so the
    /// next move ends what it began: the selection, the program's press.
    fn take_unheard_releases(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        for button in released_unheard(&self.pointer.held, event.pressed_button) {
            if button == MouseButton::Left {
                self.pointer.pressed_cell = None;
            }
            let release = MouseUpEvent {
                button,
                position: event.position,
                modifiers: event.modifiers,
                click_count: 1,
            };
            self.mouse_up(&release, cx);
        }
    }

    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.position = Some(event.position);
        let Some(capture) = self.capture() else {
            return;
        };
        if self.pointer.is_press_kept_from_program {
            return;
        }
        let is_holding = self.pointer.is_holding_a_button();
        if capture.takes_motion(event.modifiers.shift, is_holding) {
            let button = first_held(&self.pointer.held).map(program_button);
            self.report(Action::Motion, button, event.position, event.modifiers);
            return;
        }
        if !self.pointer.is_selecting || !self.pointer.held.contains(&MouseButton::Left) {
            return;
        }
        let Some(point) = self.grid_point(event.position) else {
            return;
        };
        self.pointer.is_rectangle = selects_rectangle(event.modifiers);
        if let Some(screen) = &mut self.screen {
            screen.selection_drag(point, self.pointer.is_rectangle);
        }
        let is_past_an_edge = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.is_selection_autoscrolling());
        follow_autoscroll(
            &mut self.pointer.autoscroll,
            is_past_an_edge,
            Self::autoscroll_step,
            window,
            cx,
        );
        cx.notify();
    }

    /// A release anywhere in the window of a button pressed on the pane.
    pub(super) fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let is_control_click = is_control_click(event.button);
        let (button, modifiers) = as_clicked(event.button, event.modifiers, is_control_click);
        let event = &MouseUpEvent {
            button,
            modifiers,
            ..event.clone()
        };
        let Some(index) = self.pointer.held.iter().position(|b| *b == event.button) else {
            return;
        };
        self.pointer.held.remove(index);
        self.pointer.position = Some(event.position);
        let mut clicked_link = None;
        let mut moves_prompt_cursor = None;
        if event.button == MouseButton::Left && self.pointer.pressed_cell.is_some() {
            clicked_link = self.link_under(event.position, event.modifiers, cx);
            self.pointer.pressed_cell = None;
        }
        if event.button == MouseButton::Left && std::mem::take(&mut self.pointer.is_selecting) {
            self.pointer.autoscroll = None;
            if let (Some(point), Some(screen)) = (self.grid_point(event.position), &mut self.screen)
            {
                screen.selection_release(point);
                moves_prompt_cursor = screen.prompt_click(point);
            }
            self.copy_on_select(cx);
        }
        if let Some(link) = clicked_link {
            self.pointer.is_press_kept_from_program = false;
            self.open_link(&link.target, cx);
            cx.notify();
            return;
        }
        if let Some(keys) = moves_prompt_cursor {
            self.send(keys);
        }
        if event.button == MouseButton::Left
            && std::mem::take(&mut self.pointer.is_press_kept_from_program)
        {
            return;
        }
        if let Some(capture) = self.capture()
            && capture.takes_button(event.modifiers.shift)
        {
            let button = program_button(event.button);
            self.report(
                Action::Release,
                Some(button),
                event.position,
                event.modifiers,
            );
        }
        cx.notify();
    }

    /// The link a click at `position` with `held` down would open.
    pub(super) fn link_under(
        &self,
        position: Point<Pixels>,
        held: Modifiers,
        cx: &App,
    ) -> Option<PaneLink> {
        let capture = self.capture()?;
        if !asks_for_link(capture, held, Modifiers::secondary_key(cx))
            || !self.drawn_bounds()?.contains(&position)
        {
            return None;
        }
        let point = self.grid_point(position)?;
        let pressed = self.pointer.pressed_cell;
        if pressed.is_some_and(|cell| cell != point.cell) {
            return None;
        }
        let screen = self.screen.as_ref()?;
        if capture.is_reporting() {
            screen.link_over_program_at(point, names_a_file)
        } else {
            screen.link_at(point)
        }
    }

    /// A path is read from the directory the shell reports, else from where
    /// the pane started.
    fn open_link(&self, target: &LinkTarget, cx: &mut Context<Self>) {
        let directory = self.summary.directory.as_ref();
        let pane = ClickedPane {
            pane: cx.weak_entity(),
            host: self.home.host.clone(),
            directory: directory.unwrap_or(&self.home.directory).clone(),
        };
        follow_click(target, pane, cx);
    }

    /// The pointer or the keys held changed, wherever the pointer is.
    pub(crate) fn follow_link(
        &mut self,
        position: Point<Pixels>,
        held: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if self.link_under(position, held, cx) != self.pointer.shown_link
            || Some(self.pointer_style(held)) != self.pointer.shown_style
        {
            cx.notify();
        }
    }

    /// The link to paint as hovered. Read at each paint, so text printed or
    /// scrolled under a still pointer is judged as it appears.
    pub(super) fn link_to_show(
        &mut self,
        is_hovered: bool,
        window: &Window,
        cx: &App,
    ) -> Option<PaneLink> {
        self.pointer.shown_link = (is_hovered && window.is_window_active())
            .then(|| self.link_under(window.mouse_position(), window.modifiers(), cx))
            .flatten();
        self.pointer.shown_link.clone()
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        screen.select_all();
        self.copy_on_select(cx);
        true
    }

    /// Ghostty's `copy-on-select`, done as the drag ends rather than at
    /// each move.
    fn copy_on_select(&mut self, cx: &mut Context<Self>) {
        let copy_on_select = self.settings.copy_on_select;
        if !copy_on_select.copies_to_clipboard() && !copy_on_select.copies_to_primary() {
            return;
        }
        let Some(text) = self
            .screen
            .as_ref()
            .and_then(|screen| screen.text_to_copy())
        else {
            return;
        };
        if copy_on_select.copies_to_primary() {
            selection_clipboard::write(text.clone(), cx);
        }
        if copy_on_select.copies_to_clipboard() {
            copy_text(text, cx);
        }
    }

    fn autoscroll_step(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(point) = self.pointer.position.and_then(|p| self.grid_point(p)) else {
            return;
        };
        if let Some(screen) = &mut self.screen
            && screen.is_selection_autoscrolling()
        {
            screen.selection_autoscroll_step(point, self.pointer.is_rectangle);
            cx.notify();
        }
    }

    pub(super) fn scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.position = Some(event.position);
        let (Some(capture), Some(screen)) = (self.capture(), &mut self.screen) else {
            return;
        };
        let size = screen.size();
        let (sideways, upward) = match event.delta {
            ScrollDelta::Lines(lines) => (WheelDelta::Lines(lines.x), WheelDelta::Lines(lines.y)),
            ScrollDelta::Pixels(points) => (
                WheelDelta::Points(f32::from(points.x)),
                WheelDelta::Points(f32::from(points.y)),
            ),
        };
        let rule = WheelRule::host();
        let multiplier = self.settings.mouse_scroll_multiplier;
        let rows = self
            .pointer
            .rows
            .rows(upward, size.cell_height as f32, multiplier, rule);
        let columns = self
            .pointer
            .columns
            .columns(sideways, size.cell_width as f32, rule);
        let had_selection = screen.has_selection();
        if capture.is_reporting() {
            screen.clear_selection();
        }
        let route = wheel_route(
            screen.is_alternate_screen(),
            screen.has_alternate_scroll(),
            screen.program_tracks_mouse(),
            capture,
        );
        match route {
            WheelRoute::Arrows if rows != 0 => {
                screen.clear_selection();
                let arrow = wheel_arrow(rows, screen.has_application_cursor_keys());
                self.send(arrow.repeat(rows.unsigned_abs() as usize));
            }
            WheelRoute::Arrows => {}
            WheelRoute::Program => {
                let turns = (0..rows.unsigned_abs())
                    .map(|_| wheel_button(rows))
                    .chain((0..columns.unsigned_abs()).map(|_| sideways_wheel_button(columns)));
                for button in turns.collect::<Vec<_>>() {
                    self.report(Action::Press, Some(button), event.position, event.modifiers);
                }
            }
            WheelRoute::Scrollback if rows != 0 => {
                screen.scroll(viewport_scroll(rows));
                cx.notify();
            }
            WheelRoute::Scrollback => {}
        }
        if had_selection && !self.screen.as_ref().is_some_and(Screen::has_selection) {
            cx.notify();
        }
    }

    fn report(
        &mut self,
        action: Action,
        button: Option<Button>,
        position: Point<Pixels>,
        modifiers: Modifiers,
    ) {
        let Some(point) = self.grid_point(position) else {
            return;
        };
        let is_holding = self.pointer.is_holding_a_button();
        let Some(screen) = &mut self.screen else {
            return;
        };
        let bytes = screen.encode_mouse(PointerReport {
            action,
            button,
            mods: ghostty_mods(modifiers),
            x: point.x as f32,
            y: point.y as f32,
            any_button_pressed: is_holding,
        });
        self.send(bytes);
    }
}
