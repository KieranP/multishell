//! What the All changes tab draws: its bar, then each changed file in a box
//! of its own, folded to its changes. See docs/design/files/all-changes-tab.md.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Axis, Bounds, Context, Div, Entity, Font, FontWeight, Hsla, IntoElement,
    MouseButton, Pixels, Render, Role, ScrollEvent, SharedString, Window, canvas, div, list,
    prelude::*, px, svg,
};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{ContextMenuItem, dismissing};
use multishell_ui::components::empty_page::{empty_page, name_in_title};
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_menu_button};
use multishell_ui::components::keyboard_control::{KeyboardControl, KeyboardView};
use multishell_ui::components::progress_spinner::{SMALL_SPINNER_SIDE, named_progress_spinner};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::scroll_bar::{MeasuredList, ScrollExtent, Scrollable, scroll_bar};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::tab_stepping::moving_on_from;
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::all_changes::empty_reason::{EmptyReason, EmptyTab};
use super::all_changes::file_box::{BOX_BOTTOM_HEIGHT, BOX_GAP, BOX_MARGIN, box_bottom, boxed};
use super::all_changes::file_header::{HEADER_HEIGHT, file_header};
use super::all_changes::{AllChangesTab, ChangedFile, Content, Item, StickyHeader};
use super::bar_menu::open_menu;
use super::bar_parts::{
    SPACER_WIDTH, bar_line_counts, change_scope_segments, empty_bar, layout_segments,
    layout_switch, offers_change_scope, scope_switch, step_buttons,
};
use super::diff::diff_rows::LineCounts;
use super::diff::text_selection::SelectedColumn;
use super::diff_view::{Column, RowColors, RowsLook, row, row_height, step_announcement};
use super::drag_selecting::{DragSelecting, follow_drags};
use super::notice::{NoticeAction, all_changes_button};
use super::sideways_scroll::{ColumnsLook, MeasuredColumns};
use super::{KEY_CONTEXT, file_font};
use crate::files_panel::changes_listing_order;
use crate::find::{HasFindBar, find_overlay, hears_find_actions};
use crate::git_state;
use crate::hosts::is_on_this_machine;
use crate::review_comments::pending_counts;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::display_name;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

/// The box that draws the fold's glyph as tall as SF Symbols' at a size, over that size.
const FOLD_GLYPH_SCALE: f32 = 1.2;
const FOLD_BAND_OPACITY: f32 = 0.1;
const FOLD_LINES_GAP: f32 = 10.0;
const FOLD_TRAILING_INSET: f32 = 10.0;
const NOTICE_BUTTON_GAP: f32 = 12.0;
const NOTICE_SIDE_INSET: f32 = 14.0;
const SHOW_BRANCH_TOP_GAP: f32 = 4.0;

/// Where a file's rows lie across the list: their left edge and width.
pub(super) fn rows_across(list: Bounds<Pixels>) -> (f32, f32) {
    let left = f32::from(list.left()) + BOX_MARGIN;
    let width = f32::from(list.size.width) - 2.0 * BOX_MARGIN;
    (left, width.max(0.0))
}
const ROWS_IN_A_CARDS_ESTIMATE: f32 = 6.0;
pub(super) const SHOW_BRANCH_SELECTOR: &str = "all-changes-show-branch";
pub(super) const STICKY_HEADER_SELECTOR: &str = "all-changes-sticky-header";

fn fold_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 2.0).round()
}

fn notice_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 3.0).round()
}

/// How tall an item is drawn. Cards are estimated, their text's length deciding.
pub(super) fn item_height(item: &Item, row_height: f32, metrics: Metrics) -> f32 {
    match item {
        Item::TopGap => BOX_GAP,
        Item::Header { .. } => HEADER_HEIGHT,
        Item::Row { .. } => row_height,
        Item::Cards { .. } => ROWS_IN_A_CARDS_ESTIMATE * row_height,
        Item::Fold { .. } => fold_height(metrics),
        Item::Notice { .. } => notice_height(metrics),
        Item::Bottom { .. } => BOX_BOTTOM_HEIGHT,
    }
}

/// The colours one render draws its items in.
#[derive(Clone, Copy)]
pub(super) struct ItemColors {
    pub(super) border: Hsla,
    pub(super) header: Hsla,
    pub(super) text: Hsla,
    pub(super) text_secondary: Hsla,
    pub(super) text_tertiary: Hsla,
    pub(super) chip: Hsla,
    fold: Hsla,
    fold_text: Hsla,
    pub(super) background: Hsla,
}

impl ItemColors {
    fn of(theme: &Theme) -> ItemColors {
        let file_tab = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let waiting = theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States);
        ItemColors {
            border: file_tab(InterfaceColorKey::Border),
            header: file_tab(InterfaceColorKey::Fill),
            text: file_tab(InterfaceColorKey::Text),
            text_secondary: file_tab(InterfaceColorKey::TextSecondary),
            text_tertiary: file_tab(InterfaceColorKey::TextTertiary),
            chip: theme.chip_on_fill(InterfaceSection::FileTab),
            fold: waiting.opacity(FOLD_BAND_OPACITY),
            fold_text: waiting,
            background: file_tab(InterfaceColorKey::Background),
        }
    }
}

/// What every item of one render reads.
pub(super) struct ItemsLook {
    pub(super) theme: &'static Theme,
    worktree: WorktreeId,
    is_on_this_machine: bool,
    /// Each file's comments to send.
    pub(super) pending_comments: HashMap<String, usize>,
    pub(super) colors: ItemColors,
    rows: RowsLook,
    pub(super) metrics: Metrics,
    columns: Arc<Vec<Vec<Column>>>,
    stepped_box: Option<(usize, std::ops::Range<usize>)>,
    /// Each file's, as its header shows them.
    pub(super) line_counts: Vec<Option<(usize, usize)>>,
}

impl AllChangesTab {
    /// Each file's columns, built again only where its rows, the layout or
    /// the font moved.
    fn columns(&mut self, font: &Font, font_size: f32, window: &Window) -> Arc<Vec<Vec<Column>>> {
        let mut built = Vec::with_capacity(self.files.len());
        for file in &self.files {
            let Content::Rows(rows) = &file.content else {
                built.push(Vec::new());
                continue;
            };
            let path = &file.change.path;
            let look = ColumnsLook {
                font: font.clone(),
                font_size,
                is_split: self.draws_split(rows),
            };
            let kept = self.column_cache.get(path);
            let columns = match kept.filter(|kept| kept.are_of(rows, &look)) {
                Some(kept) => kept.columns.clone(),
                None => {
                    let measured = MeasuredColumns::new(rows, look, window);
                    let columns = measured.columns.clone();
                    self.column_cache.insert(path.clone(), measured);
                    columns
                }
            };
            built.push(columns);
        }
        for (file, columns) in built.iter_mut().enumerate() {
            if let Some((matches, selected)) = self.drawn_matches(file)
                && let Some(searched) = columns.last_mut()
            {
                searched.matches = Some(matches);
                searched.selected_match = selected;
            }
        }
        for (file, columns) in self.files.iter().zip(built.iter_mut()) {
            let is_split = columns.len() > 1;
            for (index, column) in columns.iter_mut().enumerate() {
                let side = SelectedColumn::at(index, is_split);
                column.gutter_mark = self.gutter_mark(&file.change.path, side);
            }
        }
        if let Some((file, selection)) = self.drawn_selection()
            && let Some(column) = built
                .get_mut(file)
                .and_then(|columns| columns.get_mut(selection.column.index()))
        {
            column.selected = Some(selection.range.clone());
        }
        Arc::new(built)
    }

    fn bar(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<AllChangesTab>,
    ) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let (added, removed) = self.counts();
        let counts = LineCounts { added, removed };
        let step_ends = self.step_ends();
        let entity = cx.entity();
        empty_bar(theme, metrics)
            .whitespace_nowrap()
            .child(
                div()
                    .id("all-changes-title")
                    .debug_selector(|| "all-changes-title".to_owned())
                    .reads_as(t!("all-changes-title"))
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(t!("all-changes-title")),
            )
            .when(self.has_listed, |bar| {
                let count = t!("all-changes-file-count", count = self.files.len());
                bar.child(
                    div()
                        .id("all-changes-file-count")
                        .debug_selector(|| "all-changes-file-count".to_owned())
                        .reads_as(count.clone())
                        .min_w_0()
                        .truncate()
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(count),
                )
            })
            .when(!counts.is_empty(), |bar| {
                bar.child(bar_line_counts(counts, false, theme, metrics))
            })
            .child(spacer(SPACER_WIDTH))
            .when(self.has_change_to_step_to(), |bar| {
                bar.child(step_buttons(
                    step_ends,
                    theme,
                    metrics,
                    move |direction, cx| {
                        entity.update(cx, |view, cx| view.step_change(direction, cx));
                    },
                ))
            })
            .when(offers_change_scope(&self.worktree, cx), |bar| {
                bar.child(scope_switch(change_scope_segments(cx), theme, metrics))
            })
            .child(layout_switch(layout_segments(cx), theme, metrics))
            .child(glyph_menu_button(
                "all-changes-actions",
                Icon::EllipsisCircle,
                t!("all-changes-actions"),
                self.bar_menu.is_some(),
                GlyphButtonColors::of(theme, InterfaceSection::FileTab),
                cx.listener(|view, _, _, cx| view.toggle_bar_menu(cx)),
            ))
    }

    fn bar_menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<AllChangesTab>,
    ) -> Option<Div> {
        let open = self.bar_menu?;
        let label = if self.expands_all() {
            t!("all-changes-expand-all")
        } else {
            t!("all-changes-collapse-all")
        };
        let toggle = ContextMenuItem::new(
            label,
            cx.listener(|view, _, _, cx| view.toggle_every_file_collapsed(cx)),
        )
        .disabled(self.files.is_empty());
        let dismiss = dismissing(open, |view: &mut AllChangesTab| &mut view.bar_menu, cx);
        Some(open_menu(vec![toggle], 0, theme, metrics, dismiss))
    }

    /// A spinner while the first list is out, then why there is nothing to show.
    fn empty_body(&self, theme: &Theme, metrics: Metrics, window: &Window, cx: &App) -> AnyElement {
        let workspace = saved_workspace(cx);
        let entry = workspace.and_then(|workspace| workspace.worktree(&self.worktree));
        let base = entry.and_then(|entry| git_state::default_branch_of(&entry.project_id, cx));
        let current = changes_listing_order(&self.worktree, cx);
        let empty = EmptyTab {
            base: base.map(|base| base.short_name.as_str()),
            scope: workspace.map_or(ChangeScope::Modified, |workspace| workspace.change_scope),
            has_failed_read: self.has_failed_read(current.as_ref()),
            lists_only_nested_repositories: self.lists_only_nested_repositories,
            has_listed: self.has_listed,
        };
        let (title, detail) = match empty.reason() {
            EmptyReason::BaseUnreadable { base } => {
                (t!("files-panel-changes-unreadable", base = base), None)
            }
            EmptyReason::OnlyNestedRepositories => (
                t!("all-changes-only-nested-repositories"),
                Some(t!("all-changes-only-nested-repositories-hint")),
            ),
            EmptyReason::NoChangesSince { base } => {
                (t!("files-panel-no-changes-since", base = base), None)
            }
            EmptyReason::NothingUncommitted { base } => {
                let name = workspace.zip(entry);
                let name = name.map(|(workspace, entry)| display_name(workspace, entry));
                let name = name_in_title(&name.unwrap_or_default(), self.width, window, cx);
                (
                    t!("all-changes-no-uncommitted", name = name),
                    base.map(|base| t!("all-changes-branch-hint", base = base)),
                )
            }
            EmptyReason::Reading => return reading_spinner(theme),
        };
        let glyph = Icon::ChangedDocument;
        empty_page(
            glyph,
            title,
            detail,
            InterfaceSection::FileTab,
            theme,
            metrics,
        )
        .size_full()
        .when(empty.offers_branch(), |page| {
            let label = t!("all-changes-show-branch");
            let button = all_changes_button(SHOW_BRANCH_SELECTOR, label, theme, metrics).on_click(
                |_, _, cx| {
                    change(cx, |store| store.set_change_scope(ChangeScope::Branch));
                },
            );
            page.child(div().pt(px(SHOW_BRANCH_TOP_GAP)).child(button))
        })
        .into_any_element()
    }

    /// The files in their boxes, the header held over them, and what a screen
    /// reader hears of the change last stepped to.
    fn files_body(
        &mut self,
        theme: &'static Theme,
        metrics: Metrics,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) -> (AnyElement, Option<Div>, Option<impl IntoElement + use<>>) {
        let (font, size) = file_font(cx);
        let columns = self.columns(&font, size, window);
        let (_, box_width) = rows_across(self.list.viewport_bounds());
        self.show_text_sideways(box_width, window);
        let look = Arc::new(ItemsLook {
            theme,
            worktree: self.worktree.clone(),
            is_on_this_machine: is_on_this_machine(&self.worktree, cx),
            pending_comments: pending_counts(&self.worktree, cx),
            colors: ItemColors::of(theme),
            rows: RowsLook::new(theme, font, size, window),
            metrics,
            columns,
            stepped_box: self.stepped_box(),
            line_counts: self
                .files
                .iter()
                .map(|file| self.line_counts(file))
                .collect(),
        });
        let stepped_line = look
            .stepped_box
            .as_ref()
            .filter(|_| look.rows.is_screen_reader_on)
            .and_then(|(file, rows)| step_announcement(look.columns.get(*file)?, rows.start));
        let entity = cx.entity();
        let drawn_sticky = self.sticky_header(HEADER_HEIGHT);
        let sticky = drawn_sticky
            .and_then(|held| self.sticky_header_element(held, &look, &entity, box_width));
        let items = self.items.clone();
        let laid_out: Rc<Cell<Vec<usize>>> = Rc::default();
        let mut is_note_owed = true;
        let body = list(self.list.clone(), move |index, _, cx| {
            let Some(item) = items.get(index) else {
                return div().into_any_element();
            };
            let mut files = laid_out.take();
            files.push(item.file());
            laid_out.set(files);
            if is_note_owed {
                is_note_owed = false;
                let (laid_out, entity) = (laid_out.clone(), entity.clone());
                // Runs once the frame's layout is done, so it sees every item laid
                // out; a list built again places the held header only after layout.
                cx.defer(move |cx| {
                    let files = laid_out.take();
                    entity.update(cx, |view, cx| {
                        view.note_laid_out(&files, cx);
                        view.settle_place(cx);
                        view.show_revealed_card(cx);
                        if view.sticky_header(HEADER_HEIGHT) != drawn_sticky {
                            cx.notify();
                        }
                    });
                });
            }
            if let Item::Cards { file, after_row } = item {
                let cards = entity.update(cx, |view, cx| {
                    view.cards_under_row(*file, *after_row, &look.rows, cx)
                });
                return boxed(look.colors.border, cards)
                    .on_scroll(wheel_listener(
                        &entity,
                        *file,
                        box_width,
                        look.rows.row_height,
                    ))
                    .into_any_element();
            }
            let view = entity.read(cx);
            let Some(file) = view.files.get(item.file()) else {
                return div().into_any_element();
            };
            let is_collapsed = view.is_collapsed(&file.change.path);
            let shows_split = view.shows_split;
            let offset_x = view.offset_x(item.file(), box_width);
            let element = item_element(
                item,
                file,
                is_collapsed,
                shows_split,
                offset_x,
                &look,
                &entity,
            );
            let pressing = entity.clone();
            let opening_menu = entity.clone();
            div()
                .on_scroll(wheel_listener(
                    &entity,
                    item.file(),
                    box_width,
                    look.rows.row_height,
                ))
                .when(matches!(item, Item::Row { .. }), |row| {
                    row.cursor_text()
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            pressing.update(cx, |view, cx| {
                                view.press_row(index, event, window, cx);
                            });
                        })
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            opening_menu.update(cx, |view, cx| {
                                view.press_for_menu(index, event, window, cx);
                            });
                        })
                })
                .child(element)
                .into_any_element()
        })
        .size_full()
        .into_any_element();
        (body, sticky, stepped_line)
    }

    fn sticky_header_element(
        &self,
        held: StickyHeader,
        look: &ItemsLook,
        entity: &Entity<AllChangesTab>,
        box_width: f32,
    ) -> Option<Div> {
        let file = self.files.get(held.file)?;
        let is_collapsed = self.is_collapsed(&file.change.path);
        let header = file_header(
            held.file,
            file,
            is_collapsed,
            held.takes_clicks(),
            !held.covers_its_own,
            look,
            entity,
        );
        Some(
            div()
                .debug_selector(|| STICKY_HEADER_SELECTOR.to_owned())
                .absolute()
                .top(px(-held.pushed_up))
                .left_0()
                .right_0()
                .when(held.takes_clicks(), |sticky| {
                    sticky.block_mouse_except_scroll()
                })
                .on_scroll(wheel_listener(
                    entity,
                    held.file,
                    box_width,
                    look.rows.row_height,
                ))
                .child(header),
        )
    }
}

fn reading_spinner(theme: &Theme) -> AnyElement {
    let spinner = named_progress_spinner(
        "all-changes-spinner",
        t!("all-changes-reading"),
        theme,
        SMALL_SPINNER_SIDE,
    );
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(spinner)
        .into_any_element()
}

impl Render for AllChangesTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        self.forget_scrolled_gutter();
        let bar = self.bar(theme, metrics, cx);
        let menu = self.bar_menu(theme, metrics, cx);
        let text_menu = self.open_text_menu(theme, metrics, cx);
        let (body, sticky, stepped_line) = if self.files.is_empty() {
            (self.empty_body(theme, metrics, window, cx), None, None)
        } else {
            self.files_body(theme, metrics, window, cx)
        };
        self.take_keyboard_from_undrawn_composer(window, cx);
        let following = cx.entity();
        let drags = canvas(
            |_, _, _| {},
            move |_, _, window, _| follow_drags(&following, window),
        )
        .absolute()
        .size_full();
        let overlay = self
            .find_field()
            .cloned()
            .map(|field| find_overlay(&cx.entity(), field, self.find.shown_count(), cx));
        let bar_over_list = (!self.files.is_empty()).then(|| {
            scroll_bar(
                SCROLL_BAR,
                Axis::Vertical,
                ChangesScroll {
                    view: cx.entity(),
                    rows: MeasuredList {
                        list: self.list.clone(),
                        row_height: row_height(file_font(cx).1),
                    },
                },
                RowColors::of(theme).scroll_thumb(),
                window,
                cx,
            )
        });
        div()
            .id("all-changes")
            .key_context(moving_on_from(KEY_CONTEXT))
            .track_focus(&self.focus_handle)
            .takes_keyboard_as_controls_are_pressed(&self.focus_handle)
            .map(|tab| hears_find_actions(tab, AllChangesTab::open_find, cx))
            .on_action(cx.listener(|view, _: &Copy, _, cx| view.copy_selection(cx)))
            .on_action(cx.listener(|view, _: &SelectAll, _, cx| view.select_all(cx)))
            .on_action(cx.listener(AllChangesTab::scroll_text))
            .on_action(cx.listener(AllChangesTab::grow_selection))
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::FileTab))
            .child(bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("all-changes-rows")
                            .size_full()
                            .on_mouse_move(cx.listener(AllChangesTab::hover_gutter))
                            .on_hover(cx.listener(|view, is_hovered: &bool, _, cx| {
                                if !is_hovered {
                                    view.leave_gutter(cx);
                                }
                            }))
                            .child(body),
                    )
                    .child(drags)
                    .children(stepped_line)
                    .children(sticky)
                    .children(bar_over_list)
                    .children(overlay)
                    .children(menu)
                    .children(text_menu),
            )
    }
}

pub(super) const SCROLL_BAR: &str = "all-changes-scroll-bar";

/// The list, dragged by the user, so a Changes click's file is lit no longer.
#[derive(Clone)]
struct ChangesScroll {
    view: Entity<AllChangesTab>,
    rows: MeasuredList,
}

impl Scrollable for ChangesScroll {
    fn extent(&self, cx: &App) -> ScrollExtent {
        self.rows.extent(cx)
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        self.rows.scroll_to(offset, cx);
        self.view.update(cx, |view, cx| {
            view.note_scrolled();
            cx.notify();
        });
    }

    fn set_held(&self, is_held: bool) {
        self.rows.set_held(is_held);
    }

    fn is_length_unknown(&self) -> bool {
        self.rows.is_length_unknown()
    }

    fn estimate_length(&self) {
        self.rows.estimate_length();
    }
}

/// A file's wheel handler: a sideways gesture moves the file's text and is kept
/// from the list, which would take its stray vertical movement.
fn wheel_listener(
    entity: &Entity<AllChangesTab>,
    file: usize,
    box_width: f32,
    row_height: f32,
) -> impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static {
    let entity = entity.clone();
    move |event, _, cx| {
        let is_sideways = entity.update(cx, |view, cx| {
            view.wheel(file, event, box_width, row_height, cx)
        });
        if is_sideways {
            cx.stop_propagation();
        }
    }
}

fn item_element(
    item: &Item,
    file: &ChangedFile,
    is_collapsed: bool,
    shows_split: bool,
    offset_x: f32,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    match item {
        Item::TopGap => div().h(px(BOX_GAP)).into_any_element(),
        Item::Header { file: index } => {
            file_header(*index, file, is_collapsed, true, true, look, entity)
        }
        Item::Row {
            file: index,
            row: drawn,
        } => {
            let columns = look.columns.get(*index).map_or(&[][..], Vec::as_slice);
            let stepped = look
                .stepped_box
                .clone()
                .filter(|(file, _)| file == index)
                .map(|(_, rows)| rows);
            let rows_look = RowsLook {
                offset_x,
                stepped,
                ..look.rows.clone()
            };
            // Parts this file's line ids from another file's.
            boxed(
                colors.border,
                row(*drawn, columns, &rows_look).into_any_element(),
            )
            .id(("all-changes-line-of", *index))
            .into_any_element()
        }
        // Drawn by the view itself, whose buttons and field its cards hold.
        Item::Cards { .. } => div().into_any_element(),
        Item::Fold { file: index, rows } => {
            fold(*index, rows.clone(), file, shows_split, look, entity)
        }
        Item::Notice { file: index } => {
            let (text, action) = match &file.content {
                Content::Notice(notice) => (notice.text.clone(), notice.action),
                Content::PastRowCap => (t!("all-changes-past-row-cap"), Some(NoticeAction::Tab)),
                Content::Unread | Content::Rows(_) => (t!("all-changes-reading"), None),
            };
            let button = action
                .filter(|action| action.is_offered(look.is_on_this_machine))
                .map(|action| {
                    let id = format!("all-changes-notice-{index}");
                    let button = all_changes_button(id, action.label(), look.theme, look.metrics);
                    action.opened_by(button, &look.worktree, &file.change.path)
                });
            boxed(
                colors.border,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(NOTICE_BUTTON_GAP))
                    .h(px(notice_height(look.metrics)))
                    .px(px(NOTICE_SIDE_INSET))
                    .bg(colors.background)
                    .text_size(px(look.metrics.secondary()))
                    .text_color(colors.text_secondary)
                    .child(
                        div()
                            .id(("all-changes-notice-text", *index))
                            .reads_as(text.clone())
                            .min_w_0()
                            .truncate()
                            .child(text),
                    )
                    .child(spacer(0.0))
                    .children(button)
                    .into_any_element(),
            )
            .into_any_element()
        }
        Item::Bottom { .. } => box_bottom(colors.border, colors.background).into_any_element(),
    }
}

fn fold(
    index: usize,
    rows: std::ops::Range<usize>,
    file: &ChangedFile,
    shows_split: bool,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    let lines = file
        .line_number(rows.start, shows_split)
        .zip(file.line_number(rows.end.saturating_sub(1), shows_split));
    let columns = look.columns.get(index);
    let gutter_width = columns
        .and_then(|columns| columns.first())
        .map_or(0.0, |column| column.gutter_width);
    let opening = entity.clone();
    let shown = t!("all-changes-show-unchanged", count = rows.len());
    let lines = lines.map(|(first, last)| t!("all-changes-fold-lines", first = first, last = last));
    let spoken = match &lines {
        Some(lines) => t!(
            "spoken-named",
            first = shown.as_str(),
            second = lines.as_str()
        ),
        None => shown.clone(),
    };
    boxed(
        colors.border,
        div()
            .id(SharedString::from(format!(
                "all-changes-fold-{index}-{}",
                rows.start
            )))
            .role(Role::Button)
            .aria_label(spoken)
            .flex()
            .flex_row()
            .items_center()
            .h(px(fold_height(look.metrics)))
            .pr(px(FOLD_TRAILING_INSET))
            .bg(colors.fold)
            .text_size(px(look.metrics.secondary()))
            .whitespace_nowrap()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_center()
                    .w(px(gutter_width))
                    .child(
                        svg()
                            .debug_selector(|| "all-changes-fold glyph".to_owned())
                            .path(Icon::UpDownChevron.path())
                            .size(px(look.metrics.small() * FOLD_GLYPH_SCALE))
                            .text_color(colors.fold_text),
                    ),
            )
            .child(div().text_color(colors.fold_text).child(shown))
            .children(lines.map(|lines| {
                div()
                    .pl(px(FOLD_LINES_GAP))
                    .text_color(colors.text_tertiary)
                    .child(lines)
            }))
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(move |_, _, cx| {
                opening.update(cx, |view, cx| view.open_fold(index, &rows, cx));
            })
            .into_any_element(),
    )
    .into_any_element()
}
