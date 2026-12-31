//! How each item of the All changes list is drawn: a row, a fold, a notice or an edge of a file's
//! box. See docs/design/files/all-changes-tab.md.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{AnyElement, Entity, Hsla, IntoElement, Role, SharedString, div, prelude::*, px};
use multishell_core::model::worktree::WorktreeId;
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::spacer::spacer;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::super::diff_view::{Column, RowsLook, row};
use super::super::notice::{NoticeAction, all_changes_button};
use super::file_box::{BOX_GAP, box_bottom, boxed};
use super::file_header::file_header;
use super::item_geometry::{fold_height, notice_height};
use super::{AllChangesTab, ChangedFile, Content, Item};
use crate::git_state::line_counts::LineCounts;
use crate::words::t;

/// The box that draws the fold's glyph as tall as SF Symbols' at a size, over that size.
const FOLD_GLYPH_SCALE: f32 = 1.2;
const FOLD_BAND_OPACITY: f32 = 0.1;
const FOLD_LINES_GAP: f32 = 10.0;
const FOLD_TRAILING_INSET: f32 = 10.0;
const NOTICE_BUTTON_GAP: f32 = 12.0;
const NOTICE_SIDE_INSET: f32 = 14.0;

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
    pub(super) fn of(theme: &Theme) -> ItemColors {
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
    pub(super) worktree: WorktreeId,
    pub(super) is_on_this_machine: bool,
    /// Each file's comments to send.
    pub(super) pending_comments: HashMap<String, usize>,
    pub(super) colors: ItemColors,
    pub(super) rows: RowsLook,
    pub(super) metrics: Metrics,
    pub(super) columns: Arc<Vec<Vec<Column>>>,
    pub(super) stepped_box: Option<(usize, Range<usize>)>,
    /// Each file's, as its header shows them.
    pub(super) line_counts: Vec<Option<LineCounts>>,
}

pub(super) fn item_element(
    item: &Item,
    file: &ChangedFile,
    is_collapsed: bool,
    is_split_chosen: bool,
    offset_x: f32,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    match item {
        Item::TopGap => div().h(px(BOX_GAP)).into_any_element(),
        Item::Header { file: index } => file_header(*index, file, is_collapsed, None, look, entity),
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
            fold(*index, rows.clone(), file, is_split_chosen, look, entity)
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
    rows: Range<usize>,
    file: &ChangedFile,
    is_split_chosen: bool,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    let lines = file
        .line_number(rows.start, is_split_chosen)
        .zip(file.line_number(rows.end.saturating_sub(1), is_split_chosen));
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
                        icon_glyph(
                            Icon::UpDownChevron,
                            look.metrics.small() * FOLD_GLYPH_SCALE,
                            colors.fold_text,
                        )
                        .debug_selector(|| "all-changes-fold glyph".to_owned()),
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
