//! The quick switcher's panel over the window: its field, scopes, list and keys. See
//! docs/design/quick-switcher/field-keys-and-look.md.

#[cfg(test)]
mod branch_list_tests;

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Axis, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    MouseButton, Role, ScrollHandle, SharedString, Subscription, Task, Window, actions, div, point,
    prelude::*, px, svg,
};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::screen_reader::{
    ScreenReaderText, announcement, heading_text, read_text,
};
use multishell_ui::components::scroll_bar::scroll_bar;
use multishell_ui::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use multishell_ui::components::window_cover::WindowCover;
use multishell_ui::icons::Icon;
use multishell_ui::key_binding::Shortcut;
use multishell_ui::metrics::{
    FLOATING_PANEL_CORNER_RADIUS, FLOATING_PANEL_WELL_CORNER_RADIUS, GLYPH_BUTTON_CORNER_RADIUS,
    HAIRLINE_THICKNESS, Metrics, SECTION_HEADER_HEIGHT, SIDEBAR_ROW_SPACING,
};
use multishell_ui::periodic_redraw::redraw_every;
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::line_width_in;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use tokio::sync::oneshot;

use super::files::SwitcherFiles;
use super::gathering::AppRows;
use super::layout::{
    EMPTY_TEXT_PADDING, FOOTER_HINT_GAP, GLYPH_OVERHANG, LIST_PADDING, PANEL_BORDER_WIDTH,
    PANEL_BOTTOM_GAP, PANEL_SIDE_GAP, PANEL_WIDTH, ROW_GAP, ROW_INSET, SCOPE_BAR_PADDING,
    SCOPE_GAP, SCOPE_PADDING, SIDE_INSET, WELL_MARGIN, field_height, field_text_size, list_height,
    top_inset,
};
use super::query::SwitcherQuery;
use super::results::{EmptyReason, ScrollTarget, SwitcherResults, SwitcherState};
use super::row_view::{RowLook, spoken_row, switcher_row};
use super::rows::SwitcherTarget;
use super::scope::SwitcherScope;
use super::sections::{SectionKind, sections};
use crate::agents::ELAPSED_TICK;
use crate::app::log_error;
use crate::files_panel::{FilesPanel, PanelPage, listing_key};
use crate::hosts::Hosts;
use crate::menus::{ListedMenuItem, choosable_items};
use crate::spoken::{self, state_name};
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::WorktreeTabs;

actions!(
    quick_switcher,
    [
        SelectNextRow,
        SelectPreviousRow,
        NextScope,
        PreviousScope,
        DeleteBackwardOrLeaveScope
    ]
);

/// Where Up and Down step the selection, the field keeping the keyboard.
pub(crate) const KEY_CONTEXT: &str = "QuickSwitcher";
/// The field's own keys the switcher takes over: Tab steps the scope.
pub(crate) const FIELD_KEY_CONTEXT: &str = "QuickSwitcher > TextField";

/// Every key the field deletes backward with.
#[cfg(target_os = "macos")]
const DELETE_BACKWARD_KEYS: &[&str] = &["backspace", "ctrl-h", "alt-backspace", "cmd-backspace"];
#[cfg(not(target_os = "macos"))]
const DELETE_BACKWARD_KEYS: &[&str] = &["backspace", "ctrl-backspace"];

pub(crate) fn shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("down", Box::new(SelectNextRow)),
        ("up", Box::new(SelectPreviousRow)),
    ];
    if cfg!(target_os = "macos") {
        shortcuts.push(("ctrl-n", Box::new(SelectNextRow)));
        shortcuts.push(("ctrl-p", Box::new(SelectPreviousRow)));
    }
    shortcuts
}

pub(crate) fn field_shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("tab", Box::new(NextScope)),
        ("shift-tab", Box::new(PreviousScope)),
    ];
    for key in DELETE_BACKWARD_KEYS {
        shortcuts.push((key, Box::new(DeleteBackwardOrLeaveScope)));
    }
    shortcuts
}

/// What the workspace does as the switcher asks.
pub(crate) enum QuickSwitcherEvent {
    /// Escape, or a click outside it: down, the keyboard back on the pane.
    Closed,
    /// The keyboard went to another field or pane: down, leaving it there.
    LostKeyboard,
    Chose(SwitcherTarget),
}

pub(crate) struct QuickSwitcher {
    state: SwitcherState,
    field: Entity<TextField>,
    panes: Entity<OpenPanes>,
    files_panel: Entity<FilesPanel>,
    /// The sidebar's, set by the workspace as it draws.
    worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
    /// The menu bar's items as it opened.
    commands: Vec<ListedMenuItem>,
    files: Option<SwitcherFiles>,
    /// Requests waiting for the files to land, so they list what a person would see.
    file_waiters: Vec<oneshot::Sender<()>>,
    /// What was drawn last, for where the list scrolls as it moves.
    drawn: Option<SwitcherResults>,
    /// The arrow press last said and its row's words as of it, so a wait that
    /// ticks on does not say the row again.
    announced: Option<(usize, String)>,
    scroll: ScrollHandle,
    _reading: Option<Task<()>>,
    _ticking: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<QuickSwitcherEvent> for QuickSwitcher {}

impl Focusable for QuickSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl QuickSwitcher {
    pub(crate) fn new(
        scope: SwitcherScope,
        panes: Entity<OpenPanes>,
        files_panel: Entity<FilesPanel>,
        commands: Vec<ListedMenuItem>,
        window: &mut Window,
        cx: &mut Context<QuickSwitcher>,
    ) -> QuickSwitcher {
        let theme = cx.global::<Appearance>().theme;
        let field = cx.new(|cx| {
            TextField::new(field_colors(theme), window, cx)
                .with_placeholder(scope.prompt().into())
                .without_undo()
        });
        let events = cx.subscribe(&field, |switcher, _, event, cx| match event {
            TextFieldEvent::Changed(_) => {}
            TextFieldEvent::Commit(_) => {
                if let Some(target) = switcher.results(cx).selection {
                    cx.emit(QuickSwitcherEvent::Chose(target));
                }
            }
            TextFieldEvent::Cancel => cx.emit(QuickSwitcherEvent::Closed),
        });
        // Kept text that is the composed text unchanged sends no `Changed`.
        let typing = cx.observe(&field, |switcher, field, cx| {
            let field = field.read(cx);
            if !field.is_composing() && field.text() != switcher.state.text {
                let text = field.text().to_owned();
                switcher.apply_text(&text, cx);
            }
        });
        let blur = cx.on_blur(
            &field.focus_handle(cx),
            window,
            Self::report_keyboard_gone_elsewhere,
        );
        let activation = cx.observe_window_activation(window, Self::report_keyboard_gone_elsewhere);
        QuickSwitcher {
            state: SwitcherState::new(scope),
            field,
            panes,
            files_panel,
            worktree_tabs: HashMap::new(),
            commands: choosable_items(commands),
            files: None,
            file_waiters: Vec::new(),
            drawn: None,
            announced: None,
            scroll: ScrollHandle::new(),
            _reading: None,
            _ticking: redraw_every(ELAPSED_TICK, cx),
            _subscriptions: vec![events, typing, blur, activation],
        }
    }

    /// A window behind another reports its field blurred too, which has the
    /// keyboard again once the window is back.
    fn report_keyboard_gone_elsewhere(
        &mut self,
        window: &mut Window,
        cx: &mut Context<QuickSwitcher>,
    ) {
        if !self.field.focus_handle(cx).is_focused(window) {
            cx.emit(QuickSwitcherEvent::LostKeyboard);
        }
    }

    pub(crate) fn scope(&self) -> SwitcherScope {
        self.state.scope
    }

    pub(crate) fn text(&self) -> &str {
        &self.state.text
    }

    #[cfg(test)]
    pub(crate) fn field_for_test(&self) -> Entity<TextField> {
        self.field.clone()
    }

    pub(crate) fn set_worktree_tabs(&mut self, tabs: HashMap<WorktreeId, WorktreeTabs>) {
        self.worktree_tabs = tabs;
    }

    pub(crate) fn set_scope(&mut self, scope: SwitcherScope, cx: &mut Context<QuickSwitcher>) {
        self.state.set_scope(scope);
        self.field.update(cx, |field, cx| {
            field.set_placeholder(scope.prompt().into(), cx)
        });
        cx.notify();
    }

    /// As though typed, for a request.
    pub(crate) fn type_text(&mut self, text: &str, cx: &mut Context<QuickSwitcher>) {
        self.apply_text(text, cx);
        let shown = self.state.text.clone();
        self.field
            .update(cx, |field, cx| field.set_text(&shown, cx));
    }

    /// A `>` that turned All to Commands leaves the field.
    fn apply_text(&mut self, text: &str, cx: &mut Context<QuickSwitcher>) {
        if self.state.set_text(text) {
            let rest = self.state.text.clone();
            let scope = self.state.scope;
            self.field.update(cx, |field, cx| {
                field.set_text(&rest, cx);
                field.set_placeholder(scope.prompt().into(), cx);
            });
        }
        cx.notify();
    }

    pub(crate) fn step_selection(
        &mut self,
        direction: CycleDirection,
        cx: &mut Context<QuickSwitcher>,
    ) {
        let results = self.results(cx);
        self.state.step_selection(direction, &results);
        cx.notify();
    }

    fn step_scope(&mut self, direction: CycleDirection, cx: &mut Context<QuickSwitcher>) {
        self.set_scope(self.state.scope.stepped(direction), cx);
    }

    /// What it lists now, reading the selected worktree's files first where
    /// they are listed and not yet read.
    pub(crate) fn results(&mut self, cx: &mut Context<QuickSwitcher>) -> SwitcherResults {
        let query = SwitcherQuery::new(&self.state.text);
        self.read_files_if_listed(&query, cx);
        self.results_for(&query, cx)
    }

    fn results_for(&self, query: &SwitcherQuery, cx: &App) -> SwitcherResults {
        let Some(workspace) = saved_workspace(cx) else {
            return self.state.results(Vec::new(), EmptyReason::NothingToList);
        };
        let panes = self.panes.read(cx);
        let rows = AppRows::new(
            workspace,
            panes,
            &self.worktree_tabs,
            &self.commands,
            self.files.as_ref(),
            cx,
        );
        let listed = sections(self.state.scope, query, &rows);
        let is_reading = self.state.lists_files(query.is_empty())
            && self.files.as_ref().is_some_and(|files| {
                files.is_first_read(query)
                    && workspace.selected_worktree_id.as_ref() == Some(files.worktree())
            });
        let reason = match (is_reading, query.is_empty()) {
            (true, _) => EmptyReason::ReadingFiles,
            (false, true) => EmptyReason::NothingToList,
            (false, false) => EmptyReason::NoMatch,
        };
        self.state.results(listed, reason)
    }

    /// Once the Files scope or text in All lists them, once an opening and again
    /// as Show Hidden Files turns: a read that failed would fail on every key.
    fn read_files_if_listed(&mut self, query: &SwitcherQuery, cx: &mut Context<QuickSwitcher>) {
        if !self.state.lists_files(query.is_empty()) {
            return;
        }
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let lists_ignored = workspace.shows_ignored_files;
        let Some(selected) = workspace.selected_worktree_id.clone() else {
            return;
        };
        if !self
            .files
            .as_ref()
            .is_some_and(|files| files.answers(&selected, lists_ignored))
        {
            self.read_files(selected, lists_ignored, cx);
        }
        if let Some(files) = &mut self.files {
            files.search(query);
        }
    }

    fn read_files(
        &mut self,
        worktree: WorktreeId,
        lists_ignored: bool,
        cx: &mut Context<QuickSwitcher>,
    ) {
        let held = self.files.take();
        let mut files = match held.filter(|files| *files.worktree() == worktree) {
            Some(files) => files.reading_again(lists_ignored),
            None => SwitcherFiles::reading(worktree.clone(), lists_ignored),
        };
        let panel = self.files_panel.read(cx);
        if let Some(last) = panel.last_listing(&worktree, cx) {
            match last.counts_from_head {
                true => files.land(Some(last.files)),
                false => files.search_meanwhile(last.files),
            }
            if last.is_current {
                self.files = Some(files);
                self._reading = None;
                self.answer_file_waiters();
                return;
            }
            files = files.reading_again(lists_ignored);
        }
        let order = listing_key(&worktree, PanelPage::Files, cx).map(|key| key.order);
        let (Some(order), Some(client)) = (order, Hosts::of_worktree(&worktree, cx)) else {
            files.land(None);
            self.files = Some(files);
            return;
        };
        self.files = Some(files);
        let reading = client.list_files(worktree.to_path_buf(), order);
        self._reading = Some(cx.spawn(async move |switcher, cx| {
            let read = reading.await;
            let _gone = switcher.update(cx, |switcher, cx| {
                let listing = match read {
                    Ok(listing) => Some(listing),
                    Err(error) => {
                        log_error("listing a worktree's files for the quick switcher", &error);
                        None
                    }
                };
                if let Some(files) = switcher
                    .files
                    .as_mut()
                    .filter(|files| *files.worktree() == worktree)
                {
                    files.land(listing.as_ref());
                }
                switcher.answer_file_waiters();
                cx.notify();
            });
        }));
    }

    fn answer_file_waiters(&mut self) {
        for waiter in self.file_waiters.drain(..) {
            let _gone = waiter.send(());
        }
    }

    /// Answered once the files it lists have landed; `None` where none is awaited.
    pub(crate) fn files_landed(
        &mut self,
        cx: &mut Context<QuickSwitcher>,
    ) -> Option<oneshot::Receiver<()>> {
        let results = self.results(cx);
        if results.empty_reason != Some(EmptyReason::ReadingFiles)
            && !self.files.as_ref().is_some_and(SwitcherFiles::is_reading)
        {
            return None;
        }
        let (landed, waiting) = oneshot::channel();
        self.file_waiters.push(landed);
        Some(waiting)
    }

    /// The list scrolls once a move, as the results say; a selection lost
    /// is forgotten so it does not come back.
    fn follow_selection(&mut self, results: &SwitcherResults) {
        if let Some(target) = self
            .drawn
            .as_ref()
            .and_then(|drawn| results.scroll_target(drawn))
        {
            self.scroll_to(&target, results);
        }
        self.state.forget_lost_selection(results);
        self.drawn = Some(results.clone());
    }

    /// Kept only while a screen reader is on and an arrow's row is selected.
    fn announce_arrows_row(&mut self, results: &SwitcherResults, is_screen_reader_on: bool) {
        let press = results
            .press_that_reached_selection()
            .filter(|_| is_screen_reader_on);
        let Some(press) = press else {
            self.announced = None;
            return;
        };
        if self
            .announced
            .as_ref()
            .is_some_and(|(said, _)| *said == press)
        {
            return;
        }
        let row = results
            .sections
            .iter()
            .flat_map(|section| &section.rows)
            .find(|row| Some(&row.target) == results.selection.as_ref());
        self.announced = row.map(|row| (press, spoken_row(row, ContinuousInstant::now())));
    }

    fn scroll_to(&self, target: &ScrollTarget, results: &SwitcherResults) {
        let mut child = 0;
        for section in &results.sections {
            if *target == ScrollTarget::SectionTitle(section.kind.clone()) {
                return self.scroll.scroll_to_item(child);
            }
            child += 1;
            for row in &section.rows {
                if *target == ScrollTarget::Row(row.target.clone()) {
                    return self.scroll.scroll_to_item(child);
                }
                child += 1;
            }
        }
        if *target == ScrollTarget::Top {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
    }
}

fn field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::in_well(theme, InterfaceSection::QuickSwitcher)
}

fn section_title(kind: &SectionKind) -> String {
    match kind {
        SectionKind::Waiting => t!("switcher-section-waiting"),
        SectionKind::Recent => t!("switcher-section-recent"),
        SectionKind::Places => t!("switcher-section-places"),
        SectionKind::Files(name) => t!("switcher-section-files", worktree = name.as_str()),
        SectionKind::ChangedFiles(name) => {
            t!("switcher-section-changed-files", worktree = name.as_str())
        }
        SectionKind::Commands => t!("switcher-section-commands"),
        SectionKind::Worktrees => t!("switcher-section-worktrees"),
        SectionKind::Tabs => t!("switcher-section-tabs"),
        SectionKind::Agents(state) => state_name(*state),
    }
}

fn empty_text(reason: EmptyReason, text: &str) -> String {
    match reason {
        EmptyReason::NoMatch => t!("switcher-no-match", text = text),
        EmptyReason::NothingToList => t!("switcher-empty"),
        EmptyReason::ReadingFiles => t!("switcher-reading-files"),
    }
}

impl QuickSwitcher {
    fn field_well(&self, theme: &Theme, metrics: Metrics) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        div()
            .debug_selector(|| "switcher-field".to_owned())
            .flex_none()
            .mx(px(WELL_MARGIN))
            .mt(px(WELL_MARGIN))
            .h(px(field_height(metrics)))
            .px(px(SIDE_INSET))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ROW_GAP))
            .rounded(px(FLOATING_PANEL_WELL_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::FieldBackground))
            .border_1()
            .border_color(color(InterfaceColorKey::FieldBorder))
            .child(
                svg()
                    .path(Icon::MagnifyingGlass.path())
                    .flex_none()
                    .size(px(metrics.glyph() + 2.0 * GLYPH_OVERHANG))
                    .m(px(-GLYPH_OVERHANG))
                    .text_color(color(InterfaceColorKey::FieldTextSecondary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(field_text_size(metrics)))
                    .child(self.field.clone()),
            )
    }

    fn scope_bar(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<QuickSwitcher>,
    ) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let scope = self.state.scope;
        let scopes = SwitcherScope::ALL.iter().copied().map(|candidate| {
            let is_chosen = candidate == scope;
            div()
                .id(("switcher-scope", candidate as usize))
                .role(Role::Button)
                .aria_label(spoken::selectable(&candidate.title(), is_chosen))
                .px(px(SCOPE_PADDING.0))
                .py(px(SCOPE_PADDING.1))
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                .when(is_chosen, |pill| {
                    pill.bg(color(InterfaceColorKey::SelectionBackground))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(InterfaceColorKey::Text))
                })
                .when(!is_chosen, |pill| {
                    pill.text_color(color(InterfaceColorKey::TextSecondary))
                })
                .child(SharedString::from(candidate.title()))
                .on_click(cx.listener(move |switcher, _, _, cx| switcher.set_scope(candidate, cx)))
        });
        div()
            .flex_none()
            .flex()
            .flex_row()
            .gap(px(SCOPE_GAP))
            .px(px(SCOPE_BAR_PADDING.0))
            .py(px(SCOPE_BAR_PADDING.1))
            .sized_text(metrics.caption())
            .children(scopes)
    }

    /// Its sections and their rows, or why there are none.
    fn result_list(
        &self,
        results: &SwitcherResults,
        look: RowLook<'_>,
        window: &mut Window,
        cx: &mut Context<QuickSwitcher>,
    ) -> AnyElement {
        let (theme, metrics) = (look.theme, look.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        match results.empty_reason {
            Some(reason) => read_text("switcher-empty", empty_text(reason, &self.state.text))
                .flex_none()
                .p(px(EMPTY_TEXT_PADDING))
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .into_any_element(),
            None => {
                let row_count: usize = results.sections.iter().map(|it| it.rows.len()).sum();
                let is_screen_reader_on = window.is_a11y_active();
                let mut children = Vec::new();
                let mut row_index = 0;
                for (index, section) in results.sections.iter().enumerate() {
                    let heading = ("switcher-section", index);
                    children.push(
                        heading_text(heading, section_title(&section.kind))
                            .flex_none()
                            .h(px(SECTION_HEADER_HEIGHT))
                            .px(px(ROW_INSET))
                            .flex()
                            .items_end()
                            .sized_text(metrics.caption())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(InterfaceColorKey::TextTertiary))
                            .into_any_element(),
                    );
                    for row in &section.rows {
                        let look = RowLook {
                            is_selected: results.selection.as_ref() == Some(&row.target),
                            ..look
                        };
                        let chosen = row.target.clone();
                        let pointed = row.target.clone();
                        children.push(
                            switcher_row(row_index, row, &look)
                                .role(Role::Button)
                                .when(is_screen_reader_on, |drawn| {
                                    let said = spoken_row(row, look.now);
                                    drawn.aria_label(spoken::selectable(&said, look.is_selected))
                                })
                                .flex_none()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(QuickSwitcherEvent::Chose(chosen.clone()));
                                }))
                                .on_mouse_move(cx.listener(move |switcher, _, _, cx| {
                                    switcher.state.point_at(&pointed);
                                    cx.notify();
                                }))
                                .into_any_element(),
                        );
                        row_index += 1;
                    }
                }
                let rows = div()
                    .id("switcher-list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(LIST_PADDING))
                    .flex()
                    .flex_col()
                    .gap(px(SIDEBAR_ROW_SPACING))
                    .children(children);
                let bar = scroll_bar(
                    "quick-switcher-scroll-bar",
                    Axis::Vertical,
                    self.scroll.clone(),
                    color(InterfaceColorKey::TextTertiary),
                    window,
                    cx,
                );
                div()
                    .debug_selector(|| "switcher-list".to_owned())
                    .relative()
                    .min_h_0()
                    .h(px(list_height(metrics, results.sections.len(), row_count)))
                    .child(rows)
                    .child(bar)
                    .into_any_element()
            }
        }
    }
}

fn footer(theme: &Theme, metrics: Metrics) -> impl IntoElement + use<> {
    let color = theme.interface_color(
        InterfaceColorKey::TextTertiary,
        InterfaceSection::QuickSwitcher,
    );
    let hints = [
        t!("switcher-hint-move"),
        t!("switcher-hint-open"),
        t!("switcher-hint-scope"),
    ];
    let close_hint = t!("switcher-hint-close");
    div()
        .id("switcher-hints")
        .debug_selector(|| "switcher-hints".to_owned())
        .flex_none()
        .reads_as(format!("{}, {close_hint}", hints.join(", ")))
        .h(px(metrics.pane_row_height()))
        .px(px(SIDE_INSET))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(FOOTER_HINT_GAP))
        .whitespace_nowrap()
        .text_size(px(metrics.badge()))
        .text_color(color)
        .children(hints.map(SharedString::from))
        .child(div().flex_1())
        .child(SharedString::from(close_hint))
}

impl Render for QuickSwitcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = self.results(cx);
        self.follow_selection(&results);
        self.announce_arrows_row(&results, window.is_a11y_active());
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let metrics = appearance.metrics;
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        self.field
            .update(cx, |field, cx| field.set_colors(field_colors(theme), cx));
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let viewport = window.viewport_size();
        let panel_width = PANEL_WIDTH
            .min(f32::from(viewport.width) - 2.0 * PANEL_SIDE_GAP)
            .max(0.0);

        let look = RowLook {
            is_selected: false,
            width: panel_width - 2.0 * LIST_PADDING,
            now: ContinuousInstant::now(),
            theme,
            metrics,
            width_of: &width_of,
        };
        let list = self.result_list(&results, look, window, cx);
        let hairline = || {
            div()
                .flex_none()
                .h(px(HAIRLINE_THICKNESS))
                .bg(color(InterfaceColorKey::Border))
        };
        // Drawn over the panel, so it takes no room from the rows.
        let border = div()
            .absolute()
            .inset_0()
            .rounded(px(FLOATING_PANEL_CORNER_RADIUS))
            .border(px(PANEL_BORDER_WIDTH))
            .border_color(color(InterfaceColorKey::Border));
        let panel = div()
            .id("quick-switcher-panel")
            .relative()
            .role(Role::Group)
            .aria_label(t!("switcher-name"))
            .w(px(panel_width))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(FLOATING_PANEL_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Background))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.field_well(theme, metrics))
            .child(self.scope_bar(theme, metrics, cx))
            .child(hairline())
            .child(list)
            .child(hairline())
            .child(footer(theme, metrics))
            .child(border);

        let announcing = self
            .announced
            .clone()
            .map(|(press, said)| announcement(("switcher-arrow-press", press), said));
        div()
            .id("quick-switcher")
            .child(WindowCover)
            .key_context(KEY_CONTEXT)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(top_inset(metrics)))
            .pb(px(PANEL_BOTTOM_GAP))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(QuickSwitcherEvent::Closed)),
            )
            .on_action(cx.listener(|switcher, _: &SelectNextRow, _, cx| {
                switcher.step_selection(CycleDirection::Next, cx);
            }))
            .on_action(cx.listener(|switcher, _: &SelectPreviousRow, _, cx| {
                switcher.step_selection(CycleDirection::Previous, cx);
            }))
            .on_action(cx.listener(|switcher, _: &NextScope, _, cx| {
                switcher.step_scope(CycleDirection::Next, cx);
            }))
            .on_action(cx.listener(|switcher, _: &PreviousScope, _, cx| {
                switcher.step_scope(CycleDirection::Previous, cx);
            }))
            // Backspace with nothing left to delete goes back to All, so a
            // `>` typed by mistake is undone; otherwise the field deletes.
            .on_action(
                cx.listener(|switcher, _: &DeleteBackwardOrLeaveScope, _, cx| {
                    if switcher.state.text.is_empty() {
                        switcher.set_scope(SwitcherScope::All, cx);
                    } else {
                        cx.propagate();
                    }
                }),
            )
            .child(panel)
            .children(announcing)
    }
}
