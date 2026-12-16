//! The Files and Changes pages: Changes' scope switch, the filter, the rows
//! and the footer that counts the changes.

use gpui::{
    AnyElement, App, Axis, Context, Div, FontWeight, Hsla, MouseButton, Role, SharedString,
    Stateful, Window, div, prelude::*, px, svg, uniform_list,
};
use multishell_core::model::settings::ChangeScope;
use multishell_daemon::ChangeKind;

use super::file_tree::{FileTreeRow, RowEmphasis};
use super::footer_text::{FooterText, ListingRead, footer_text};
use super::pane_toggle::PanelPage;
use super::row_menu::RowMenuTarget;
use super::{FilesPanel, LIST_BOTTOM_INSET, LIST_SIDE_INSET, field_area};
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::field_well::{FieldWell, FieldWellColors, field_well, well_height};
use crate::components::panel_footer::panel_footer;
use crate::components::screen_reader::ScreenReaderText;
use crate::components::scroll_bar::{Scrollable, scroll_bar};
use crate::components::segmented_control::{SegmentedControlColors, segmented_control};
use crate::components::tooltip::WithTooltip;
use crate::files::change_scope_segments;
use crate::git_state::{self, line_count_words};
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
};
use crate::review_comments::count_badge::{
    review_count_badge, review_count_badge_width, spoken_with_pending,
};
use crate::review_comments::pending_counts;
use crate::spoken::{self, SpokenFileRow};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

/// Each level of the tree steps in this far, as the Swift prototype stepped it.
const LEVEL_INDENT: f32 = 12.0;
const ROW_LEADING_INSET: f32 = 6.0;
pub(super) const ROW_ITEM_GAP: f32 = 5.0;
pub(super) const CHEVRON_COLUMN_WIDTH: f32 = 9.0;
const CHANGE_DOT_SIDE: f32 = 5.0;
const CHANGE_DOT_OPACITY: f32 = 0.8;
const CHANGE_LETTER_CORNER_RADIUS: f32 = 4.0;
const LINE_COUNT_GAP: f32 = 5.0;
/// Over Changes' switch, apart from the filter's own inset.
const SCOPE_SWITCH_TOP_INSET: f32 = 8.0;
const FILTER_ACCESSORY_GAP: f32 = 6.0;

pub(super) fn file_list_page(
    panel: &mut FilesPanel,
    page: PanelPage,
    theme: &'static Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let rows = panel.rows(page, cx);
    let footer = panel_footer_text(panel, page, cx);
    let filter = FieldWell {
        field: panel.filter_field.clone(),
        leading_glyph: Some(Icon::MagnifyingGlass),
        clear_label: (!panel.filter().is_empty()).then(|| t!("files-panel-clear-filter").into()),
        accessories: Vec::new(),
        text_size: metrics.secondary(),
    };
    let well_colors = FieldWellColors {
        fill: color(InterfaceColorKey::Fill),
        glyph: color(InterfaceColorKey::TextTertiary),
    };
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
                let (clicking, menu_opening) = (entity.clone(), entity.clone());
                let clicked = row.clone();
                let menu_path = row.path.clone();
                // A block parent stretches the row to the list's width.
                Some(
                    div().pb(px(SIDEBAR_ROW_SPACING)).child(
                        file_row(index, &row, pending_comments, is_shown, theme, metrics)
                            .on_click(move |_, _, cx| {
                                clicking
                                    .update(cx, |panel, cx| panel.click_row(&clicked, page, cx));
                            })
                            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                                menu_opening.update(cx, |panel, cx| {
                                    let target = RowMenuTarget::File(menu_path.clone());
                                    panel.open_row_menu(target, event.position, cx);
                                });
                            }),
                    ),
                )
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
        theme,
        window,
        cx,
    );
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .when(page == PanelPage::Changes, |page| {
            page.child(scope_switch(theme, metrics, cx))
        })
        .child(
            field_area().child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(FILTER_ACCESSORY_GAP))
                    .child(
                        field_well("clear-files-filter", filter, well_colors, metrics)
                            .flex_1()
                            .min_w_0(),
                    )
                    .when(offers_all_changes_tab(page), |area| {
                        area.child(all_changes_button(panel, theme, metrics))
                    }),
            ),
        )
        .child(list)
        .child(footer_band(footer, theme, metrics))
        .into_any_element()
}

pub(super) const LIST_SCROLL_BAR: &str = "files-panel-scroll-bar";

/// A page's list filling the page, its bar over its right edge.
pub(super) fn with_scroll_bar(
    list: impl IntoElement,
    scrolled: impl Scrollable,
    id: &'static str,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let color = theme.interface_color(
        InterfaceColorKey::TextTertiary,
        InterfaceSection::FilesPanel,
    );
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(list)
        .child(scroll_bar(id, Axis::Vertical, scrolled, color, window, cx))
}

/// The button beside the filter that opens the All changes tab.
fn offers_all_changes_tab(page: PanelPage) -> bool {
    page == PanelPage::Changes
}

/// The worktree's All changes tab, opened or turned to, in a square the
/// filter's height and fill.
fn all_changes_button(panel: &FilesPanel, theme: &Theme, metrics: Metrics) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let label: SharedString = t!("files-panel-open-all-changes").into();
    let worktree = panel.worktree.clone();
    div()
        .id("open-all-changes")
        .role(Role::Button)
        .aria_label(label.clone())
        .with_tooltip(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(well_height(metrics)))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .bg(color(InterfaceColorKey::Fill))
        .child(row_glyph(
            Icon::PlusMinus,
            color(InterfaceColorKey::TextSecondary),
            metrics,
        ))
        .on_click(move |_, _, cx| {
            if let Some(worktree) = &worktree {
                let _opened = change(cx, |store| store.open_all_changes_tab(worktree));
            }
        })
}

/// Modified or Branch, in the header's colours, as the panel's selection is
/// its own fill.
fn scope_switch(theme: &Theme, metrics: Metrics, cx: &Context<FilesPanel>) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let colors = SegmentedControlColors {
        background: color(InterfaceColorKey::Fill),
        border: color(InterfaceColorKey::Fill),
        chosen_background: color(InterfaceColorKey::Background),
        text: color(InterfaceColorKey::TextSecondary),
        chosen_text: color(InterfaceColorKey::Text),
    };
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
            change_scope_segments(cx),
            metrics.secondary(),
            colors,
        ))
}

pub(super) const FOOTER_SELECTOR: &str = "files-panel-footer";

fn panel_footer_text(panel: &FilesPanel, page: PanelPage, cx: &Context<FilesPanel>) -> FooterText {
    let Some(state) = panel.shown_state() else {
        return FooterText::default();
    };
    let workspace = saved_workspace(cx);
    let scope = match page {
        PanelPage::Changes => workspace.map(|it| it.change_scope).unwrap_or_default(),
        _ => ChangeScope::Modified,
    };
    let base = panel
        .worktree
        .as_ref()
        .and_then(|worktree| workspace?.worktree(worktree))
        .and_then(|worktree| git_state::default_branch_of(&worktree.project_id, cx))
        .map(|base| base.short_name.as_str());
    let read = match &state.listing {
        _ if state.listing_failed => ListingRead::Failed,
        Some((listing, changes)) => ListingRead::Read(listing, changes),
        None => ListingRead::Unread,
    };
    footer_text(read, scope, base)
}

fn footer_band(footer: FooterText, theme: &Theme, metrics: Metrics) -> Stateful<Div> {
    let whole = footer.whole();
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let totals = footer.totals.map(|(insertions, deletions)| {
        line_counts(insertions, deletions, true, theme, metrics.caption())
    });
    panel_footer(
        color(InterfaceColorKey::Border),
        color(InterfaceColorKey::TextTertiary),
        metrics,
    )
    .id("files-panel-footer")
    .debug_selector(|| FOOTER_SELECTOR.to_owned())
    .when(!whole.is_empty(), |band| band.reads_as(whole.clone()))
    .with_tooltip(whole)
    .child(SharedString::from(footer.changes))
    .children(totals)
    .children(footer.omissions.map(|omissions| {
        div()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(SharedString::from(omissions))
    }))
}

/// `+N −N` in the git colours; a side at zero is left out unless `shows_zero_sides`.
pub(super) fn line_counts(
    insertions: usize,
    deletions: usize,
    shows_zero_sides: bool,
    theme: &Theme,
    size: f32,
) -> Div {
    let git = |key| theme.interface_color(key, InterfaceSection::Git);
    let (inserted, deleted) = line_count_words(insertions, deletions);
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(LINE_COUNT_GAP))
        .font_family(MONOSPACED_FAMILY)
        .text_size(px(size))
        .when(shows_zero_sides || insertions > 0, |counts| {
            counts.child(
                div()
                    .text_color(git(InterfaceColorKey::Added))
                    .child(SharedString::from(inserted)),
            )
        })
        .when(shows_zero_sides || deletions > 0, |counts| {
            counts.child(
                div()
                    .text_color(git(InterfaceColorKey::Removed))
                    .child(SharedString::from(deleted)),
            )
        })
}

fn file_row(
    index: usize,
    row: &FileTreeRow,
    pending_comments: usize,
    is_shown: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let name_color = match row.emphasis() {
        RowEmphasis::Faint => tertiary,
        RowEmphasis::Quiet => color(InterfaceColorKey::TextSecondary),
        RowEmphasis::Strong => color(InterfaceColorKey::Text),
    };
    let chevron = row
        .is_folder
        .then(|| disclosure_chevron(chevron_turn(row.is_expanded), metrics.small(), tertiary));
    let icon = if row.is_repository {
        Icon::ShippingBox
    } else if row.is_folder {
        Icon::Folder
    } else {
        Icon::Document
    };
    let counts = row
        .lines
        .filter(|&(insertions, deletions)| insertions + deletions > 0)
        .map(|(insertions, deletions)| {
            line_counts(insertions, deletions, false, theme, metrics.badge())
        });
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
        .role(Role::Button)
        .aria_label(spoken_with_pending(&spoken, pending_comments))
        .aria_selected(is_shown)
        .when(row.is_folder, |line| line.aria_expanded(row.is_expanded))
        .with_tooltip(row.path.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_ITEM_GAP))
        .h(px(metrics.pane_row_height()))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_shown, |line| {
            line.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .pl(px(row_leading_inset(row)))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .text_size(px(metrics.secondary()))
        .whitespace_nowrap()
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(CHEVRON_COLUMN_WIDTH))
                .children(chevron),
        )
        .child(row_glyph(icon, tertiary, metrics))
        .child(
            div()
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_middle()
                .text_color(name_color)
                .child(SharedString::from(row.name.clone())),
        )
        .children(row.parent_folder.clone().map(|folder| {
            div()
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_start()
                .text_size(px(metrics.caption()))
                .text_color(tertiary)
                .child(SharedString::from(folder))
        }))
        .when(row.shows_change_dot, |line| {
            line.child(
                div()
                    .flex_none()
                    .size(px(CHANGE_DOT_SIDE))
                    .rounded_full()
                    .bg(theme
                        .interface_color(InterfaceColorKey::Changed, InterfaceSection::Git)
                        .opacity(CHANGE_DOT_OPACITY)),
            )
        })
        .child(div().flex_1())
        .children(review_count_badge(pending_comments, theme, metrics))
        .children(counts)
        .children(
            row.change.map(|kind| {
                change_letter(kind, color(change_letter_fill(is_shown)), theme, metrics)
            }),
        )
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
    if let Some((insertions, deletions)) = row.lines.filter(|(i, d)| i + d > 0) {
        let (inserted, deleted) = line_count_words(insertions, deletions);
        let sides: Vec<f32> = [(insertions, inserted), (deletions, deleted)]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(_, text)| width_of(&text, TextFace::Monospaced, metrics.badge()))
            .collect();
        let gaps = sides.len().saturating_sub(1) as f32 * LINE_COUNT_GAP;
        parts.push(sides.iter().sum::<f32>() + gaps);
    }
    if row.change.is_some() {
        parts.push(change_letter_side(metrics));
    }
    let gaps = (parts.len() - 1) as f32 * ROW_ITEM_GAP;
    row_leading_inset(row) + parts.iter().sum::<f32>() + gaps + SIDEBAR_ROW_SIDE_INSET
}

fn row_leading_inset(row: &FileTreeRow) -> f32 {
    ROW_LEADING_INSET + row.depth as f32 * LEVEL_INDENT
}

fn change_letter_side(metrics: Metrics) -> f32 {
    metrics.body_size() + 3.0
}

/// A file's or folder's glyph, in a column as wide as the sidebar's.
pub(super) fn row_glyph(icon: Icon, color: Hsla, metrics: Metrics) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_center()
        .w(px(metrics.glyph()))
        .child(
            svg()
                .path(icon.path())
                .size(px(metrics.glyph()))
                .text_color(color),
        )
}

/// The square behind a change letter: a shade off the panel, or the panel's
/// own ground on the shown file's row, where the shade met the selection.
fn change_letter_fill(is_on_shown_row: bool) -> InterfaceColorKey {
    match is_on_shown_row {
        true => InterfaceColorKey::Background,
        false => InterfaceColorKey::Fill,
    }
}

/// A, D or M on a square, last in the row so the letters line up down the list.
fn change_letter(kind: ChangeKind, fill: Hsla, theme: &Theme, metrics: Metrics) -> Div {
    let (letter, key) = match kind {
        ChangeKind::Added => ("A", InterfaceColorKey::Added),
        ChangeKind::Deleted => ("D", InterfaceColorKey::Removed),
        ChangeKind::Modified => ("M", InterfaceColorKey::Changed),
    };
    let side = change_letter_side(metrics);
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(CHANGE_LETTER_CORNER_RADIUS))
        .bg(fill)
        .text_size(px(metrics.badge()))
        .font_weight(FontWeight::BOLD)
        .text_color(theme.interface_color(key, InterfaceSection::Git))
        .child(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> FileTreeRow {
        FileTreeRow {
            path: name.to_owned(),
            name: name.to_owned(),
            parent_folder: None,
            depth: 0,
            is_folder: false,
            is_expanded: false,
            is_repository: false,
            change: None,
            lines: None,
            shows_change_dot: false,
            is_ignored: false,
            is_openable: true,
        }
    }

    fn ten_units_a_character(text: &str, _: TextFace, _: f32) -> f32 {
        text.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_rows_width_adds_its_indent_its_parts_and_a_gap_between_each() {
        let metrics = Metrics::new(13.0);
        let plain = row("abc");
        let bare = file_row_width(&plain, 0, metrics, &ten_units_a_character);
        let columns = ROW_LEADING_INSET + CHEVRON_COLUMN_WIDTH + metrics.glyph();
        assert_eq!(
            bare,
            columns + 30.0 + 3.0 * ROW_ITEM_GAP + SIDEBAR_ROW_SIDE_INSET
        );

        let changed = FileTreeRow {
            depth: 2,
            change: Some(ChangeKind::Modified),
            lines: Some((12, 0)),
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
        let row = row("abc");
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
