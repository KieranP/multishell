//! The Files and Changes pages: Changes' scope switch, the filter, the rows
//! and the footer that counts the changes.

use gpui::{
    AnyElement, Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*,
    px, uniform_list,
};
use multishell_core::model::settings::ChangeScope;
use multishell_ui::components::field_well::{FieldWell, FieldWellColors, field_well, well_height};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::middle_cut_text::middle_cut_text;
use multishell_ui::components::panel_footer::{panel_footer, truncated_footer_text};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::segmented_control::{SegmentedControlColors, segmented_control};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
    width_with_gaps,
};
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::file_tree::{FileTreeRow, RowEmphasis};
use super::footer_text::{FooterText, footer_text};
use super::listing_order::scope_of;
use super::page_parts::{
    CHEVRON_COLUMN_WIDTH, FOOTER_SELECTOR, PanelLook, ROW_ITEM_GAP, chevron_column, field_area,
    opening_file_menu, row_glyph, with_scroll_bar,
};
use super::panel_page::PanelPage;
use super::{FilesPanel, FilesPanelEvent, LIST_BOTTOM_INSET, LIST_SIDE_INSET};
use crate::files::{change_letter_side, change_letter_square, switch_segments};
use crate::git_state;
use crate::git_state::line_counts::{line_counts, line_counts_width};
use crate::review_comments::count_badge::{
    review_count_badge, review_count_badge_width, spoken_with_pending,
};
use crate::review_comments::pending_counts;
use crate::spoken::{self, SpokenFileRow};
use crate::words::t;
use crate::workspace_state::saved_workspace;

const LEVEL_INDENT: f32 = 12.0;
const ROW_LEADING_INSET: f32 = 6.0;
const CHANGE_DOT_SIDE: f32 = 5.0;
const CHANGE_DOT_OPACITY: f32 = 0.8;
/// Over Changes' switch, apart from the filter's own inset.
const SCOPE_SWITCH_TOP_INSET: f32 = 8.0;
const FILTER_ACCESSORY_GAP: f32 = 6.0;

pub(super) fn file_list_page(
    panel: &mut FilesPanel,
    page: PanelPage,
    look: PanelLook<'static>,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let rows = panel.drawn_rows(page, cx);
    let footer = panel_footer_text(panel, page, cx);
    let filter = FieldWell {
        field: panel.filter_field.clone(),
        leading_glyph: Some(Icon::MagnifyingGlass),
        clear_label: (!panel.filter().is_empty()).then(|| t!("files-panel-clear-filter").into()),
        clear_takes_keyboard: false,
        accessories: Vec::new(),
        text_size: look.metrics.secondary(),
    };
    let well_colors = FieldWellColors::of(look.theme, InterfaceSection::FilesPanel);
    let entity = cx.entity();
    let list_rows = rows.clone();
    let pending = panel.worktree.as_ref().map(|it| pending_counts(it, cx));
    let pending = pending.unwrap_or_default();
    let shown_file = panel.shown_file().map(str::to_owned);
    let list = uniform_list("file-rows", rows.len(), move |range, _, _| {
        range
            .filter_map(|index| {
                let row = list_rows.get(index)?.clone();
                let is_shown = row.is_shown(shown_file.as_deref());
                let pending_comments = row.pending_comments(&pending);
                let clicking = entity.clone();
                let clicked = row.clone();
                let menu_path = row.path.clone();
                let row_view = file_row(index, &row, pending_comments, is_shown, look)
                    .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
                    .on_click(move |_, _, cx| {
                        clicking.update(cx, |panel, cx| panel.click_row(&clicked, page, cx));
                    });
                // A block parent stretches the row to the list's width.
                Some(div().pb(px(SIDEBAR_ROW_SPACING)).child(opening_file_menu(
                    row_view,
                    menu_path,
                    entity.clone(),
                )))
            })
            .collect()
    })
    .flex_1()
    .min_h_0()
    .px(px(LIST_SIDE_INSET))
    .pb(px(LIST_BOTTOM_INSET))
    .track_scroll(&panel.list_scroll);
    let list = with_scroll_bar(
        list,
        panel.list_scroll.clone(),
        LIST_SCROLL_BAR,
        look.theme,
        window,
        cx,
    );
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .when(page == PanelPage::Changes, |page| {
            page.child(scope_switch(look, cx))
        })
        .child(
            field_area().child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(FILTER_ACCESSORY_GAP))
                    .child(
                        field_well("clear-files-filter", filter, well_colors, look.metrics)
                            .flex_1()
                            .min_w_0(),
                    )
                    .when(offers_all_changes_tab(page), |area| {
                        area.child(all_changes_button(panel, look, cx))
                    }),
            ),
        )
        .child(list)
        .child(footer_band(footer, look))
        .into_any_element()
}

const LIST_SCROLL_BAR: &str = "files-panel-scroll-bar";

/// The button beside the filter that opens the All changes tab.
fn offers_all_changes_tab(page: PanelPage) -> bool {
    page == PanelPage::Changes
}

/// The worktree's All changes tab, opened or turned to, in a square the
/// filter's height and fill.
fn all_changes_button(
    panel: &FilesPanel,
    look: PanelLook<'_>,
    cx: &Context<FilesPanel>,
) -> Stateful<Div> {
    let label: SharedString = t!("files-panel-open-all-changes").into();
    let worktree = panel.worktree.clone();
    div()
        .id("open-all-changes")
        .debug_selector(|| "open-all-changes".to_owned())
        .role(Role::Button)
        .aria_label(label.clone())
        .with_tooltip(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(well_height(look.metrics)))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .bg(look.color(InterfaceColorKey::Fill))
        .child(row_glyph(
            Icon::PlusMinus,
            look.color(InterfaceColorKey::TextSecondary),
            look.metrics,
        ))
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
        .on_click(cx.listener(move |_, _, _, cx| {
            if let Some(worktree) = &worktree {
                cx.emit(FilesPanelEvent::ShowAllChanges(worktree.clone()));
            }
        }))
}

/// Modified or Branch, in the header's colours, as the panel's selection is
/// its own fill.
fn scope_switch(look: PanelLook<'_>, cx: &Context<FilesPanel>) -> Stateful<Div> {
    div()
        .id("change-scope")
        .role(Role::RadioGroup)
        .aria_label(t!("files-panel-change-scope"))
        .flex_none()
        .px(px(LIST_SIDE_INSET))
        .pt(px(SCOPE_SWITCH_TOP_INSET))
        .with_tooltip(t!("files-panel-change-scope-help"))
        .child(segmented_control(
            "change-scope-segments",
            switch_segments::<ChangeScope>(cx),
            look.metrics.caption(),
            SegmentedControlColors::of(look.theme, InterfaceSection::Header),
            true,
        ))
}

pub(super) fn panel_footer_text(
    panel: &FilesPanel,
    page: PanelPage,
    cx: &Context<FilesPanel>,
) -> FooterText {
    let workspace = saved_workspace(cx);
    let changes_scope = workspace.map(|it| it.change_scope).unwrap_or_default();
    let scope = scope_of(page, changes_scope);
    let base = panel
        .worktree
        .as_ref()
        .and_then(|worktree| workspace?.worktree(worktree))
        .and_then(|worktree| git_state::default_branch_of(&worktree.project_id, cx))
        .map_or("", |base| base.short_name.as_str());
    let listing = panel.shown_state().and_then(|it| it.listing.as_ref());
    let is_tracked_capped = listing.is_some_and(|it| it.files.is_tracked_capped);
    footer_text(panel.listing_read(page, cx), is_tracked_capped, scope, base)
}

fn footer_band(footer: FooterText, look: PanelLook<'_>) -> Stateful<Div> {
    let whole = footer.whole();
    let totals = footer
        .totals
        .map(|totals| line_counts(totals, true, look.theme, look.metrics.caption()));
    panel_footer(
        look.color(InterfaceColorKey::Border),
        look.color(InterfaceColorKey::TextTertiary),
        look.metrics,
    )
    .id("files-panel-footer")
    .debug_selector(|| FOOTER_SELECTOR.to_owned())
    .when(!whole.is_empty(), |band| band.reads_as(whole.clone()))
    .with_tooltip(whole)
    .child(truncated_footer_text(footer.changes))
    .children(totals)
    .children(footer.after_totals.map(truncated_footer_text))
}

fn file_row(
    index: usize,
    row: &FileTreeRow,
    pending_comments: usize,
    is_shown: bool,
    look: PanelLook<'_>,
) -> Stateful<Div> {
    let tertiary = look.color(InterfaceColorKey::TextTertiary);
    let name_color = match row.emphasis() {
        RowEmphasis::Faint => tertiary,
        RowEmphasis::Quiet => look.color(InterfaceColorKey::TextSecondary),
        RowEmphasis::Strong => look.color(InterfaceColorKey::Text),
    };
    let icon = if row.is_repository {
        Icon::ShippingBox
    } else if row.is_folder {
        Icon::Folder
    } else {
        Icon::Document
    };
    let counts = row
        .lines
        .filter(|it| !it.is_empty())
        .map(|counts| line_counts(counts, false, look.theme, look.metrics.badge()));
    let spoken = spoken::file_row(SpokenFileRow {
        name: &row.name,
        folder: row.parent_folder.as_deref(),
        is_expanded: row.is_folder.then_some(row.is_expanded),
        holds_changes: row.shows_change_dot,
        is_selected: is_shown,
        change: row.change,
        lines: row.lines,
    });
    div()
        .id(("file-row", index))
        .debug_selector(|| format!("file-row {}", row.path))
        .role(Role::Button)
        .aria_label(spoken_with_pending(&spoken, pending_comments))
        .aria_selected(is_shown)
        .when(row.is_folder, |line| line.aria_expanded(row.is_expanded))
        .with_tooltip(row.path.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_ITEM_GAP))
        .h(px(look.metrics.pane_row_height()))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_shown, |line| {
            line.bg(look.color(InterfaceColorKey::SelectionBackground))
        })
        .pl(px(row_leading_inset(row)))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .text_size(px(look.metrics.secondary()))
        .whitespace_nowrap()
        .child(chevron_column(
            row.is_folder.then_some(row.is_expanded),
            look,
        ))
        .child(row_glyph(icon, tertiary, look.metrics))
        .child(
            div()
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .text_color(name_color)
                .child(middle_cut_text(row.name.clone())),
        )
        .children(row.parent_folder.clone().map(|folder| {
            div()
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_start()
                .text_size(px(look.metrics.caption()))
                .text_color(tertiary)
                .child(SharedString::from(folder))
        }))
        .when(row.shows_change_dot, |line| {
            line.child(
                div()
                    .flex_none()
                    .size(px(CHANGE_DOT_SIDE))
                    .rounded_full()
                    .bg(look
                        .theme
                        .interface_color(InterfaceColorKey::Changed, InterfaceSection::Git)
                        .opacity(CHANGE_DOT_OPACITY)),
            )
        })
        .child(div().flex_1())
        .children(review_count_badge(
            pending_comments,
            look.theme,
            look.metrics,
        ))
        .children(counts)
        .children(row.change.map(|kind| {
            change_letter_square(
                kind,
                look.color(change_letter_fill(is_shown)),
                look.theme,
                look.metrics,
            )
        }))
}

/// What `file_row` draws `row` across laid out whole, each part measured as
/// it is drawn, so the panel's edge can fit its rows.
pub(super) fn file_row_width(
    row: &FileTreeRow,
    pending_comments: usize,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let interface = TextFace::Interface(FontWeight::NORMAL);
    let mut parts = vec![
        CHEVRON_COLUMN_WIDTH,
        metrics.glyph(),
        width_of(&row.name, interface, metrics.secondary()),
    ];
    if let Some(folder) = &row.parent_folder {
        parts.push(width_of(folder, interface, metrics.caption()));
    }
    if row.shows_change_dot {
        parts.push(CHANGE_DOT_SIDE);
    }
    // The spacer pushing the counts to the end is a part too, so it takes a gap.
    parts.push(0.0);
    if pending_comments > 0 {
        parts.push(review_count_badge_width(
            pending_comments,
            metrics,
            width_of,
        ));
    }
    if let Some(counts) = row.lines.filter(|it| !it.is_empty()) {
        parts.push(line_counts_width(counts, metrics.badge(), width_of));
    }
    if row.change.is_some() {
        parts.push(change_letter_side(metrics));
    }
    row_leading_inset(row) + width_with_gaps(parts, ROW_ITEM_GAP) + SIDEBAR_ROW_SIDE_INSET
}

fn row_leading_inset(row: &FileTreeRow) -> f32 {
    ROW_LEADING_INSET + row.depth as f32 * LEVEL_INDENT
}

/// The square behind a change letter: a shade off the panel, or the panel's
/// own ground on the shown file's row, where the shade met the selection.
fn change_letter_fill(is_on_shown_row: bool) -> InterfaceColorKey {
    match is_on_shown_row {
        true => InterfaceColorKey::Background,
        false => InterfaceColorKey::Fill,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_state::line_counts::LineCounts;
    use multishell_git::ChangeKind;

    fn ten_units_a_character(text: &str, _: TextFace, _: f32) -> f32 {
        text.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_rows_width_adds_its_indent_its_parts_and_a_gap_between_each() {
        let metrics = Metrics::new(13.0);
        let plain = FileTreeRow::of_file_for_test("abc");
        let bare = file_row_width(&plain, 0, metrics, &ten_units_a_character);
        let columns = ROW_LEADING_INSET + CHEVRON_COLUMN_WIDTH + metrics.glyph();
        assert_eq!(
            bare,
            columns + 30.0 + 3.0 * ROW_ITEM_GAP + SIDEBAR_ROW_SIDE_INSET
        );

        let changed = FileTreeRow {
            depth: 2,
            change: Some(ChangeKind::Modified),
            lines: Some(LineCounts::new(12, 0)),
            ..plain
        };
        let wider = file_row_width(&changed, 0, metrics, &ten_units_a_character);
        let counts = 30.0;
        let letter = metrics.body_size() + 3.0;
        assert_eq!(
            wider - bare,
            2.0 * LEVEL_INDENT + counts + letter + 2.0 * ROW_ITEM_GAP
        );
    }

    #[test]
    fn a_rows_count_of_comments_to_send_adds_its_badge_and_a_gap() {
        let metrics = Metrics::new(13.0);
        let row = FileTreeRow::of_file_for_test("abc");
        let width = |pending| file_row_width(&row, pending, metrics, &ten_units_a_character);

        let badge = review_count_badge_width(12, metrics, &ten_units_a_character);
        assert!(badge > 20.0);
        assert_eq!(width(12) - width(0), badge + ROW_ITEM_GAP);
    }

    #[test]
    fn only_the_changes_page_offers_the_all_changes_tab() {
        assert!(offers_all_changes_tab(PanelPage::Changes));
        assert!(!offers_all_changes_tab(PanelPage::Files));
        assert!(!offers_all_changes_tab(PanelPage::Search));
    }

    #[test]
    fn the_shown_files_change_letter_sits_on_the_panels_ground() {
        assert_eq!(change_letter_fill(true), InterfaceColorKey::Background);
        assert_eq!(change_letter_fill(false), InterfaceColorKey::Fill);
    }
}
