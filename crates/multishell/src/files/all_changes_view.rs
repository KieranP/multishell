//! What the All changes tab draws: its bar, then each changed file in a box
//! of its own, folded to its changes. See Docs/design/files/all-changes-tab.md.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Axis, Bounds, Context, Div, Entity, FontWeight, Hsla, IntoElement,
    MouseButton, Pixels, Render, Role, ScrollEvent, SharedString, Stateful, Window, canvas, div,
    list, prelude::*, px, svg,
};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::ChangeKind;

use super::all_changes::{AllChangesTab, ChangedFile, Content, Item};
use super::bar_menu::{menu_button, open_menu};
use super::diff_rows::LineCounts;
use super::diff_view::{Column, RowColors, RowsLook, row, row_height, step_announcement};
use super::file_tab_selection::follow_drags;
use super::file_tab_view::{
    BAR_HEIGHT, BAR_LEADING, BAR_SPACING, BAR_TRAILING, bar_switch_colors, count_parts, file_name,
    layout_switch, line_counts, offers_change_scope, scope_switch, step_button,
};
use super::notice::page_button;
use super::sideways_scroll::{ColumnsLook, MeasuredColumns};
use super::text_selection::SelectedColumn;
use super::{KEY_CONTEXT, file_font};
use crate::appearance::Appearance;
use crate::components::context_menu::{ContextMenuItem, dismissing};
use crate::components::screen_reader::ScreenReaderText;
use crate::components::scroll_bar::{MeasuredList, ScrollExtent, Scrollable, scroll_bar};
use crate::components::text_field::{Copy, SelectAll};
use crate::components::tooltip::WithTooltip;
use crate::files_panel::changes_listing_order;
use crate::find::{CloseFind, FindNext, FindPrevious, OpenFind, find_overlay};
use crate::git_state;
use crate::hosts::is_on_this_machine;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics};
use crate::review_comments::count_badge::{review_count_badge, spoken_with_pending};
use crate::review_comments::pending_counts;
use crate::spoken::{self, SpokenFileRow};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace::open_file_in_tab;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::display_name;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

/// Each file's box stands this far in from the tab's sides.
const BOX_MARGIN: f32 = 12.0;
/// Between one file's box and the next.
const BOX_GAP: f32 = 10.0;
const BOX_CORNER_RADIUS: f32 = 6.0;
pub(super) const HEADER_HEIGHT: f32 = 28.0;
const HEADER_SPACING: f32 = 8.0;
const HEADER_LEADING_INSET: f32 = 2.0;
const HEADER_TRAILING_INSET: f32 = 6.0;
const HEADER_BUTTON_SIDE: f32 = 24.0;
const CHIP_CORNER_RADIUS: f32 = 4.0;
const HEADER_GLYPH_SIDE: f32 = 12.0;
const OPEN_GLYPH_SIDE: f32 = 14.0;
const FOLD_HEIGHT_EXTRA: f32 = 6.0;
const BOX_BORDER_WIDTH: f32 = 1.0;

/// Where a file's rows lie across the list: their left edge and width.
pub(super) fn rows_across(list: Bounds<Pixels>) -> (f32, f32) {
    let inset = BOX_MARGIN + BOX_BORDER_WIDTH;
    let left = f32::from(list.left()) + inset;
    (left, (f32::from(list.size.width) - 2.0 * inset).max(0.0))
}
const ROWS_IN_A_CARDS_ESTIMATE: f32 = 6.0;
pub(super) const SHOW_BRANCH_SELECTOR: &str = "all-changes-show-branch";
pub(super) const STICKY_HEADER_SELECTOR: &str = "all-changes-sticky-header";

/// How tall an item is drawn, a notice about two rows: its text's font is not
/// the rows'. Cards are estimated, their text's length deciding.
pub(super) fn item_height(item: &Item, row_height: f32) -> f32 {
    match item {
        Item::Header { .. } => HEADER_HEIGHT,
        Item::Row { .. } => row_height,
        Item::Cards { .. } => ROWS_IN_A_CARDS_ESTIMATE * row_height,
        Item::Fold { .. } => row_height + FOLD_HEIGHT_EXTRA,
        Item::Notice { .. } => 2.0 * row_height,
        Item::Bottom { .. } => BOX_CORNER_RADIUS + BOX_GAP,
    }
}

/// The colours one render draws its items in.
#[derive(Clone, Copy)]
struct ItemColors {
    border: Hsla,
    header: Hsla,
    text: Hsla,
    text_secondary: Hsla,
    text_tertiary: Hsla,
    chip: Hsla,
    fold: Hsla,
    fold_text: Hsla,
    added: Hsla,
    removed: Hsla,
    changed: Hsla,
    background: Hsla,
}

impl ItemColors {
    fn of(theme: &Theme) -> ItemColors {
        let file_tab = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let git = |key| theme.interface_color(key, InterfaceSection::Git);
        let accent = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        ItemColors {
            border: file_tab(InterfaceColorKey::Border),
            header: file_tab(InterfaceColorKey::Fill),
            text: file_tab(InterfaceColorKey::Text),
            text_secondary: file_tab(InterfaceColorKey::TextSecondary),
            text_tertiary: file_tab(InterfaceColorKey::TextTertiary),
            chip: file_tab(chip_on_fill(theme, InterfaceSection::FileTab)),
            fold: accent(InterfaceColorKey::SelectionBackground),
            fold_text: accent(InterfaceColorKey::Selection),
            added: git(InterfaceColorKey::Added),
            removed: git(InterfaceColorKey::Removed),
            changed: git(InterfaceColorKey::Changed),
            background: file_tab(InterfaceColorKey::Background),
        }
    }
}

/// What sits a shade off an area's fill: the fill again where translucent, else
/// the selection, as an opaque fill drawn twice reads as none.
fn chip_on_fill(theme: &Theme, section: InterfaceSection) -> InterfaceColorKey {
    let fill = theme.interface_color(InterfaceColorKey::Fill, section);
    if fill.a < 1.0 {
        InterfaceColorKey::Fill
    } else {
        InterfaceColorKey::SelectionBackground
    }
}

/// What every item of one render reads.
struct ItemsLook {
    theme: &'static Theme,
    worktree: WorktreeId,
    is_on_this_machine: bool,
    /// Each file's comments to send.
    pending_comments: HashMap<String, usize>,
    colors: ItemColors,
    rows: RowsLook,
    metrics: Metrics,
    columns: Arc<Vec<Vec<Column>>>,
    stepped_box: Option<(usize, std::ops::Range<usize>)>,
}

/// `docs/` and `format.md`: the folder dimmed before the bold name.
fn path_parts(path: &str) -> (Option<String>, String) {
    match path.rsplit_once('/') {
        Some((folder, _)) => (Some(format!("{folder}/")), file_name(path).to_owned()),
        None => (None, path.to_owned()),
    }
}

fn change_letter(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "A",
        ChangeKind::Deleted => "D",
        ChangeKind::Modified => "M",
    }
}

impl AllChangesTab {
    /// Each file's columns, built again only where its rows, the layout or
    /// the font moved.
    fn columns(
        &mut self,
        font_family: &SharedString,
        font_size: f32,
        window: &Window,
    ) -> Arc<Vec<Vec<Column>>> {
        let mut built = Vec::with_capacity(self.files.len());
        for file in &self.files {
            let Content::Rows(rows) = &file.content else {
                built.push(Vec::new());
                continue;
            };
            let path = &file.change.path;
            let look = ColumnsLook {
                font_family: font_family.clone(),
                font_size,
                is_split: self.shows_split && rows.offers_split(),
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
        let switch_colors = bar_switch_colors(theme);
        let (can_go_up, can_go_down) = self.step_ends();
        let entity = cx.entity();
        let stepper = |direction: CycleDirection| {
            let entity = entity.clone();
            move |_: &mut Window, cx: &mut App| {
                entity.update(cx, |view, cx| view.step_change(direction, cx));
            }
        };
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(BAR_SPACING))
            .w_full()
            .h(px(BAR_HEIGHT))
            .pl(px(BAR_LEADING))
            .pr(px(BAR_TRAILING))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(metrics.secondary()))
            .bg(color(InterfaceColorKey::Background))
            .border_b(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .child(
                div()
                    .id("all-changes-title")
                    .reads_as(t!("all-changes-title"))
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(t!("all-changes-title")),
            )
            .when(self.has_listed, |bar| {
                let count = t!("all-changes-file-count", count = self.files.len());
                bar.child(
                    div()
                        .id("all-changes-file-count")
                        .reads_as(count.clone())
                        .flex_none()
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(count),
                )
            })
            .child(line_counts(LineCounts { added, removed }, theme, metrics))
            .child(div().flex_1().min_w(px(8.0)))
            .when(!self.files.is_empty(), |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                        .bg(switch_colors.background)
                        .child(step_button(
                            CycleDirection::Previous,
                            can_go_up,
                            theme,
                            stepper(CycleDirection::Previous),
                        ))
                        .child(step_button(
                            CycleDirection::Next,
                            can_go_down,
                            theme,
                            stepper(CycleDirection::Next),
                        )),
                )
            })
            .when(offers_change_scope(&self.worktree, cx), |bar| {
                bar.child(scope_switch(switch_colors, metrics, cx))
            })
            .child(layout_switch(switch_colors, metrics, cx))
            .child(menu_button(
                "all-changes-actions",
                Icon::EllipsisCircle,
                t!("all-changes-actions"),
                self.bar_menu.is_some(),
                theme,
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

    /// Reading while the first list is out, then why there is nothing to show.
    fn empty_body(&self, theme: &Theme, metrics: Metrics, cx: &App) -> AnyElement {
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let base = saved_workspace(cx)
            .and_then(|workspace| workspace.worktree(&self.worktree))
            .and_then(|entry| git_state::default_branch_of(&entry.project_id, cx));
        let offers_branch = self.has_listed
            && base.is_some()
            && saved_workspace(cx).is_some_and(|it| it.change_scope == ChangeScope::Modified);
        let current = changes_listing_order(&self.worktree, cx);
        let failed_base = base.filter(|_| self.has_failed_read(current.as_ref()));
        let (title, detail) = if let Some(base) = failed_base {
            (
                t!(
                    "files-panel-changes-unreadable",
                    base = base.short_name.as_str()
                ),
                None,
            )
        } else if self.lists_only_nested_repositories {
            (
                t!("all-changes-only-nested-repositories"),
                Some(t!("all-changes-only-nested-repositories-hint")),
            )
        } else if self.has_listed {
            empty_text(&self.worktree, cx)
        } else {
            (t!("all-changes-reading"), None)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(
                div()
                    .id("empty-changes-title")
                    .reads_as(title.clone())
                    .text_size(px(metrics.body_size()))
                    .text_color(color(InterfaceColorKey::TextSecondary))
                    .child(title),
            )
            .children(detail.map(|detail| {
                div()
                    .id("empty-changes-detail")
                    .reads_as(detail.clone())
                    .text_size(px(metrics.secondary()))
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(detail)
            }))
            .when(offers_branch, |page| {
                page.child(
                    page_button(
                        "all-changes-show-branch",
                        t!("all-changes-show-branch"),
                        theme,
                    )
                    .debug_selector(|| SHOW_BRANCH_SELECTOR.to_owned())
                    .on_click(|_, _, cx| {
                        change(cx, |store| store.set_change_scope(ChangeScope::Branch));
                    }),
                )
            })
            .into_any_element()
    }
}

/// Under Branch, the base counted from; under Modified, the worktree, and what
/// Branch would show where the project has a base.
fn empty_text(worktree: &WorktreeId, cx: &App) -> (String, Option<String>) {
    let workspace = saved_workspace(cx);
    let entry = workspace.and_then(|workspace| workspace.worktree(worktree));
    let base = entry.and_then(|entry| git_state::default_branch_of(&entry.project_id, cx));
    let is_branch =
        workspace.is_some_and(|workspace| workspace.change_scope == ChangeScope::Branch);
    if let (true, Some(base)) = (is_branch, base) {
        return (
            t!(
                "files-panel-no-changes-since",
                base = base.short_name.as_str()
            ),
            None,
        );
    }
    let name = workspace
        .zip(entry)
        .map_or_else(String::new, |(workspace, entry)| {
            display_name(workspace, entry)
        });
    (
        t!("all-changes-no-uncommitted", name = name),
        base.map(|base| t!("all-changes-branch-hint", base = base.short_name.as_str())),
    )
}

impl Render for AllChangesTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let bar = self.bar(theme, metrics, cx);
        let menu = self.bar_menu(theme, metrics, cx);
        let text_menu = self.open_text_menu(theme, metrics, cx);
        let mut sticky = None;
        let mut stepped_line = None;
        let body = if self.files.is_empty() {
            self.empty_body(theme, metrics, cx)
        } else {
            let (family, size) = file_font(cx);
            let height = row_height(size);
            let columns = self.columns(&family, size, window);
            let (_, box_width) = rows_across(self.list.viewport_bounds());
            self.show_text_sideways(box_width, window);
            let look = Arc::new(ItemsLook {
                theme,
                worktree: self.worktree.clone(),
                is_on_this_machine: is_on_this_machine(&self.worktree, cx),
                pending_comments: pending_counts(&self.worktree, cx),
                colors: ItemColors::of(theme),
                rows: RowsLook {
                    colors: RowColors::of(theme),
                    font_family: family,
                    font_size: size,
                    row_height: height,
                    offset_x: 0.0,
                    stepped: None,
                    is_screen_reader_on: window.is_a11y_active(),
                },
                metrics,
                columns,
                stepped_box: self.stepped_box(),
            });
            stepped_line = look
                .stepped_box
                .as_ref()
                .filter(|_| look.rows.is_screen_reader_on)
                .and_then(|(file, rows)| step_announcement(look.columns.get(*file)?, rows.start));
            let entity = cx.entity();
            let drawn_sticky = self.sticky_header(HEADER_HEIGHT);
            sticky = drawn_sticky.and_then(|held| {
                let file = self.files.get(held.file)?;
                let is_collapsed = self.is_collapsed(&file.change.path);
                let header = header(
                    held.file,
                    file,
                    is_collapsed,
                    held.takes_clicks(),
                    !held.covers_its_own,
                    &look,
                    &entity,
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
                        .on_scroll(wheel_listener(&entity, held.file, box_width, height))
                        .child(header),
                )
            });
            let items = self.items.clone();
            let laid_out: Rc<Cell<Vec<usize>>> = Rc::default();
            let mut is_note_owed = true;
            list(self.list.clone(), move |index, _, cx| {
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
                    return boxed(look.colors, cards)
                        .on_scroll(wheel_listener(&entity, *file, box_width, height))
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
                    .on_scroll(wheel_listener(&entity, item.file(), box_width, height))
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
            .into_any_element()
        };
        self.take_keyboard_from_undrawn_composer(window, cx);
        let following = cx.entity();
        let drags = canvas(
            |_, _, _| {},
            move |_, _, window, _| follow_drags(&following, window),
        )
        .absolute()
        .size_full();
        let overlay = self.find_field.clone().map(|field| {
            find_overlay(
                &cx.entity(),
                field,
                self.find.count(),
                AllChangesTab::step_find,
                AllChangesTab::close_find,
                cx,
            )
        });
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
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|view, _: &OpenFind, window, cx| {
                view.open_find(window, cx);
            }))
            .on_action(cx.listener(|view, _: &FindNext, _, cx| {
                view.step_find(CycleDirection::Next, cx);
            }))
            .on_action(cx.listener(|view, _: &FindPrevious, _, cx| {
                view.step_find(CycleDirection::Previous, cx);
            }))
            .on_action(cx.listener(|view, _: &CloseFind, window, cx| {
                view.close_find(window, cx);
            }))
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

/// An item between a file's header and its bottom, drawn with the box's sides.
fn boxed(colors: ItemColors, content: AnyElement) -> gpui::Div {
    div().px(px(BOX_MARGIN)).child(
        div()
            .border_l_1()
            .border_r_1()
            .border_color(colors.border)
            .overflow_hidden()
            .child(content),
    )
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
        Item::Header { file: index } => {
            header(*index, file, is_collapsed, true, true, look, entity)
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
            boxed(colors, row(*drawn, columns, &rows_look).into_any_element())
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
                Content::Unread | Content::Rows(_) => (t!("all-changes-reading"), None),
            };
            let button = action
                .filter(|action| action.is_offered(look.is_on_this_machine))
                .map(|action| {
                    let id = format!("all-changes-notice-{index}");
                    action.button(id, &look.worktree, &file.change.path, look.theme)
                });
            boxed(
                colors,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(HEADER_SPACING))
                    .px(px(12.0))
                    .py(px(10.0))
                    .bg(colors.background)
                    .text_size(px(look.metrics.secondary()))
                    .text_color(colors.text_tertiary)
                    .child(
                        div()
                            .id(("all-changes-notice-text", *index))
                            .reads_as(text.clone())
                            .min_w_0()
                            .truncate()
                            .child(text),
                    )
                    .children(button)
                    .into_any_element(),
            )
            .into_any_element()
        }
        Item::Bottom { .. } => div()
            .px(px(BOX_MARGIN))
            .pb(px(BOX_GAP))
            .child(
                div()
                    .h(px(BOX_CORNER_RADIUS))
                    .border_l_1()
                    .border_r_1()
                    .border_b_1()
                    .border_color(colors.border)
                    .rounded_b(px(BOX_CORNER_RADIUS))
                    .bg(colors.background),
            )
            .into_any_element(),
    }
}

/// A glyph of a file's header, its square lit under the pointer where it
/// takes clicks. `id` names the button and its hover group.
fn header_button(
    id: String,
    icon: Icon,
    glyph_side: f32,
    takes_clicks: bool,
    colors: ItemColors,
) -> Stateful<Div> {
    let id = SharedString::from(id);
    div()
        .id(id.clone())
        .debug_selector(|| id.to_string())
        .group(id.clone())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(HEADER_BUTTON_SIDE))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(takes_clicks, |button| {
            button.hover(move |button| button.bg(colors.chip))
        })
        .child(
            svg()
                .path(icon.path())
                .size(px(glyph_side))
                .text_color(colors.text_secondary)
                .when(takes_clicks, |glyph| {
                    glyph.group_hover(id, move |glyph| glyph.text_color(colors.text))
                }),
        )
}

fn header(
    index: usize,
    file: &ChangedFile,
    is_collapsed: bool,
    takes_clicks: bool,
    is_spoken: bool,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    let metrics = look.metrics;
    let change = &file.change;
    let (folder, name) = path_parts(&change.path);
    let letter_color = match change.kind {
        ChangeKind::Added => colors.added,
        ChangeKind::Deleted => colors.removed,
        ChangeKind::Modified => colors.changed,
    };
    let (added, removed) = change
        .lines
        .map(|(added, removed)| count_parts(LineCounts { added, removed }))
        .unwrap_or_default();
    let pending_comments = look.pending_comments.get(&change.path);
    let pending_comments = pending_comments.copied().unwrap_or(0);
    let collapsing = entity.clone();
    let opening = entity.clone();
    let path = change.path.clone();
    let toggle_label = if is_collapsed {
        t!("all-changes-expand")
    } else {
        t!("all-changes-collapse")
    };
    let has_spoken_buttons = is_spoken && takes_clicks;
    let spoken = spoken::file_row(SpokenFileRow {
        name: &name,
        folder: folder.as_deref(),
        is_expanded: None,
        holds_changes: false,
        is_selected: false,
        change: Some(change.kind),
        lines: change.lines,
    });
    div()
        .px(px(BOX_MARGIN))
        .child(
            div()
                .id(("all-changes-header", index))
                .when(is_spoken, |header| {
                    header
                        .role(Role::Group)
                        .aria_label(spoken_with_pending(&spoken, pending_comments))
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(HEADER_SPACING))
                .h(px(HEADER_HEIGHT))
                .pl(px(HEADER_LEADING_INSET))
                .pr(px(HEADER_TRAILING_INSET))
                .border_1()
                .border_color(colors.border)
                .rounded_t(px(BOX_CORNER_RADIUS))
                .bg(colors.background)
                .child(
                    div()
                        .size_full()
                        .absolute()
                        .top_0()
                        .left_0()
                        .rounded_t(px(BOX_CORNER_RADIUS))
                        .bg(colors.header),
                )
                .relative()
                .text_size(px(metrics.secondary()))
                .whitespace_nowrap()
                .child(
                    header_button(
                        format!("all-changes-collapse {index}"),
                        if is_collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        HEADER_GLYPH_SIDE,
                        takes_clicks,
                        colors,
                    )
                    .when(has_spoken_buttons, |chevron| {
                        chevron
                            .role(Role::Button)
                            .aria_label(toggle_label.clone())
                            .aria_expanded(!is_collapsed)
                    })
                    .when(takes_clicks, |chevron| {
                        chevron
                            .with_tooltip(toggle_label)
                            .on_click(move |_, _, cx| {
                                collapsing.update(cx, |view, cx| view.toggle_collapsed(index, cx));
                            })
                    }),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(metrics.body_size() + 3.0))
                        .rounded(px(CHIP_CORNER_RADIUS))
                        .bg(colors.chip)
                        .text_size(px(metrics.badge()))
                        .font_weight(FontWeight::BOLD)
                        .text_color(letter_color)
                        .child(change_letter(change.kind)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .min_w_0()
                        .overflow_hidden()
                        .children(folder.map(|folder| {
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis_start()
                                .text_color(colors.text_tertiary)
                                .child(folder)
                        }))
                        .child(
                            div()
                                .debug_selector(|| format!("all-changes-name {index}"))
                                .flex_none()
                                .max_w_full()
                                .overflow_hidden()
                                .text_ellipsis()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text)
                                .when(change.kind == ChangeKind::Deleted, |name| {
                                    name.line_through()
                                })
                                .child(name),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(4.0))
                        .text_size(px(metrics.caption()))
                        .children(added.map(|text| div().text_color(colors.added).child(text)))
                        .children(removed.map(|text| div().text_color(colors.removed).child(text))),
                )
                .children(review_count_badge(pending_comments, look.theme, metrics))
                .child(div().flex_1())
                .child(
                    header_button(
                        format!("all-changes-open {index}"),
                        Icon::Document,
                        OPEN_GLYPH_SIDE,
                        takes_clicks,
                        colors,
                    )
                    .when(has_spoken_buttons, |button| {
                        button
                            .role(Role::Button)
                            .aria_label(t!("all-changes-open-file"))
                    })
                    .when(takes_clicks, |button| {
                        button.with_tooltip(t!("all-changes-open-file")).on_click(
                            move |_, _, cx| {
                                let worktree = opening.read(cx).worktree.clone();
                                open_file_in_tab(&worktree, &path, cx);
                            },
                        )
                    }),
                ),
        )
        .into_any_element()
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
        colors,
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
            .gap(px(HEADER_SPACING))
            .h(px(look.rows.row_height + FOLD_HEIGHT_EXTRA))
            .pl(px(look
                .columns
                .get(index)
                .and_then(|columns| columns.first())
                .map_or(0.0, |column| column.gutter_width)))
            .bg(colors.fold)
            .text_size(px(look.metrics.secondary()))
            .cursor_pointer()
            .child(div().text_color(colors.fold_text).child(shown))
            .children(lines.map(|lines| div().text_color(colors.text_tertiary).child(lines)))
            .on_click(move |_, _, cx| {
                opening.update(cx, |view, cx| view.open_fold(index, &rows, cx));
            })
            .into_any_element(),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_shows_its_folder_dimmed_before_its_name() {
        assert_eq!(
            path_parts("docs/format.md"),
            (Some("docs/".to_owned()), "format.md".to_owned())
        );
        assert_eq!(path_parts("README.md"), (None, "README.md".to_owned()));
    }

    #[test]
    fn the_change_letters_square_shows_on_the_header_in_every_built_in_theme() {
        for theme in gpui::TestAppContext::single().read(crate::theme::every_theme) {
            let colors = ItemColors::of(theme);
            let is_lost = colors.header.a >= 1.0 && colors.chip == colors.header;
            assert!(!is_lost, "{}", theme.id());
        }
    }

    #[test]
    fn a_change_is_lettered_as_the_changes_list_letters_it() {
        assert_eq!(change_letter(ChangeKind::Added), "A");
        assert_eq!(change_letter(ChangeKind::Deleted), "D");
        assert_eq!(change_letter(ChangeKind::Modified), "M");
    }
}
