//! The Search page: the query's field, toggles and paths, then a row per file
//! and its matching lines, or what stands in for them.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, HighlightStyle, Hsla, MouseButton, Role,
    SharedString, Stateful, StyledText, Toggled, Window, div, list, prelude::*, px,
};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_git::TextSearchQuery;
use multishell_ui::appearance::{MONOSPACED_FAMILY, code_font};
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::empty_page::{empty_page, name_in_title};
use multishell_ui::components::field_well::{FieldWell, FieldWellColors, field_well};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::panel_footer::{panel_footer, truncated_footer_text};
use multishell_ui::components::progress_spinner::{MINI_SPINNER_SIDE, named_progress_spinner};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::scroll_bar::MeasuredList;
use multishell_ui::components::spacer::{CUT_FIRST_SHRINK, spacer};
use multishell_ui::components::text_field::{TextFieldColors, kept_selectable_text};
use multishell_ui::components::text_highlight::colored_letters;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET};
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::{TextFace, line_width_in};
use multishell_ui::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};

use super::file_rows::{
    CHEVRON_COLUMN_WIDTH, FOOTER_SELECTOR, ROW_ITEM_GAP, row_glyph, with_scroll_bar,
};
use super::row_menu::RowMenuTarget;
use super::search_rows::{
    HitLine, HitRun, SearchPlaceholder, SearchRow, SearchedFile, search_placeholder,
    search_summary, widest_line_number,
};
use super::{
    FilesPanel, LIST_BOTTOM_INSET, LIST_SIDE_INSET, SEARCH_KEY_CONTEXT, SelectNextHit,
    SelectPreviousHit, field_area,
};
use crate::spoken::{search_file, search_hit};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const TOGGLE_WIDTH: f32 = 22.0;
const TOGGLE_HEIGHT: f32 = 18.0;
const FIELD_GAP: f32 = 6.0;
const FILE_ROW_LEADING_INSET: f32 = 6.0;
const HIT_ROW_LEADING_INSET: f32 = 10.0;
const HIT_ROW_GAP: f32 = 8.0;
/// Kept free before a file's count, beside the row's gaps.
const COUNT_CLEARANCE: f32 = 4.0;
/// How much shorter a matching line is than its file's row.
const HIT_ROW_SHORTFALL: f32 = 2.0;

pub(super) fn search_page(
    panel: &mut FilesPanel,
    theme: &'static Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let shown = panel.worktree.as_ref();
    let Some(state) = shown.and_then(|it| panel.worktrees.get_mut(it)) else {
        return div().flex_1().into_any_element();
    };
    let rows = state.search.rows();
    let search = &state.search;
    let is_searching = search.is_searching();
    let query = search.query.clone();
    let results = search.results();
    let last_line_number = results.map_or(0, |results| widest_line_number(&results.files));
    let summary = results.and_then(search_summary).map(SharedString::from);
    let failure = search.failure().map(|failure| failure.text());
    let placeholder = search_placeholder(
        query.is_empty(),
        failure.is_some(),
        !rows.is_empty(),
        search.is_searching_new_query(),
    );
    let fields = search_fields(panel, &query, failure, theme, metrics, window, cx);
    let body = match placeholder {
        Some(placeholder) => placeholder_view(placeholder, panel, theme, metrics, window, cx),
        None => hit_list(panel, rows, last_line_number, theme, metrics, window, cx),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(fields)
        .child(body)
        .child(search_footer(summary, is_searching, theme, metrics))
        .into_any_element()
}

/// The query's field with its toggles, why git refused it, and the paths' field.
fn search_fields(
    panel: &FilesPanel,
    query: &TextSearchQuery,
    failure: Option<String>,
    theme: &Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> Div {
    let well_colors = FieldWellColors::of(theme, InterfaceSection::FilesPanel);
    let entity = cx.entity();
    let toggle = |label: &'static str,
                  help: String,
                  is_on: bool,
                  is_underlined: bool,
                  flip: fn(&mut TextSearchQuery)| {
        let entity = entity.clone();
        search_toggle(label, help, is_on, is_underlined, theme, metrics)
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(move |_, _, cx| entity.update(cx, |panel, cx| panel.edit_query(flip, cx)))
            .into_any_element()
    };
    let toggles = vec![
        toggle(
            "Aa",
            t!("search-page-match-case"),
            query.matches_case,
            false,
            |query| query.matches_case = !query.matches_case,
        ),
        toggle(
            "wd",
            t!("search-page-whole-word"),
            query.matches_whole_word,
            true,
            |query| query.matches_whole_word = !query.matches_whole_word,
        ),
        toggle(
            ".*",
            t!("search-page-regular-expression"),
            query.is_regular_expression,
            false,
            |query| query.is_regular_expression = !query.is_regular_expression,
        ),
    ];
    let search_well = FieldWell {
        field: panel.search_field.clone(),
        leading_glyph: Some(Icon::MagnifyingGlass),
        clear_label: (!query.text.is_empty()).then(|| t!("search-page-clear").into()),
        clear_takes_keyboard: false,
        accessories: toggles,
        text_size: metrics.secondary(),
    };
    let paths_well = FieldWell {
        field: panel.paths_field.clone(),
        leading_glyph: None,
        clear_label: None,
        clear_takes_keyboard: false,
        accessories: Vec::new(),
        text_size: metrics.caption(),
    };
    let failure = failure.map(|failure| failure_text(failure, theme, metrics, window, cx));
    field_area()
        .flex()
        .flex_col()
        .gap(px(FIELD_GAP))
        .child(
            div()
                .key_context(SEARCH_KEY_CONTEXT)
                .on_action(cx.listener(|panel, _: &SelectNextHit, _, cx| {
                    panel.step_hit(CycleDirection::Next, cx)
                }))
                .on_action(cx.listener(|panel, _: &SelectPreviousHit, _, cx| {
                    panel.step_hit(CycleDirection::Previous, cx);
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
        )
}

fn hit_list(
    panel: &mut FilesPanel,
    rows: Rc<Vec<SearchRow>>,
    last_line_number: usize,
    theme: &'static Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let digits = last_line_number.to_string();
    let width_of = line_width_in(window, MONOSPACED_FAMILY.into());
    let number_width = width_of(&digits, TextFace::Monospaced, metrics.badge()).ceil();
    let kinds: Vec<bool> = rows.iter().map(SearchRow::is_hit).collect();
    panel.follow_search_rows(kinds);
    let entity = cx.entity();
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
                entity.clone(),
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

fn search_footer(
    summary: Option<SharedString>,
    is_searching: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    panel_footer(
        color(InterfaceColorKey::Border),
        color(InterfaceColorKey::TextTertiary),
        metrics,
    )
    .id("search-footer")
    .debug_selector(|| FOOTER_SELECTOR.to_owned())
    .with_tooltip(summary.clone().unwrap_or_default())
    .children(summary.map(|summary| {
        truncated_footer_text(summary.clone())
            .id("search-summary")
            .debug_selector(|| "search-summary".to_owned())
            .reads_as(summary)
    }))
    .when(is_searching, |footer| {
        footer.child(
            named_progress_spinner(
                "search-spinner",
                t!("search-page-searching"),
                theme,
                MINI_SPINNER_SIDE,
            )
            .flex_none(),
        )
    })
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
        ..TextFieldColors::of(theme, InterfaceSection::FilesPanel)
    };
    let key = SharedString::from(format!("search-failure-{failure}"));
    div()
        .debug_selector(|| FAILURE_SELECTOR.to_owned())
        .text_size(px(metrics.caption()))
        .child(kept_selectable_text(key, &failure, colors, window, cx))
}

fn search_toggle(
    label: &'static str,
    help: String,
    is_on: bool,
    is_underlined: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    div()
        .id(label)
        .debug_selector(move || format!("search-toggle {label}"))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(TOGGLE_WIDTH))
        .h(px(TOGGLE_HEIGHT))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .role(Role::CheckBox)
        .aria_label(SharedString::from(help.clone()))
        .aria_toggled(Toggled::from(is_on))
        .with_tooltip(help)
        .font_family(MONOSPACED_FAMILY)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(metrics.caption()))
        .when(is_underlined, |toggle| toggle.underline())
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
    window: &Window,
    cx: &Context<FilesPanel>,
) -> AnyElement {
    let (title, detail) = match placeholder {
        SearchPlaceholder::Prompt => {
            let name = saved_workspace(cx)
                .zip(panel.worktree.as_ref())
                .and_then(|(workspace, id)| Some(display_name(workspace, workspace.worktree(id)?)))
                .unwrap_or_default();
            let name = name_in_title(&name, panel.width, window, cx);
            (
                t!("search-page-prompt", name = name),
                Some(t!("search-page-prompt-detail")),
            )
        }
        SearchPlaceholder::Searching => (t!("search-page-searching"), None),
        SearchPlaceholder::NoMatches => (t!("search-page-no-matches"), None),
    };
    let section = InterfaceSection::FilesPanel;
    let glyph = Icon::MagnifyingGlass;
    empty_page(glyph, title, detail, section, theme, metrics).into_any_element()
}

fn search_row(
    index: usize,
    row: SearchRow,
    number_width: f32,
    theme: &'static Theme,
    metrics: Metrics,
    entity: Entity<FilesPanel>,
) -> Stateful<Div> {
    let row_height = search_row_height(row.is_hit(), metrics);
    let base = div()
        .id(("search-row", index))
        .debug_selector(move || format!("search-row {index}"))
        .h(px(row_height))
        .role(Role::Button)
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS);
    match row {
        SearchRow::File(file) => file_row(base, index, file, theme, metrics, entity),
        SearchRow::Hit(hit) => hit_row(base, index, hit, number_width, theme, metrics, entity),
    }
}

/// Clipped inside the row, whose own clip would cut the ring round it.
fn clipped_row_contents() -> Div {
    div()
        .size_full()
        .flex()
        .flex_row()
        .items_center()
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .whitespace_nowrap()
        .overflow_hidden()
}

fn file_row(
    base: Stateful<Div>,
    index: usize,
    file: SearchedFile,
    theme: &Theme,
    metrics: Metrics,
    entity: Entity<FilesPanel>,
) -> Stateful<Div> {
    let SearchedFile {
        path,
        name,
        folder,
        match_count,
        is_collapsed,
    } = file;
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let spoken = search_file(&name, folder.as_deref(), !is_collapsed, match_count);
    let folder = folder.map(|folder| {
        div()
            .flex_shrink(CUT_FIRST_SHRINK)
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis_start()
            .text_size(px(metrics.caption()))
            .text_color(tertiary)
            .child(SharedString::from(folder))
    });
    let contents = clipped_row_contents()
        .gap(px(ROW_ITEM_GAP))
        .pl(px(FILE_ROW_LEADING_INSET))
        .text_size(px(metrics.secondary()))
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(CHEVRON_COLUMN_WIDTH))
                .child(disclosure_chevron(!is_collapsed, metrics.small(), tertiary)),
        )
        .child(row_glyph(Icon::Document, tertiary, metrics))
        .child(
            div()
                .debug_selector(move || format!("search-file-name {index}"))
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(name)),
        )
        .children(folder)
        .child(spacer(COUNT_CLEARANCE))
        .child(
            div()
                .debug_selector(move || format!("search-match-count {index}"))
                .flex_none()
                .text_size(px(metrics.badge()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(match_count.to_string())),
        );
    base.aria_label(spoken)
        .aria_expanded(!is_collapsed)
        .with_tooltip(path.clone())
        .child(contents)
        .on_mouse_down(MouseButton::Right, {
            let (entity, path) = (entity.clone(), path.clone());
            move |event, _, cx| {
                entity.update(cx, |panel, cx| {
                    let target = RowMenuTarget::File(path.clone());
                    panel.open_row_menu(target, event.position, cx);
                });
            }
        })
        .on_click(move |_, _, cx| {
            entity.update(cx, |panel, cx| panel.toggle_search_file(&path, cx));
        })
}

fn hit_row(
    base: Stateful<Div>,
    index: usize,
    hit: HitLine,
    number_width: f32,
    theme: &Theme,
    metrics: Metrics,
    entity: Entity<FilesPanel>,
) -> Stateful<Div> {
    let HitLine {
        id,
        runs,
        is_selected,
    } = hit;
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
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
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let contents = clipped_row_contents()
        .gap(px(HIT_ROW_GAP))
        .pl(px(HIT_ROW_LEADING_INSET))
        .child(
            div()
                .flex_none()
                .flex()
                .justify_end()
                .w(px(number_width))
                .text_size(px(metrics.badge()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(id.line.to_string())),
        )
        .child(
            div()
                .debug_selector(move || format!("search-hit-text {index}"))
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .sized_text(metrics.caption())
                .text_color(text_color)
                .child(marked),
        )
        .child(spacer(0.0));
    base.aria_label(search_hit(id.line, &text, is_selected))
        .aria_selected(is_selected)
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .font(code_font())
        .child(contents)
        .on_click(move |_, _, cx| {
            entity.update(cx, |panel, cx| {
                if let Some(worktree) = panel.worktree.clone() {
                    panel.open_hit(worktree, id.clone(), cx);
                }
            });
        })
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
                    ..colored_letters(match_text)
                },
            ));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

#[cfg(test)]
mod tests {
    use super::super::search_rows::HitId;
    use super::super::tests::panel_window;
    use super::*;

    #[test]
    fn a_matching_line_is_two_points_shorter_than_its_files_row() {
        let metrics = Metrics::new(13.0);
        assert_eq!(
            search_row_height(false, metrics) - search_row_height(true, metrics),
            2.0
        );
    }

    #[test]
    fn a_matching_line_is_drawn_in_the_font_file_tabs_draw_code_in_by_default() {
        let mut panel = panel_window();
        let line = SearchRow::Hit(HitLine {
            id: HitId {
                path: "a.rs".to_owned(),
                line: 1,
            },
            runs: Vec::new(),
            is_selected: false,
        });
        let entity = panel.window.root(&mut panel.cx).unwrap();
        let theme = multishell_ui::theme::default_theme();

        let mut row = search_row(0, line, 10.0, theme, Metrics::new(13.0), entity);

        let drawn_in = row.text_style();
        let default_font = code_font();
        assert_eq!(drawn_in.font_family, Some(default_font.family));
        assert_eq!(drawn_in.font_features, Some(default_font.features));
    }
}
