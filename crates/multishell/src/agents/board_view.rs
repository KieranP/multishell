//! The Agents Dashboard as drawn: its header, a column per lane, and a card
//! per pane. What goes where is `AgentBoard`'s; this only draws it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Point, Render, Role, ScrollHandle,
    SharedString, Stateful, Subscription, Task, Window, div, prelude::*, px,
};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::SessionState;
use multishell_ui::appearance::{Appearance, MONOSPACED_FAMILY};
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuClose, MenuPlacement, context_menu, dismissing,
};
use multishell_ui::components::cover_header::cover_header;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::knob_toggle::{KnobToggleColors, knob_toggle};
use multishell_ui::components::screen_reader::{ScreenReaderText, read_text};
use multishell_ui::components::scroll_bar::{
    SidewaysView, lone_sideways_scroll_bar, under_scroll_bar,
};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::state_dot::{StateDotKind, state_dot};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::metrics::{
    COLUMN_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics, STATE_DOT_DIAMETER,
};
use multishell_ui::periodic_redraw::redraw_every;
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::{TextWidth, line_width_in, tabular_digits};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::activity::is_board_shown;
use super::board::{AgentBoard, BoardCard, BoardColumn};
use super::board_layout::{BoardLayout, columns_room};
use super::card_location::{ITEM_GAP, SPACER_MINIMUM, location_line};
use super::cards::shell_name_in;
use super::elapsed::{ELAPSED_TICK, short_elapsed_since};
use super::mark::PaneMark;
use super::pane_position::position_badge;
use super::worker_chip::worker_chip;
use super::workers::worker_count_text;
use crate::agent_launch::agent_display_name;
use crate::detail_cover::ShownCover;
use crate::git_state::status_summary;
use crate::sidebar::Sidebar;
use crate::spoken::{self, SpokenCard};
use crate::tabs::{dot_color_key, dot_kind};
use crate::words::t;
use crate::workspace_state::change;

const COLUMN_PADDING: f32 = 8.0;
const COLUMN_GAP: f32 = 8.0;
const COLUMN_HEADER_GAP: f32 = 7.0;
/// Kept free before a column's count, beside the header's gaps.
const COLUMN_COUNT_CLEARANCE: f32 = 4.0;
const COLUMN_HEADER_SIDE_PADDING: f32 = 2.0;
const COLUMN_HEADER_BOTTOM_PADDING: f32 = 6.0;
const CARD_CORNER_RADIUS: f32 = 6.0;
const CARD_SIDE_PADDING: f32 = 9.0;
const CARD_END_PADDING: f32 = 8.0;
const CARD_LINE_GAP: f32 = 5.0;
const CARD_BORDER: f32 = 1.0;
const CARD_HOVERED_BORDER: f32 = 1.5;
const MESSAGE_LINES: usize = 3;
const MESSAGE_LEFT_PADDING: f32 = 6.0;
const MESSAGE_PADDING: f32 = 4.0;
const MESSAGE_CORNER_RADIUS: f32 = 4.0;
const MESSAGE_BAR_WIDTH: f32 = 2.0;
const EMPTY_HINT_SIDE_PADDING: f32 = 14.0;
const EMPTY_HINT_END_PADDING: f32 = 8.0;
const SCROLL_BAR: &str = "agents-dashboard-scroll-bar";

pub(crate) struct AgentBoardView {
    board: AgentBoard,
    /// Whose worktree menu a card's ends in.
    sidebar: Entity<Sidebar>,
    shows_all_terminals: bool,
    width: f32,
    columns_scroll: ScrollHandle,
    focus_handle: FocusHandle,
    menu: Option<CardMenu>,
    /// Runs only while the board is shown.
    clock: Option<Task<()>>,
    _cover_changes: Subscription,
}

/// A card's context menu, open where it was asked for.
#[derive(Clone, Copy, PartialEq)]
struct CardMenu {
    pane: PaneId,
    position: Point<Pixels>,
}

pub(crate) enum AgentBoardEvent {
    ShowPane(PaneId),
    ClearPaneState(PaneId),
}

/// What a card's menu offers of its pane.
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
pub(super) struct BoardLook<'a> {
    now: ContinuousInstant,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
    pub(super) width_of: TextWidth<'a>,
    is_screen_reader_on: bool,
}

impl AgentBoardView {
    pub(crate) fn new(
        sidebar: Entity<Sidebar>,
        cx: &mut Context<AgentBoardView>,
    ) -> AgentBoardView {
        let cover_changes = cx.observe_global::<ShownCover>(AgentBoardView::follow_cover);
        let mut board = AgentBoardView {
            board: AgentBoard::new(Vec::new(), false),
            sidebar,
            shows_all_terminals: false,
            width: f32::INFINITY,
            columns_scroll: ScrollHandle::new(),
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
        if !is_shown {
            self.menu = None;
        }
    }

    pub(crate) fn set_board(&mut self, board: AgentBoard, shows_all_terminals: bool) {
        self.board = board;
        self.shows_all_terminals = shows_all_terminals;
        if self
            .menu
            .is_some_and(|menu| self.card_of(menu.pane).is_none())
        {
            self.menu = None;
        }
    }

    fn card_of(&self, pane: PaneId) -> Option<&BoardCard> {
        let mut cards = self.board.columns.iter().flat_map(|column| &column.cards);
        cards.find(|card| card.pane == pane)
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
            color(InterfaceColorKey::TextSecondary),
            KnobToggleColors {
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
        cover_header(
            "agents-dashboard-header",
            t!("label-agents-dashboard"),
            self.board.summary(),
            color(InterfaceColorKey::TextTertiary),
            theme,
            metrics,
        )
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
            .sized_text(metrics.badge())
            .child(dot)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(title)),
            )
            .child(spacer(COLUMN_COUNT_CLEARANCE))
            .child(
                div()
                    .flex_none()
                    .font_features(tabular_digits())
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(SharedString::from(count.to_string())),
            );
        let cards = column.cards.iter().map(|card| {
            self.card(card, card_line_width(width), look, cx)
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
                    .restrict_scroll_to_axis()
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
        line_width: f32,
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
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ITEM_GAP))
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
                    .sized_text(metrics.secondary())
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(card.title.clone())),
            )
            .child(spacer(SPACER_MINIMUM))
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
                            .sized_text(metrics.badge())
                            .text_color(color(InterfaceColorKey::TextTertiary))
                            .child(SharedString::from(elapsed)),
                    )
                },
            );
        let message = card.shown_message().map(|message| {
            div()
                .flex()
                .flex_row()
                .relative()
                .rounded(px(MESSAGE_CORNER_RADIUS))
                .bg(color(InterfaceColorKey::Fill))
                .pl(px(MESSAGE_LEFT_PADDING))
                .pr(px(MESSAGE_PADDING))
                .py(px(MESSAGE_PADDING))
                .sized_text(metrics.badge())
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(MESSAGE_BAR_WIDTH))
                        .bg(color(InterfaceColorKey::Border)),
                )
                .child(
                    div()
                        .min_w_0()
                        .line_clamp(MESSAGE_LINES)
                        .child(SharedString::from(message)),
                )
        });
        let id = SharedString::from(format!("board-card-{}", pane.uuid()));
        // Drawn over the card, so neither width of it takes room from the lines.
        let border = div()
            .absolute()
            .inset_0()
            .rounded(px(CARD_CORNER_RADIUS))
            .border(px(CARD_BORDER))
            .border_color(color(InterfaceColorKey::Border))
            .group_hover(id.clone(), move |border| {
                border
                    .border(px(CARD_HOVERED_BORDER))
                    .border_color(state_color)
            });
        div()
            .id(id.clone())
            .group(id)
            .relative()
            .debug_selector(|| "board-card".to_owned())
            .role(Role::Button)
            .flex()
            .flex_col()
            .gap(px(CARD_LINE_GAP))
            .px(px(CARD_SIDE_PADDING))
            .py(px(CARD_END_PADDING))
            .rounded(px(CARD_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Background))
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
            .child(location_line(card, line_width, look))
            .child(title)
            .children(message)
            .child(border)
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
        let card = self.card_of(pane)?;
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

fn spoken_card(card: &BoardCard, now: ContinuousInstant, cx: &App) -> String {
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

/// What a card in a column of `column_width` gives each of its lines.
fn card_line_width(column_width: f32) -> f32 {
    column_width - 2.0 * (COLUMN_PADDING + CARD_SIDE_PADDING)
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
        let ui_font_family = appearance.ui_font_family.clone();
        let panel = |key| theme.interface_color(key, InterfaceSection::AgentsPanel);
        let count = self.board.columns.len();
        let (gap, padding) = (board_gap(metrics), board_padding(metrics));
        let layout = BoardLayout::new(
            columns_room(self.width, count, gap, padding),
            count,
            board_column_min_width(metrics),
        );
        let bar = layout.scrolls.then(|| {
            lone_sideways_scroll_bar(
                SCROLL_BAR,
                SidewaysView(self.columns_scroll.clone()),
                panel(InterfaceColorKey::TextTertiary),
                window,
                cx,
            )
        });
        let width_of = line_width_in(window, ui_font_family);
        let cx: &Context<AgentBoardView> = cx;
        let look = BoardLook {
            now: ContinuousInstant::now(),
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
            .when(layout.scrolls, |row| {
                row.overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.columns_scroll)
            })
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
            .moves_tab_on()
            .takes_keyboard_as_controls_are_pressed(&self.focus_handle)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(panel(InterfaceColorKey::Background))
            .child(self.header(theme, metrics, cx))
            .child(under_scroll_bar(row, bar))
            .children(hint)
            .children(self.menu(theme, metrics, cx))
    }
}

#[cfg(test)]
impl AgentBoardView {
    pub(crate) fn board_for_test(&self) -> &AgentBoard {
        &self.board
    }

    pub(crate) fn open_menu_for_test(&mut self, pane: PaneId, cx: &mut Context<AgentBoardView>) {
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

/// The least a board column is drawn at; past it the board scrolls.
fn board_column_min_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 16.0).round()
}

/// Between two board columns.
fn board_gap(metrics: Metrics) -> f32 {
    (metrics.body_size() * 0.8).round()
}

fn board_padding(metrics: Metrics) -> f32 {
    (metrics.body_size() * 0.9).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_font_draws_board_columns_at_least_208_points_wide() {
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        assert_eq!(board_column_min_width(metrics), 208.0);
        assert_eq!(board_gap(metrics), 10.0);
        assert_eq!(board_padding(metrics), 12.0);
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
