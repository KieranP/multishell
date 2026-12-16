//! The Search page: the query's field, toggles and paths, then a row per file
//! and its matching lines, or what stands in for them.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, HighlightStyle, Hsla, MouseButton, Role,
    SharedString, Stateful, StyledText, Window, div, list, prelude::*, px, svg,
};

use super::file_rows::{
    CHEVRON_COLUMN_WIDTH, FOOTER_SELECTOR, ROW_ITEM_GAP, row_glyph, with_scroll_bar,
};
use super::search_rows::{
    HitId, HitRun, SearchPlaceholder, SearchRow, search_placeholder, search_rows, search_summary,
    widest_line_number,
};
use super::{
    FilesPanel, LIST_BOTTOM_INSET, LIST_SIDE_INSET, SEARCH_KEY_CONTEXT, SelectNextHit,
    SelectPreviousHit, field_area,
};
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::field_well::{FieldWell, FieldWellColors, field_well};
use crate::components::panel_footer::panel_footer;
use crate::components::scroll_bar::MeasuredList;
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::text_field::{TextField, TextFieldColors};
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, line_width_in};
use crate::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const TOGGLE_WIDTH: f32 = 22.0;
const TOGGLE_HEIGHT: f32 = 18.0;
const FIELD_GAP: f32 = 6.0;
const HIT_ROW_LEADING_INSET: f32 = 10.0;
const HIT_ROW_GAP: f32 = 8.0;
const PLACEHOLDER_GAP: f32 = 10.0;
const PLACEHOLDER_PADDING: f32 = 24.0;
/// Swift drew a matching line 2 pt shorter than its file's row.
const HIT_ROW_SHORTFALL: f32 = 2.0;
/// As AppKit's mini spinner, which Swift's footer showed while git ran.
const SPINNER_SIDE: f32 = 10.0;

pub(super) fn search_page(
    panel: &mut FilesPanel,
    theme: &'static Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let Some(state) = panel.shown_state() else {
        return div().flex_1().into_any_element();
    };
    let search = &state.search;
    let is_searching = search.is_searching();
    let query = search.query.clone();
    let results = search.results().cloned().unwrap_or_default();
    let failure = search.failure().map(|failure| failure.text());
    let rows = search_rows(&results, &search.collapsed, search.selected.as_ref());
    let placeholder = search_placeholder(
        query.is_empty(),
        failure.is_some(),
        !results.files.is_empty(),
        search.is_searching_new_query(),
    );
    let well_colors = FieldWellColors {
        fill: color(InterfaceColorKey::Fill),
        glyph: color(InterfaceColorKey::TextTertiary),
    };
    let entity = cx.entity();
    let toggle = |label: &'static str,
                  help: String,
                  is_on: bool,
                  flip: fn(&mut multishell_daemon::TextSearchQuery)| {
        let entity = entity.clone();
        search_toggle(label, help, is_on, theme, metrics)
            .on_click(move |_, _, cx| entity.update(cx, |panel, cx| panel.edit_query(flip, cx)))
            .into_any_element()
    };
    let toggles = vec![
        toggle(
            "Aa",
            t!("search-page-match-case"),
            query.matches_case,
            |query| {
                query.matches_case = !query.matches_case;
            },
        ),
        toggle(
            "wd",
            t!("search-page-whole-word"),
            query.matches_whole_word,
            |query| {
                query.matches_whole_word = !query.matches_whole_word;
            },
        ),
        toggle(
            ".*",
            t!("search-page-regular-expression"),
            query.is_regular_expression,
            |query| {
                query.is_regular_expression = !query.is_regular_expression;
            },
        ),
    ];
    let search_well = FieldWell {
        field: panel.search_field.clone(),
        leading_glyph: Some(Icon::MagnifyingGlass),
        clear_label: (!query.text.is_empty()).then(|| t!("search-page-clear").into()),
        accessories: toggles,
        text_size: metrics.secondary(),
    };
    let paths_well = FieldWell {
        field: panel.paths_field.clone(),
        leading_glyph: None,
        clear_label: None,
        accessories: Vec::new(),
        text_size: metrics.caption(),
    };
    let failure = failure.map(|failure| failure_text(failure, theme, metrics, window, cx));
    let fields = field_area()
        .flex()
        .flex_col()
        .gap(px(FIELD_GAP))
        .child(
            div()
                .key_context(SEARCH_KEY_CONTEXT)
                .on_action(cx.listener(|panel, _: &SelectNextHit, _, cx| panel.step_hit(true, cx)))
                .on_action(cx.listener(|panel, _: &SelectPreviousHit, _, cx| {
                    panel.step_hit(false, cx);
                }))
                .child(field_well(
                    "clear-search",
                    search_well,
                    well_colors,
                    metrics,
                )),
        )
        .children(failure)
        .child(
            div()
                .id("search-paths")
                .with_tooltip(t!("search-page-paths-help"))
                .child(field_well(
                    "clear-search-paths",
                    paths_well,
                    well_colors,
                    metrics,
                )),
        );
    let body = match placeholder {
        Some(placeholder) => placeholder_view(placeholder, panel, theme, metrics, cx),
        None => {
            let digits = widest_line_number(&results.files).to_string();
            let width_of = line_width_in(window, MONOSPACED_FAMILY.into());
            let number_width = width_of(&digits, TextFace::Monospaced, metrics.badge()).ceil();
            let kinds: Vec<bool> = rows.iter().map(SearchRow::is_hit).collect();
            panel.follow_search_rows(kinds);
            let rows = Rc::new(rows);
            let list_entity = entity.clone();
            let rows_list = list(panel.search_list.clone(), move |index, _, _| {
                let Some(row) = rows.get(index).cloned() else {
                    return div().into_any_element();
                };
                // A block parent stretches the row to the list's width.
                div()
                    .child(search_row(
                        index,
                        row,
                        number_width,
                        theme,
                        metrics,
                        list_entity.clone(),
                    ))
                    .into_any_element()
            })
            .flex_1()
            .min_h_0()
            .px(px(LIST_SIDE_INSET))
            .pb(px(LIST_BOTTOM_INSET));
            with_scroll_bar(
                rows_list,
                MeasuredList {
                    list: panel.search_list.clone(),
                    row_height: search_row_height(true, metrics),
                },
                SEARCH_SCROLL_BAR,
                theme,
                window,
                cx,
            )
            .into_any_element()
        }
    };
    let summary = search_summary(&results).map(SharedString::from);
    let footer = panel_footer(
        color(InterfaceColorKey::Border),
        color(InterfaceColorKey::TextTertiary),
        metrics,
    )
    .id("search-footer")
    .debug_selector(|| FOOTER_SELECTOR.to_owned())
    .with_tooltip(summary.clone().unwrap_or_default())
    .children(summary)
    .when(is_searching, |footer| {
        footer.child(
            div()
                .id("search-spinner")
                .role(Role::ProgressIndicator)
                .aria_label(t!("search-page-searching"))
                .child(state_dot(
                    StateDotKind::OrbitingArc,
                    color(InterfaceColorKey::TextSecondary),
                    SPINNER_SIDE,
                )),
        )
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(fields)
        .child(body)
        .child(footer)
        .into_any_element()
}

pub(super) const SEARCH_SCROLL_BAR: &str = "search-scroll-bar";
pub(super) const FAILURE_SELECTOR: &str = "search-failure";

/// Why the search failed, to select and copy; each failure starts unselected.
fn failure_text(
    failure: String,
    theme: &Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> Div {
    let text_color = theme.interface_color(InterfaceColorKey::Removed, InterfaceSection::Git);
    let colors = TextFieldColors {
        text: text_color,
        placeholder: text_color,
        selection: theme.interface_color(
            InterfaceColorKey::SelectionBackground,
            InterfaceSection::FilesPanel,
        ),
    };
    let key = SharedString::from(format!("search-failure-{failure}"));
    let text = window.use_keyed_state(ElementId::Name(key), cx, |window, cx| {
        TextField::selectable_text(&failure, colors, window, cx)
    });
    text.update(cx, |text, cx| text.set_colors(colors, cx));
    div()
        .debug_selector(|| FAILURE_SELECTOR.to_owned())
        .text_size(px(metrics.caption()))
        .child(text)
}

fn search_toggle(
    label: &'static str,
    help: String,
    is_on: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    div()
        .id(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(TOGGLE_WIDTH))
        .h(px(TOGGLE_HEIGHT))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .role(Role::CheckBox)
        .aria_label(SharedString::from(help.clone()))
        .aria_selected(is_on)
        .with_tooltip(help)
        .font_family(MONOSPACED_FAMILY)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(metrics.caption()))
        .when(label == "wd", |toggle| toggle.underline())
        .when(is_on, |toggle| {
            toggle
                .bg(color(InterfaceColorKey::SelectionBackground))
                .text_color(color(InterfaceColorKey::Text))
        })
        .when(!is_on, |toggle| {
            toggle.text_color(color(InterfaceColorKey::TextTertiary))
        })
        .child(label)
}

fn placeholder_view(
    placeholder: SearchPlaceholder,
    panel: &FilesPanel,
    theme: &Theme,
    metrics: Metrics,
    cx: &Context<FilesPanel>,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let (title, detail) = match placeholder {
        SearchPlaceholder::Prompt => {
            let name = saved_workspace(cx)
                .zip(panel.worktree.as_ref())
                .and_then(|(workspace, id)| Some(display_name(workspace, workspace.worktree(id)?)))
                .unwrap_or_default();
            (
                t!("search-page-prompt", name = name),
                Some(t!("search-page-prompt-detail")),
            )
        }
        SearchPlaceholder::Searching => (t!("search-page-searching"), None),
        SearchPlaceholder::NoMatches => (t!("search-page-no-matches"), None),
    };
    let glyph_side = metrics.body_size() * 2.0;
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(PLACEHOLDER_GAP))
        .p(px(PLACEHOLDER_PADDING))
        .text_center()
        .child(
            svg()
                .path(Icon::MagnifyingGlass.path())
                .size(px(glyph_side))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            div()
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(title)),
        )
        .children(detail.map(|detail| {
            div()
                .text_size(px(metrics.caption()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(detail))
        }))
        .into_any_element()
}

fn search_row(
    index: usize,
    row: SearchRow,
    number_width: f32,
    theme: &'static Theme,
    metrics: Metrics,
    entity: gpui::Entity<FilesPanel>,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let row_height = search_row_height(row.is_hit(), metrics);
    let row_base = div()
        .id(("search-row", index))
        .flex()
        .flex_row()
        .items_center()
        .h(px(row_height))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .whitespace_nowrap()
        .overflow_hidden();
    match row {
        SearchRow::File {
            path,
            name,
            folder,
            match_count,
            is_collapsed,
        } => row_base
            .role(Role::TreeItem)
            .aria_label(SharedString::from(path.clone()))
            .with_tooltip(path.clone())
            .gap(px(ROW_ITEM_GAP))
            .pl(px(6.0))
            .text_size(px(metrics.secondary()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_center()
                    .w(px(CHEVRON_COLUMN_WIDTH))
                    .child(disclosure_chevron(
                        chevron_turn(!is_collapsed),
                        metrics.small(),
                        tertiary,
                    )),
            )
            .child(row_glyph(Icon::Document, tertiary, metrics))
            .child(
                div()
                    .flex_none()
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(name)),
            )
            .children(folder.map(|folder| {
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis_start()
                    .text_size(px(metrics.caption()))
                    .text_color(tertiary)
                    .child(SharedString::from(folder))
            }))
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .text_size(px(metrics.badge()))
                    .text_color(color(InterfaceColorKey::TextSecondary))
                    .child(SharedString::from(match_count.to_string())),
            )
            .on_mouse_down(MouseButton::Right, {
                let (entity, path) = (entity.clone(), path.clone());
                move |event, _, cx| {
                    entity.update(cx, |panel, cx| {
                        panel.open_row_menu(path.clone(), event.position, cx);
                    });
                }
            })
            .on_click(move |_, _, cx| {
                entity.update(cx, |panel, cx| panel.toggle_search_file(&path, cx));
            }),
        SearchRow::Hit {
            id,
            runs,
            is_selected,
        } => {
            let text_color = if is_selected {
                color(InterfaceColorKey::Text)
            } else {
                color(InterfaceColorKey::TextSecondary)
            };
            let marked = marked_line(
                &runs,
                theme.file_color(FileColorKey::FindMatch),
                color(InterfaceColorKey::Text),
            );
            let HitId { path, line } = id.clone();
            row_base
                .role(Role::Button)
                .aria_label(SharedString::from(format!("{path}:{line}")))
                .gap(px(HIT_ROW_GAP))
                .pl(px(HIT_ROW_LEADING_INSET))
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                .when(is_selected, |row| {
                    row.bg(color(InterfaceColorKey::SelectionBackground))
                })
                .font_family(MONOSPACED_FAMILY)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .justify_end()
                        .w(px(number_width))
                        .text_size(px(metrics.badge()))
                        .text_color(tertiary)
                        .child(SharedString::from(line.to_string())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(metrics.caption()))
                        .text_color(text_color)
                        .child(marked),
                )
                .on_click(move |_, _, cx| {
                    entity.update(cx, |panel, cx| {
                        if let Some(worktree) = panel.worktree.clone() {
                            panel.open_hit(worktree, id.clone(), cx);
                        }
                    });
                })
        }
    }
}

fn search_row_height(is_hit: bool, metrics: Metrics) -> f32 {
    if is_hit {
        metrics.pane_row_height() - HIT_ROW_SHORTFALL
    } else {
        metrics.pane_row_height()
    }
}

/// The line with its matches lit as find lights them in a file tab.
fn marked_line(runs: &[HitRun], tint: Hsla, match_text: Hsla) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for run in runs {
        let start = text.len();
        text.push_str(&run.text);
        if run.is_match {
            highlights.push((
                start..text.len(),
                HighlightStyle {
                    background_color: Some(tint),
                    color: Some(match_text),
                    ..HighlightStyle::default()
                },
            ));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matching_line_is_two_points_shorter_than_its_files_row() {
        let metrics = Metrics::new(13.0);
        assert_eq!(
            search_row_height(false, metrics) - search_row_height(true, metrics),
            2.0
        );
    }
}
