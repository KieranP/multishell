//! The Agents Dashboard as drawn: its header, a column per lane, and a card
//! per pane. What goes where is `AgentBoard`'s; this only draws it.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Point, Render, Role, SharedString, Stateful,
    Subscription, Task, Window, div, prelude::*, px, relative, svg,
};
use multishell_core::shared::id::SessionId;
use multishell_daemon::SessionState;

use super::activity::{BoardCover, is_board_shown};
use super::board::{AgentBoard, BoardCard, BoardColumn};
use super::board_layout::{BoardLayout, columns_room};
use super::cards::shell_name_in;
use super::clock::{ELAPSED_TICK, redraw_every};
use super::elapsed::short_elapsed_since;
use super::mark::{PaneMark, pane_mark};
use super::pane_position::position_badge;
use super::worker_chip::worker_chip;
use super::workers::worker_count_text;
use crate::agent_launch::agent_display_name;
use crate::appearance::Appearance;
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuClose, MenuPlacement, context_menu, dismissing,
};
use crate::components::knob_toggle::{KnobToggleColors, knob_toggle};
use crate::components::screen_reader::{ScreenReaderText, read_text};
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::title_bar::TitleBarElement;
use crate::components::tooltip::WithTooltip;
use crate::git_state::{GitBadge, GitBadgeForm, status_summary};
use crate::icons::Icon;
use crate::metrics::{
    HAIRLINE_THICKNESS, HEADER_HEIGHT, INLINE_STATE_DOT_DIAMETER, Metrics, PANEL_SIDE_INSET,
    STATE_DOT_DIAMETER, TEXT_LINE_HEIGHT,
};
use crate::sidebar::{
    BranchNameForm, Sidebar, branch_name_form, branch_name_text, git_counts, git_counts_width,
};
use crate::spoken::{self, SpokenCard};
use crate::tabs::{dot_color_key, dot_kind};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::change;

const HEADER_GAP: f32 = 8.0;
const COLUMN_CORNER_RADIUS: f32 = 8.0;
const COLUMN_PADDING: f32 = 8.0;
const COLUMN_GAP: f32 = 8.0;
const COLUMN_HEADER_GAP: f32 = 7.0;
const COLUMN_HEADER_SIDE_PADDING: f32 = 2.0;
const COLUMN_HEADER_BOTTOM_PADDING: f32 = 6.0;
const CARD_CORNER_RADIUS: f32 = 6.0;
const CARD_SIDE_PADDING: f32 = 9.0;
const CARD_END_PADDING: f32 = 8.0;
const CARD_LINE_GAP: f32 = 5.0;
const CARD_ITEM_GAP: f32 = 4.0;
const CARD_SPACER_MINIMUM: f32 = 6.0;
const CARD_HOVERED_BORDER: f32 = 1.5;
const MESSAGE_LINES: usize = 3;
const MESSAGE_LEFT_PADDING: f32 = 6.0;
const MESSAGE_PADDING: f32 = 4.0;
const MESSAGE_CORNER_RADIUS: f32 = 4.0;
const MESSAGE_BAR_WIDTH: f32 = 2.0;
const EMPTY_HINT_SIDE_PADDING: f32 = 14.0;
const EMPTY_HINT_END_PADDING: f32 = 8.0;

pub(crate) struct AgentBoardView {
    board: AgentBoard,
    /// Whose worktree menu a card's ends in.
    sidebar: Entity<Sidebar>,
    shows_all_terminals: bool,
    width: f32,
    focus_handle: FocusHandle,
    menu: Option<CardMenu>,
    /// Runs only while the board is shown.
    clock: Option<Task<()>>,
    _cover_changes: Subscription,
}

/// A card's context menu, open where it was asked for.
#[derive(Clone, Copy, PartialEq)]
struct CardMenu {
    pane: SessionId,
    position: Point<Pixels>,
}

pub(crate) enum AgentBoardEvent {
    ShowPane(SessionId),
    ClearPaneState(SessionId),
}

/// What a card's menu offers of its pane, as Swift's did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardMenuEntry {
    GoToTerminal,
    ClearStatus,
}

fn card_menu_entries(state: Option<SessionState>) -> Vec<CardMenuEntry> {
    let mut entries = vec![CardMenuEntry::GoToTerminal];
    if state.is_some() {
        entries.push(CardMenuEntry::ClearStatus);
    }
    entries
}

impl EventEmitter<AgentBoardEvent> for AgentBoardView {}

/// What every column and card is drawn with.
#[derive(Clone, Copy)]
struct BoardLook<'a> {
    now: Instant,
    theme: &'a Theme,
    metrics: Metrics,
    width_of: TextWidth<'a>,
    is_screen_reader_on: bool,
}

impl AgentBoardView {
    pub(crate) fn new(
        sidebar: Entity<Sidebar>,
        cx: &mut Context<AgentBoardView>,
    ) -> AgentBoardView {
        let cover_changes = cx.observe_global::<BoardCover>(AgentBoardView::follow_cover);
        let mut board = AgentBoardView {
            board: AgentBoard::new(Vec::new(), false),
            sidebar,
            shows_all_terminals: false,
            width: f32::INFINITY,
            focus_handle: cx.focus_handle(),
            menu: None,
            clock: None,
            _cover_changes: cover_changes,
        };
        board.follow_cover(cx);
        board
    }

    fn follow_cover(&mut self, cx: &mut Context<AgentBoardView>) {
        let is_shown = is_board_shown(cx);
        if is_shown != self.clock.is_some() {
            self.clock = is_shown.then(|| redraw_every(ELAPSED_TICK, cx));
        }
    }

    pub(crate) fn set_board(&mut self, board: AgentBoard, shows_all_terminals: bool) {
        self.board = board;
        self.shows_all_terminals = shows_all_terminals;
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn header(&self, theme: &Theme, metrics: Metrics, cx: &Context<AgentBoardView>) -> AnyElement {
        let color = |key| theme.interface_color(key, InterfaceSection::Header);
        let toggle = knob_toggle(
            "show-all-terminals",
            t!("board-show-all-terminals"),
            self.shows_all_terminals,
            metrics.caption(),
            KnobToggleColors {
                label: color(InterfaceColorKey::TextSecondary),
                track_on: color(InterfaceColorKey::Accent),
                track_off: color(InterfaceColorKey::Fill),
                knob: color(InterfaceColorKey::Knob),
            },
        )
        .keeps_clicks_from_title_bar()
        .debug_selector(|| "show-all-terminals".to_owned())
        .with_tooltip(t!("board-show-all-terminals-info"))
        .on_click(cx.listener(|board, _, _, cx| {
            let shows = !board.shows_all_terminals;
            change(cx, |store| store.set_shows_all_terminals(shows));
        }));
        div()
            .id("agents-dashboard-header")
            .acts_as_title_bar()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(HEADER_GAP))
            .h(px(HEADER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .bg(color(InterfaceColorKey::Background))
            .child(
                read_text("title", t!("label-agents-dashboard"))
                    .flex_none()
                    .text_size(px(metrics.body_size()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text)),
            )
            .child(
                read_text("summary", self.board.summary())
                    .min_w_0()
                    .truncate()
                    .text_size(px(metrics.caption()))
                    .text_color(color(InterfaceColorKey::TextTertiary)),
            )
            .child(div().flex_1().min_w(px(HEADER_GAP)))
            .child(toggle)
            .into_any_element()
    }

    fn column(
        &self,
        column: &BoardColumn,
        width: f32,
        look: BoardLook<'_>,
        cx: &Context<AgentBoardView>,
    ) -> AnyElement {
        let BoardLook { theme, metrics, .. } = look;
        let color = |key| theme.interface_color(key, InterfaceSection::AgentsColumn);
        let dot_diameter = STATE_DOT_DIAMETER * theme.state_dot_scale();
        let dot = match column.lane.header_state() {
            Some(state) => state_dot(
                header_dot_kind(state, column.animates_header()),
                theme.interface_color(dot_color_key(state), InterfaceSection::States),
                dot_diameter,
            ),
            None => state_dot(
                StateDotKind::Ring,
                color(InterfaceColorKey::TextTertiary),
                dot_diameter,
            ),
        };
        let (title, count) = (column.lane.title(), column.cards.len());
        let header = div()
            .id(("board-column-header", column.lane as usize))
            .reads_as(t!("board-lane-count", lane = title.as_str(), count = count))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(COLUMN_HEADER_GAP))
            .px(px(COLUMN_HEADER_SIDE_PADDING))
            .pb(px(COLUMN_HEADER_BOTTOM_PADDING))
            .border_b(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .text_size(px(metrics.badge()))
            .child(dot)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(title)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(SharedString::from(count.to_string())),
            );
        let cards = column.cards.iter().map(|card| {
            let branch = card_branch(card, card_line_width(width), look);
            self.card(card, branch, look, cx)
                .when(look.is_screen_reader_on, |drawn| {
                    drawn.aria_label(spoken_card(card, look.now, cx))
                })
        });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(COLUMN_GAP))
            .w(px(width))
            .h_full()
            .line_height(relative(TEXT_LINE_HEIGHT))
            .p(px(COLUMN_PADDING))
            .rounded(px(COLUMN_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Background))
            .child(header)
            .child(
                div()
                    .id(SharedString::from(format!(
                        "board-column-{}",
                        column.lane.word()
                    )))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(COLUMN_GAP))
                    .children(cards),
            )
            .into_any_element()
    }

    fn card(
        &self,
        card: &BoardCard,
        branch: BranchNameForm,
        look: BoardLook<'_>,
        cx: &Context<AgentBoardView>,
    ) -> Stateful<Div> {
        let BoardLook { theme, metrics, .. } = look;
        let color = |key| theme.interface_color(key, InterfaceSection::AgentsCard);
        let state_color = card
            .state
            .map_or(color(InterfaceColorKey::TextTertiary), |state| {
                theme.interface_color(dot_color_key(state), InterfaceSection::States)
            });
        let pane = card.pane;
        let location = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CARD_ITEM_GAP))
            .text_size(px(metrics.badge()))
            .when_some(card.dot_state(), |line, state| {
                line.child(state_dot(
                    dot_kind(state),
                    state_color,
                    INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale(),
                ))
            })
            .child(pane_mark(
                PaneMark::of(card.agent.as_deref(), card.is_action),
                metrics.card_pane_glyph_size(),
                color(InterfaceColorKey::TextSecondary),
                theme,
            ))
            .child(breadcrumb(card, branch, theme, metrics))
            .when_some(
                card.status
                    .as_ref()
                    .and_then(|status| GitBadge::of(status, GitBadgeForm::Full)),
                |line, badge| {
                    line.child(div().flex_1().min_w(px(CARD_SPACER_MINIMUM)))
                        .child(git_counts(
                            badge,
                            color(InterfaceColorKey::TextTertiary),
                            theme,
                            metrics,
                        ))
                },
            );
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CARD_ITEM_GAP))
            .when_some(card.number, |line, number| {
                line.child(position_badge(
                    number,
                    color(InterfaceColorKey::TextTertiary),
                    metrics,
                ))
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(metrics.secondary()))
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(card.title.clone())),
            )
            .child(div().flex_1().min_w(px(CARD_SPACER_MINIMUM)))
            .children(worker_chip(
                SharedString::from(format!("card-workers-{}", pane.uuid())),
                pane,
                &card.workers,
                cx,
            ))
            .when_some(
                short_elapsed_since(card.since, look.now),
                |line, elapsed| {
                    line.child(
                        div()
                            .flex_none()
                            .font_family(MONOSPACED_FAMILY)
                            .text_size(px(metrics.badge()))
                            .text_color(color(InterfaceColorKey::TextTertiary))
                            .child(SharedString::from(elapsed)),
                    )
                },
            );
        let message = card.shown_message().map(|message| {
            div()
                .flex()
                .flex_row()
                .rounded(px(MESSAGE_CORNER_RADIUS))
                .bg(color(InterfaceColorKey::Fill))
                .border_l(px(MESSAGE_BAR_WIDTH))
                .border_color(color(InterfaceColorKey::Border))
                .pl(px(MESSAGE_LEFT_PADDING))
                .pr(px(MESSAGE_PADDING))
                .py(px(MESSAGE_PADDING))
                .text_size(px(metrics.badge()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(
                    div()
                        .min_w_0()
                        .line_clamp(MESSAGE_LINES)
                        .child(SharedString::from(message)),
                )
        });
        div()
            .id(SharedString::from(format!("board-card-{}", pane.uuid())))
            .role(Role::Button)
            .flex()
            .flex_col()
            .gap(px(CARD_LINE_GAP))
            .px(px(CARD_SIDE_PADDING))
            .py(px(CARD_END_PADDING))
            .rounded(px(CARD_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Background))
            .border(px(1.0))
            .border_color(color(InterfaceColorKey::Border))
            .hover(move |card| {
                card.border(px(CARD_HOVERED_BORDER))
                    .border_color(state_color)
            })
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(AgentBoardEvent::ShowPane(pane))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |board, event: &MouseDownEvent, _, cx| {
                    board.menu = Some(CardMenu {
                        pane,
                        position: event.position,
                    });
                    cx.notify();
                }),
            )
            .child(location)
            .child(title)
            .children(message)
    }

    fn menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<AgentBoardView>,
    ) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        Some(context_menu(
            MenuPlacement::At(menu.position),
            self.menu_items(*menu, cx)?,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismissing(*menu, |board: &mut AgentBoardView| &mut board.menu, cx),
        ))
    }

    /// What acts on the pane, then its worktree's menu under the worktree's
    /// name, as both halves may carry a Clear Status.
    fn menu_items(
        &self,
        menu: CardMenu,
        cx: &Context<AgentBoardView>,
    ) -> Option<Vec<ContextMenuItem>> {
        let pane = menu.pane;
        let mut cards = self.board.columns.iter().flat_map(|column| &column.cards);
        let card = cards.find(|card| card.pane == pane)?;
        let mut items: Vec<ContextMenuItem> = card_menu_entries(card.state)
            .into_iter()
            .map(|entry| {
                let label = match entry {
                    CardMenuEntry::GoToTerminal => t!("card-go-to-terminal"),
                    CardMenuEntry::ClearStatus => t!("action-clear-status"),
                };
                ContextMenuItem::new(
                    label,
                    cx.listener(move |board, _, _, cx| {
                        board.menu = None;
                        cx.emit(match entry {
                            CardMenuEntry::GoToTerminal => AgentBoardEvent::ShowPane(pane),
                            CardMenuEntry::ClearStatus => AgentBoardEvent::ClearPaneState(pane),
                        });
                        cx.notify();
                    }),
                )
            })
            .collect();
        let of_worktree =
            self.sidebar
                .read(cx)
                .worktree_menu_items(&self.sidebar, &card.worktree, cx);
        if let Some(of_worktree) = of_worktree {
            let close: MenuClose = Rc::new(dismissing(
                menu,
                |board: &mut AgentBoardView| &mut board.menu,
                cx,
            ));
            items.push(ContextMenuItem::Separator);
            items.push(ContextMenuItem::Heading(card.worktree_name.clone().into()));
            items.extend(of_worktree.into_iter().map(|it| it.closing(close.clone())));
        }
        Some(items)
    }
}

fn spoken_card(card: &BoardCard, now: Instant, cx: &App) -> String {
    let program_name = match card.agent.as_deref() {
        Some(agent) => agent_display_name(agent),
        None => shell_name_in(&card.worktree, cx).unwrap_or_default(),
    };
    let status = card.status.as_ref();
    spoken::board_card(SpokenCard {
        state: card.state,
        project_name: &card.project_name,
        worktree_name: &card.worktree_name,
        git_summary: status
            .filter(|status| !status.is_clean_and_in_sync())
            .map(status_summary),
        title: &card.title,
        mark: PaneMark::of(card.agent.as_deref(), card.is_action),
        program_name,
        position: card.number.map(|number| (number, card.pane_count)),
        workers: (!card.workers.is_empty()).then(|| worker_count_text(&card.workers)),
        elapsed: short_elapsed_since(card.since, now),
        message: card.shown_message(),
    })
}

/// A column with no card has nothing under way, so its orbit holds still.
fn header_dot_kind(state: SessionState, is_animated: bool) -> StateDotKind {
    match dot_kind(state) {
        StateDotKind::OrbitingArc if !is_animated => StateDotKind::StillArc,
        kind => kind,
    }
}

/// What a card in a column of `column_width` gives its location line.
fn card_line_width(column_width: f32) -> f32 {
    column_width - 2.0 * (COLUMN_PADDING + CARD_SIDE_PADDING + CARD_HOVERED_BORDER)
}

/// What the location line leaves its branch: `beside` are the items before
/// it, and the counts sit after a spacer, a gap between each item.
fn location_branch_room(line_width: f32, beside: &[f32], counts_width: Option<f32>) -> f32 {
    let after = counts_width.map_or(0.0, |counts| CARD_SPACER_MINIMUM + counts);
    let items = beside.len() + 1 + if counts_width.is_some() { 2 } else { 0 };
    let gaps = items.saturating_sub(1) as f32 * CARD_ITEM_GAP;
    line_width - beside.iter().sum::<f32>() - after - gaps
}

/// The widest form of the card's branch its line fits, `…/leaf` before the
/// leaf alone, as the sidebar's row gives it up; a custom name is whole.
fn card_branch(card: &BoardCard, line_width: f32, look: BoardLook<'_>) -> BranchNameForm {
    let BoardLook {
        theme,
        metrics,
        width_of,
        ..
    } = look;
    if card.has_custom_name {
        return BranchNameForm::Leaf {
            leaf: card.worktree_name.clone(),
        };
    }
    let mut beside = Vec::new();
    if card.dot_state().is_some() {
        beside.push(INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale());
    }
    beside.push(metrics.card_pane_glyph_size());
    beside.push(width_of(
        &card.project_name,
        TextFace::Interface(FontWeight::NORMAL),
        metrics.badge(),
    ));
    beside.push(metrics.card_breadcrumb_chevron_size());
    let counts = card
        .status
        .as_ref()
        .and_then(|status| GitBadge::of(status, GitBadgeForm::Full))
        .map(|badge| git_counts_width(&badge, metrics, width_of));
    let room = location_branch_room(line_width, &beside, counts);
    let name_width = |text: &str| width_of(text, TextFace::Monospaced, metrics.badge());
    branch_name_form(&card.worktree_name, room, &name_width)
}

/// Project › worktree, the worktree's leaf after a `/` brought out.
fn breadcrumb(
    card: &BoardCard,
    branch: BranchNameForm,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::AgentsCard);
    let chevron = metrics.card_breadcrumb_chevron_size();
    let name = if card.has_custom_name {
        div()
            .min_w_0()
            .truncate()
            .font_family(MONOSPACED_FAMILY)
            .text_color(color(InterfaceColorKey::Highlight))
            .child(SharedString::from(branch.into_drawn().1))
            .into_any_element()
    } else {
        branch_name_text(
            branch,
            color(InterfaceColorKey::TextTertiary),
            color(InterfaceColorKey::Highlight),
        )
        .id("card-branch")
        .with_tooltip(card.worktree_name.clone())
        .into_any_element()
    };
    div()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(CARD_ITEM_GAP))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(card.project_name.clone())),
        )
        .child(
            svg()
                .flex_none()
                .path(Icon::ChevronRight.path())
                .size(px(chevron))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(name)
        .into_any_element()
}

impl Focusable for AgentBoardView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AgentBoardView {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<AgentBoardView>,
    ) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let cx: &Context<AgentBoardView> = cx;
        let panel = |key| theme.interface_color(key, InterfaceSection::AgentsPanel);
        let count = self.board.columns.len();
        let (gap, padding) = (metrics.board_gap(), metrics.board_padding());
        let layout = BoardLayout::new(
            columns_room(self.width, count, gap, padding),
            count,
            metrics.board_column_min_width(),
        );
        let look = BoardLook {
            now: Instant::now(),
            theme,
            metrics,
            width_of: &width_of,
            is_screen_reader_on: window.is_a11y_active(),
        };
        let columns = self
            .board
            .columns
            .iter()
            .map(|column| self.column(column, layout.column_width, look, cx));
        let row = div()
            .id("board-columns")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .gap(px(gap))
            .p(px(padding))
            .when(layout.scrolls, |row| row.overflow_x_scroll())
            .children(columns);
        let hint = self.board.is_empty().then(|| {
            read_text("board-empty-hint", t!("board-empty-hint"))
                .flex_none()
                .px(px(EMPTY_HINT_SIDE_PADDING))
                .py(px(EMPTY_HINT_END_PADDING))
                .border_t(px(HAIRLINE_THICKNESS))
                .border_color(panel(InterfaceColorKey::Border))
                .text_size(px(metrics.caption()))
                .text_color(panel(InterfaceColorKey::TextTertiary))
        });
        div()
            .track_focus(&self.focus_handle)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(panel(InterfaceColorKey::Background))
            .child(self.header(theme, metrics, cx))
            .child(row)
            .children(hint)
            .children(self.menu(theme, metrics, cx))
    }
}

#[cfg(test)]
impl AgentBoardView {
    pub(crate) fn board_for_test(&self) -> &AgentBoard {
        &self.board
    }

    pub(crate) fn open_menu_for_test(&mut self, pane: SessionId, cx: &mut Context<AgentBoardView>) {
        let position = Point::default();
        self.menu = Some(CardMenu { pane, position });
        cx.notify();
    }

    pub(crate) fn menu_items_for_test(
        &self,
        cx: &Context<AgentBoardView>,
    ) -> Option<Vec<ContextMenuItem>> {
        self.menu_items(self.menu?, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_branch_gets_the_line_less_what_sits_beside_it_and_a_gap_between_each() {
        assert_eq!(
            location_branch_room(200.0, &[10.0, 40.0], None),
            200.0 - 50.0 - 8.0
        );
        assert_eq!(
            location_branch_room(200.0, &[10.0, 40.0], Some(30.0)),
            200.0 - 50.0 - 30.0 - CARD_SPACER_MINIMUM - 16.0
        );
    }

    #[test]
    fn a_cards_menu_offers_clear_status_only_while_its_pane_has_one() {
        use CardMenuEntry::*;
        assert_eq!(card_menu_entries(None), [GoToTerminal]);
        assert_eq!(
            card_menu_entries(Some(SessionState::Failed)),
            [GoToTerminal, ClearStatus]
        );
    }

    #[test]
    fn an_empty_working_column_holds_its_orbit_still_and_a_busy_one_turns_it() {
        assert_eq!(
            header_dot_kind(SessionState::Running, false),
            StateDotKind::StillArc
        );
        assert_eq!(
            header_dot_kind(SessionState::Running, true),
            StateDotKind::OrbitingArc
        );
        assert_eq!(
            header_dot_kind(SessionState::Waiting, false),
            StateDotKind::RingAroundDot
        );
    }
}
