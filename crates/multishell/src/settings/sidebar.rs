//! The window's sidebar: the search, whose settings, then their pages. A
//! split page lists its parts beneath it while one is open.

use gpui::{
    AnyElement, App, Context, FontWeight, Hsla, Role, SharedString, div, prelude::*, px, relative,
    svg,
};
use multishell_core::model::project::Project;
use multishell_core::model::settings::ShortcutOverrides;
use multishell_core::shared::command_word::CommandWord;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{ContextMenuItem, MenuAction, dismissing};
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::form::card_face;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::TEXT_LINE_HEIGHT;
use multishell_ui::picker_glyphs::picker_glyph;

use super::labels::{glyph, page_title, part_title, tile_color};
use super::location::{SettingsLocation, SettingsPage, SettingsScope, SettingsSection};
use super::page_controls::{MARK_SIZE, pop_up_list};
use super::page_search::{pages_matching, search_terms};
use super::shortcuts::changed_count;
use super::window::{SIDEBAR_KEY_CONTEXT, SettingsView, menu_of};
use crate::account_folders::home_directory;
use crate::menus::shortcuts_in_force;
use crate::projects::project_picker_labels;
use crate::shared_settings::row_settings_in_force;
use crate::spoken;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(super) const SIDEBAR_WIDTH: f32 = 214.0;
const SIDEBAR_INSET: f32 = 10.0;
const SIDEBAR_TOP_INSET: f32 = 42.0;
const SIDEBAR_SPACING: f32 = 8.0;
const WELL_RADIUS: f32 = 7.0;
const SEARCH_GLYPH_SIZE: f32 = 12.0;
const CONTROL_FONT_SIZE: f32 = 12.5;
const PAGE_FONT_SIZE: f32 = 13.0;
const ROW_SIDE_INSET: f32 = 8.0;
const ROW_SPACING: f32 = 8.0;
const ROW_VERTICAL_INSET: f32 = 4.0;
const ROW_RADIUS: f32 = 6.0;
const PAGE_TILE_SIDE: f32 = 20.0;
const PAGE_TILE_RADIUS: f32 = 5.0;
const GLYPH_SIDE: f32 = 13.0;
const PART_INDENT: f32 = ROW_SIDE_INSET + PAGE_TILE_SIDE + ROW_SPACING;
const SCOPE_CARD_RADIUS: f32 = 9.0;
const SCOPE_CARD_INSET: f32 = 8.0;
const SCOPE_TILE_SIDE: f32 = 28.0;
const SCOPE_GLYPH_SIDE: f32 = 16.0;
/// Phosphor leaves more of its box empty than SF Symbols does of a point size.
const SCOPE_PROJECT_GLYPH_SIDE: f32 = 19.0;
const SCOPE_CHEVRON_SIZE: f32 = 13.0;
/// The glyph's own empty side, past the card's inset.
const SCOPE_CHEVRON_OVERHANG: f32 = 1.8;
const SEARCH_SIDE_INSET: f32 = 9.0;
const SEARCH_VERTICAL_INSET: f32 = 6.0;
const NO_RESULTS_GLYPH_SIZE: f32 = 39.0;
const NO_RESULTS_GLYPH_CLEARANCE: f32 = 23.0;
const NO_RESULTS_TEXT_SIZE: f32 = 15.0;
const NO_RESULTS_LINE_HEIGHT: f32 = 20.0;
const NO_RESULTS_TEXT_SPACING: f32 = 5.0;
const NO_RESULTS_SIDE_INSET: f32 = 16.0;
const SCOPE_MENU_ID: &str = "settings-scope";

/// The pages the search leaves listed in the scope shown.
pub(super) fn shown_pages(view: &SettingsView, cx: &App) -> Vec<SettingsPage> {
    let scope = &view.location().scope;
    pages_matching(scope, view.search_text(cx), |page| {
        search_terms(page, scope)
    })
}

pub(super) fn sidebar(
    view: &SettingsView,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let location = view.location().clone();
    let pages = shown_pages(view, cx);
    let overrides = shortcuts_in_force(cx);
    let rows: Vec<AnyElement> = pages
        .iter()
        .flat_map(|page| page_rows(*page, &location, &overrides, colors, cx))
        .collect();
    div()
        .id("settings-sidebar")
        .key_context(SIDEBAR_KEY_CONTEXT)
        .track_focus(view.sidebar_focus())
        .size_full()
        .flex()
        .flex_col()
        .gap(px(SIDEBAR_SPACING))
        .pt(px(SIDEBAR_TOP_INSET))
        .px(px(SIDEBAR_INSET))
        .pb(px(SIDEBAR_INSET))
        .bg(colors.sidebar)
        .child(search_field(view, colors))
        .child(scope_picker(view, &location.scope, colors, cx))
        .child(if rows.is_empty() {
            no_results(view.search_text(cx), colors)
        } else {
            div()
                .id("settings-pages")
                .role(Role::List)
                .aria_label(t!("settings-pages"))
                .reached_by_tab(ROW_RADIUS)
                .flex()
                .flex_col()
                .gap(px(1.0))
                .children(rows)
                .into_any_element()
        })
        .into_any_element()
}

/// Sized and coloured as macOS draws an empty search.
fn no_results(query: &str, colors: SettingsColors) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(px(NO_RESULTS_SIDE_INSET))
        .text_center()
        .text_size(px(NO_RESULTS_TEXT_SIZE))
        .line_height(px(NO_RESULTS_LINE_HEIGHT))
        .text_color(colors.secondary_text)
        .child(
            icon_glyph(
                Icon::MagnifyingGlass,
                NO_RESULTS_GLYPH_SIZE,
                colors.faint_text,
            )
            .mb(px(NO_RESULTS_GLYPH_CLEARANCE)),
        )
        .child(
            read_text(
                "settings-no-results",
                t!("settings-no-results", query = query),
            )
            .w_full()
            .font_weight(FontWeight::BOLD),
        )
        .child(
            read_text("settings-no-results-help", t!("settings-no-results-help"))
                .w_full()
                .pt(px(NO_RESULTS_TEXT_SPACING)),
        )
        .into_any_element()
}

fn search_field(view: &SettingsView, colors: SettingsColors) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(SEARCH_SIDE_INSET))
        .py(px(SEARCH_VERTICAL_INSET))
        .rounded(px(WELL_RADIUS))
        .bg(colors.well)
        .text_size(px(CONTROL_FONT_SIZE))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .child(icon_glyph(
            Icon::MagnifyingGlass,
            SEARCH_GLYPH_SIZE,
            colors.secondary_text,
        ))
        .child(div().flex_1().min_w_0().child(view.search_field().clone()))
        .into_any_element()
}

/// A white glyph centred on a coloured rounded square.
fn tile(
    glyph_path: &'static str,
    color: Hsla,
    side: f32,
    radius: f32,
    glyph_side: f32,
) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(radius))
        .bg(color)
        .child(
            svg()
                .path(glyph_path)
                .size(px(glyph_side))
                .text_color(gpui::white()),
        )
        .into_any_element()
}

/// The card atop the sidebar: All Projects, or a project beside its own icon.
fn scope_picker(
    view: &SettingsView,
    scope: &SettingsScope,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let workspace = saved_workspace(cx);
    let project = match scope {
        SettingsScope::Project(id) => workspace.and_then(|it| it.project(id)),
        SettingsScope::AllProjects => None,
    };
    let name = match (scope, project) {
        (SettingsScope::Project(_), project) => project.map(Project::name).unwrap_or_default(),
        (SettingsScope::AllProjects, _) => t!("settings-all-projects"),
    };
    let general = tile_color(SettingsPage::General);
    let theme = cx.global::<Appearance>().theme;
    let picture = match project {
        Some(project) => {
            let settings = row_settings_in_force(project, cx);
            let tint = settings
                .icon_tint
                .map_or(general, |slot| theme.project_icon_rgb(slot).into());
            tile(
                picker_glyph(settings.icon_glyph).path,
                tint,
                SCOPE_TILE_SIDE,
                WELL_RADIUS,
                SCOPE_PROJECT_GLYPH_SIDE,
            )
        }
        None => tile(
            Icon::SettingsGeneral.path(),
            general,
            SCOPE_TILE_SIDE,
            WELL_RADIUS,
            SCOPE_GLYPH_SIDE,
        ),
    };
    let menu = view.is_menu_open(SCOPE_MENU_ID).then(|| {
        let labels = workspace
            .map(|it| project_picker_labels(&it.projects, home_directory().as_deref()))
            .unwrap_or_default();
        let mut items = vec![scope_item(
            t!("settings-all-projects"),
            SettingsScope::AllProjects,
            scope,
            colors,
            cx,
        )];
        items.push(ContextMenuItem::Separator);
        for project in workspace
            .map(|it| it.projects.as_slice())
            .unwrap_or_default()
        {
            let label = labels
                .get(project.id())
                .cloned()
                .unwrap_or_else(|| project.name());
            let option = SettingsScope::Project(project.id().clone());
            items.push(scope_item(label, option, scope, colors, cx));
        }
        let dismiss = dismissing(SharedString::from(SCOPE_MENU_ID), menu_of, cx);
        div().absolute().top_full().left_0().child(pop_up_list(
            items,
            PAGE_FONT_SIZE,
            colors,
            dismiss,
        ))
    });
    card_face(SCOPE_CARD_RADIUS, colors)
        .id(SCOPE_MENU_ID)
        .debug_selector(|| SCOPE_MENU_ID.to_owned())
        .role(Role::ComboBox)
        .aria_label(t!("settings-scope"))
        .aria_value(name.clone())
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .p(px(SCOPE_CARD_INSET))
        .reached_by_tab(SCOPE_CARD_RADIUS)
        .on_menu_press_or_key(cx.listener(|view, _, _, cx| {
            view.toggle_menu(SCOPE_MENU_ID.into(), cx);
        }))
        .child(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(PAGE_FONT_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text)
                .child(name),
        )
        .child(
            icon_glyph(
                Icon::UpDownChevron,
                SCOPE_CHEVRON_SIZE,
                colors.secondary_text,
            )
            .mr(px(-SCOPE_CHEVRON_OVERHANG)),
        )
        .children(menu)
        .into_any_element()
}

fn scope_item(
    label: String,
    option: SettingsScope,
    shown: &SettingsScope,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> ContextMenuItem {
    let is_shown = option == *shown;
    MenuAction::new(
        label,
        cx.listener(move |view, _, _, cx| {
            view.close_menu();
            view.set_scope(option.clone(), cx);
        }),
    )
    .with_check(is_shown, MARK_SIZE, colors.text)
    .into()
}

/// A page's row, and its parts' while one is open, a Shortcuts part's with
/// its count of changes.
fn page_rows(
    page: SettingsPage,
    location: &SettingsLocation,
    overrides: &ShortcutOverrides,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> Vec<AnyElement> {
    let sections = page.sections(&location.scope);
    let Some(first) = sections.first().copied() else {
        return Vec::new();
    };
    let mut rows = vec![row(
        page_title(page),
        Some(page),
        location.selects(page),
        0,
        first,
        location,
        colors,
        cx,
    )];
    if first.is_part() && location.shows_parts_of(page) {
        for section in sections {
            rows.push(row(
                part_title(*section).unwrap_or_else(|| page_title(page)),
                None,
                location.section == *section,
                changed_count(overrides, *section),
                *section,
                location,
                colors,
                cx,
            ));
        }
    }
    rows
}

/// `changes` is said where the row shows it.
fn spoken_row(title: &str, is_selected: bool, changes: usize) -> String {
    let said = spoken::selectable(title, is_selected);
    match changes {
        0 => said,
        _ => t!("spoken-named", first = said, second = changes.to_string()),
    }
}

/// A page on its coloured tile, or a part in line with the titles above it;
/// `changes` shows at the trailing edge where above zero.
#[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
fn row(
    title: String,
    page: Option<SettingsPage>,
    is_selected: bool,
    changes: usize,
    opens: SettingsSection,
    location: &SettingsLocation,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let text = match (is_selected, page) {
        (true, _) => gpui::white(),
        (false, None) => colors.secondary_text,
        (false, Some(_)) => colors.text,
    };
    let target = SettingsLocation {
        scope: location.scope.clone(),
        section: opens,
    };
    let id = SharedString::from(format!(
        "settings-row-{}-{}",
        opens.control_page().word(),
        page.is_some()
    ));
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(spoken_row(&title, is_selected, changes))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_SPACING))
        .py(px(ROW_VERTICAL_INSET))
        .pl(px(if page.is_some() {
            ROW_SIDE_INSET
        } else {
            PART_INDENT
        }))
        .pr(px(ROW_SIDE_INSET))
        .min_h(px(PAGE_TILE_SIDE + 8.0))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .rounded(px(ROW_RADIUS))
        .when(is_selected, |row| row.bg(colors.accent))
        .when(!is_selected, |row| row.hover(|row| row.bg(colors.well)))
        .on_click(cx.listener(move |view, _, _, cx| view.show(target.clone(), cx)))
        .children(page.map(|page| {
            tile(
                glyph(page).path(),
                tile_color(page),
                PAGE_TILE_SIDE,
                PAGE_TILE_RADIUS,
                GLYPH_SIDE,
            )
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(if page.is_some() {
                    PAGE_FONT_SIZE
                } else {
                    CONTROL_FONT_SIZE
                }))
                .text_color(text)
                .child(title),
        )
        .when(changes > 0, |row| {
            row.child(
                div()
                    .flex_none()
                    .text_size(px(CONTROL_FONT_SIZE))
                    .text_color(text)
                    .child(changes.to_string()),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_says_whether_it_is_open_and_the_changes_it_counts() {
        assert_eq!(spoken_row("Edit", false, 0), "Edit");
        assert_eq!(spoken_row("Edit", true, 2), "Edit, selected, 2");
    }
}
