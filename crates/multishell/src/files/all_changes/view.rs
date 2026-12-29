//! What the All changes tab draws under its bar: each changed file in a box
//! of its own, folded to its changes. See docs/design/files/all-changes-tab.md.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Axis, Context, Div, Entity, Font, IntoElement, MouseButton, Render,
    ScrollEvent, Window, div, list, prelude::*, px,
};
use multishell_core::model::settings::ChangeScope;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::empty_page::{empty_page, name_in_title};
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::progress_spinner::{SMALL_SPINNER_SIDE, named_progress_spinner};
use multishell_ui::components::scroll_bar::{MeasuredList, ScrollExtent, Scrollable, scroll_bar};
use multishell_ui::components::tab_stepping::moving_on_from;
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::super::diff_view::{Column, RowsLook, step_announcement};
use super::super::drag_selecting::{DragSelecting, drag_follower};
use super::super::notice::all_changes_button;
use super::super::row_colors::RowColors;
use super::super::sideways_scroll::{ColumnsLook, MeasuredColumns, dress_columns};
use super::super::{KEY_CONTEXT, file_font, file_row_height};
use super::empty_reason::{EmptyReason, EmptyTab};
use super::file_box::boxed;
use super::file_header::file_header;
use super::item_geometry::rows_across;
use super::item_view::{ItemColors, ItemsLook, item_element};
use super::{AllChangesTab, Item, StickyHeader};
use crate::files_panel::changes_listing_order;
use crate::find::{HasFindBar, find_overlay, hears_find_actions};
use crate::git_state;
use crate::hosts::is_on_this_machine;
use crate::review_comments::pending_counts;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

const SHOW_BRANCH_TOP_GAP: f32 = 4.0;

pub(in crate::files) const SHOW_BRANCH_SELECTOR: &str = "all-changes-show-branch";
pub(super) const STICKY_HEADER_SELECTOR: &str = "all-changes-sticky-header";

impl AllChangesTab {
    /// Each file's columns, built again only where its rows, the layout or
    /// the font moved.
    fn columns(&mut self, font: &Font, font_size: f32, window: &Window) -> Arc<Vec<Vec<Column>>> {
        let mut built = Vec::with_capacity(self.files.len());
        for file in &self.files {
            let Some(rows) = file.content.rows() else {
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
        let selected = self.shown_selection();
        for (index, (file, columns)) in self.files.iter().zip(built.iter_mut()).enumerate() {
            dress_columns(
                columns,
                self.drawn_matches(index),
                |column| self.gutter_mark(&file.change.path, column),
                selected
                    .filter(|(selected_in, _)| *selected_in == index)
                    .map(|(_, selection)| selection),
            );
        }
        Arc::new(built)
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
                let name = name.map(|(workspace, entry)| workspace.display_name_of(entry));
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
        let drawn_sticky = self.sticky_header();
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
                    entity.update(cx, |view, cx| view.after_layout(&files, drawn_sticky, cx));
                });
            }
            list_item(index, item, &look, &entity, box_width, cx)
        })
        .size_full()
        .into_any_element();
        (body, sticky, stepped_line)
    }

    fn after_layout(
        &mut self,
        laid_out_files: &[usize],
        drawn_sticky: Option<StickyHeader>,
        cx: &mut Context<AllChangesTab>,
    ) {
        self.note_laid_out(laid_out_files, cx);
        self.settle_place(cx);
        self.show_revealed_card(cx);
        if self.sticky_header() != drawn_sticky {
            cx.notify();
        }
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
        let header = file_header(held.file, file, is_collapsed, Some(&held), look, entity);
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

fn list_item(
    index: usize,
    item: &Item,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
    box_width: f32,
    cx: &mut App,
) -> AnyElement {
    if let Item::Cards { file, after_row } = item {
        let cards = entity.update(cx, |view, cx| {
            view.cards_under_row(*file, *after_row, &look.rows, cx)
        });
        return boxed(look.colors.border, cards)
            .on_scroll(wheel_listener(
                entity,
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
    let is_split_chosen = view.is_split_chosen;
    let offset_x = view.offset_x(item.file(), box_width);
    let element = item_element(
        item,
        file,
        is_collapsed,
        is_split_chosen,
        offset_x,
        look,
        entity,
    );
    let pressing = entity.clone();
    let opening_menu = entity.clone();
    div()
        .on_scroll(wheel_listener(
            entity,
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
                        row_height: file_row_height(cx),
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
            .map(|tab| hears_find_actions(tab, AllChangesTab::open_find_on_selection, cx))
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
                    .child(drag_follower(cx.entity()))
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
