//! A worktree's row under its project: its state dot, name, git badges, services' glyphs and
//! terminal count. See docs/design/worktrees/sidebar.md.

use gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, Hsla, Role, SharedString, Stateful,
    StyleRefinement, Window, div, prelude::*, px,
};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_ui::components::branch_name::branch_name_text;
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::progress_spinner::progress_spinner;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::MEDIUM_WEIGHT;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET};
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::tabular_digits;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::row_metrics::{SIDEBAR_GLYPH_GAP, leading_glyph_column, worktree_indent};
use super::service_glyphs::service_glyphs;
use super::worktree_row_look::{RowActivity, RowGitState, WorktreeRowLook};
use super::worktree_row_width::{
    COUNT_SIDE_PADDING, COUNT_WEIGHT, NAME_TRAILING_GAP, NARROWEST_COUNT, activity_glyph_side,
    branch_size,
};
use crate::git_state::{GitBadge, GitBadgeForm, git_counts, status_summary};
use crate::session_state_dot::worktree_dot;
use crate::spoken::state_name;
use crate::words::t;
use crate::worktrees::{UpdateStop, stop_help, stop_text};

const COUNT_VERTICAL_PADDING: f32 = 1.0;
/// How far a row's name is held back until the row is selected.
const UNSELECTED_NAME_OPACITY: f32 = 0.85;
const DROP_BORDER_WIDTH: f32 = 2.0;
pub(crate) const NAME_FIELD_SELECTOR: &str = "worktree-name-field";

pub(super) fn name_color(text: Hsla, is_selected: bool) -> Hsla {
    if is_selected {
        text
    } else {
        text.opacity(UNSELECTED_NAME_OPACITY)
    }
}

/// `clear_auto_rename_failure` runs on a click on that warning,
/// `show_modified_files` on one on the git counts, `show_page` on a service's glyph.
pub(super) fn worktree_row(
    id: impl Into<gpui::ElementId>,
    look: WorktreeRowLook,
    clear_auto_rename_failure: impl Fn(&mut App) + 'static,
    show_modified_files: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    show_page: impl Fn(FilesPanelMode, &mut Window, &mut App) + Clone + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let id: gpui::ElementId = id.into();
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let name_has_two_lines = look.custom_name.is_some() || look.name_field.is_some();
    let dimmed = color(InterfaceColorKey::TextTertiary);
    let name_color = name_color(color(InterfaceColorKey::Text), look.is_selected);
    let leaf_color = if name_has_two_lines {
        dimmed
    } else {
        name_color
    };
    let branch = branch_name_text(look.name, dimmed, leaf_color)
        .id((id.clone(), "branch"))
        .text_size(px(branch_size(name_has_two_lines, metrics)))
        .with_tooltip(look.branch.clone());
    let name: AnyElement = match (look.name_field, look.custom_name) {
        (Some(field), _) => div()
            .flex_1()
            .min_w_0()
            .mr(px(NAME_TRAILING_GAP))
            .flex()
            .flex_col()
            .text_size(px(metrics.secondary()))
            .font_weight(MEDIUM_WEIGHT)
            .child(
                div()
                    .debug_selector(|| NAME_FIELD_SELECTOR.to_owned())
                    .child(field),
            )
            .child(branch)
            .into_any_element(),
        (None, Some(custom_name)) => div()
            .id((id.clone(), "name"))
            .flex_1()
            .min_w_0()
            .mr(px(NAME_TRAILING_GAP))
            .flex()
            .flex_col()
            .child(
                div()
                    .truncate()
                    .text_size(px(metrics.secondary()))
                    .font_weight(MEDIUM_WEIGHT)
                    .text_color(name_color)
                    .child(SharedString::from(custom_name)),
            )
            .child(branch)
            .with_tooltip(look.branch)
            .into_any_element(),
        (None, None) => branch.flex_1().mr(px(NAME_TRAILING_GAP)).into_any_element(),
    };
    let row_height = if name_has_two_lines {
        custom_name_row_height(metrics)
    } else {
        metrics.row_height()
    };
    let activities = activity_glyphs(
        &id,
        look.activities,
        clear_auto_rename_failure,
        theme,
        metrics,
    );
    let git_badges = look.fit.git.map(|form| {
        git_badges(
            &id,
            &look.git,
            look.merged_tooltip.clone(),
            form,
            show_modified_files,
            theme,
            metrics,
        )
    });
    let services = look
        .service_words
        .filter(|_| look.fit.shows_services)
        .and_then(|words| service_glyphs(&id, look.services, words, show_page, theme, metrics));
    let count = (look.fit.shows_count && look.terminal_count > 0).then(|| {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .px(px(COUNT_SIDE_PADDING))
            .py(px(COUNT_VERTICAL_PADDING))
            .rounded_full()
            .bg(color(InterfaceColorKey::Fill))
            .sized_text(metrics.badge())
            .font_weight(COUNT_WEIGHT)
            .font_features(tabular_digits())
            .text_color(color(InterfaceColorKey::TextSecondary))
            .child(div().h_0().invisible().child(NARROWEST_COUNT))
            .child(SharedString::from(look.terminal_count.to_string()))
            .id((id.clone(), "count"))
            .with_tooltip(t!("count-terminals", count = look.terminal_count))
    });
    let dot_tooltip = t!(
        "sidebar-kind-and-state",
        kind = look.kind,
        state = state_name(look.state)
    );
    let dot = worktree_dot(look.state, color(InterfaceColorKey::TextTertiary), theme);
    div()
        .id(id.clone())
        .role(Role::Button)
        .aria_label(look.spoken)
        .when_some(look.spoken_hint, |row, hint| row.aria_description(hint))
        .when_some(look.spoken_value, |row, value| row.aria_value(value))
        .aria_selected(look.is_selected)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(row_height))
        .pl(px(worktree_indent(metrics)))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(look.is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .child(
            leading_glyph_column(dot, metrics)
                .id((id, "dot"))
                .with_tooltip(dot_tooltip),
        )
        .child(name)
        .children(activities)
        .children(git_badges.into_iter().flatten())
        .children(services)
        .children(count)
}

/// Puts on the row a dragged tab would move to the selected row's wash and a dashed
/// border, taken from its padding so its content stays where it is.
pub(super) fn drop_target_mark(
    theme: &Theme,
    metrics: Metrics,
) -> impl Fn(StyleRefinement) -> StyleRefinement + Copy + use<> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let (wash, border) = (
        color(InterfaceColorKey::SelectionBackground),
        color(InterfaceColorKey::Selection),
    );
    let width = px(DROP_BORDER_WIDTH);
    let (start, end) = (px(worktree_indent(metrics)), px(SIDEBAR_ROW_SIDE_INSET));
    move |row| {
        row.bg(wash)
            .border(width)
            .border_dashed()
            .border_color(border)
            .pl(start - width)
            .pr(end - width)
    }
}

/// One look for anything under way, the spinner, and one for anything that
/// failed, the warning, so each reads one way.
fn activity_glyphs(
    row: &gpui::ElementId,
    activities: Vec<RowActivity>,
    clear_auto_rename_failure: impl Fn(&mut App) + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> Vec<AnyElement> {
    let failure = theme.interface_color(InterfaceColorKey::Failed, InterfaceSection::States);
    let warning = move || icon_glyph(Icon::Warning, metrics.badge(), failure);
    let mut clear = Some(clear_auto_rename_failure);
    activities
        .into_iter()
        .enumerate()
        .map(|(index, activity)| {
            let side = activity_glyph_side(&activity, metrics);
            let slot = div()
                .id(gpui::ElementId::NamedChild(
                    std::sync::Arc::new(row.clone()),
                    format!("activity-{index}").into(),
                ))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(side));
            match activity {
                RowActivity::Running(text) => slot
                    .child(progress_spinner(theme, side))
                    .role(Role::ProgressIndicator)
                    .aria_label(text.clone())
                    .with_tooltip(text),
                RowActivity::Failed(text) => slot
                    .child(warning())
                    .role(Role::Image)
                    .aria_label(text.clone())
                    .with_tooltip(text),
                RowActivity::AutoRenameFailed(text) => {
                    let slot = slot
                        .child(warning())
                        .role(Role::Button)
                        .aria_label(t!("action-clear-auto-rename-failure"))
                        .with_tooltip(text);
                    match clear.take() {
                        Some(clear) => slot
                            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                clear(cx);
                            }),
                        None => slot,
                    }
                }
            }
            .into_any_element()
        })
        .collect()
}

/// The lock, the merged glyph, then the stop or the counts, each its own child
/// so the row's gap sits between them.
fn git_badges(
    row: &gpui::ElementId,
    git: &RowGitState,
    merged_tooltip: Option<String>,
    form: GitBadgeForm,
    show_modified_files: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> Vec<AnyElement> {
    let panel = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let git_color = |key| theme.interface_color(key, InterfaceSection::Git);
    let glyph = |part: &'static str, icon: Icon, side: f32, color: Hsla, tooltip: String| {
        div()
            .id((row.clone(), part))
            .flex_none()
            .role(Role::Image)
            .aria_label(tooltip.clone())
            .child(icon_glyph(icon, side, color))
            .with_tooltip(tooltip)
            .into_any_element()
    };
    let mut badges = Vec::new();
    if git.is_locked {
        badges.push(glyph(
            "lock",
            Icon::Lock,
            metrics.small(),
            panel(InterfaceColorKey::TextTertiary),
            t!("sidebar-locked"),
        ));
    }
    if git.shows_merged {
        badges.push(glyph(
            "merged",
            Icon::Merge,
            metrics.badge(),
            git_color(InterfaceColorKey::Merged),
            merged_tooltip.unwrap_or_default(),
        ));
    }
    let counts = || {
        let status = git.status.as_ref()?;
        let arrows = panel(InterfaceColorKey::TextSecondary);
        let counts = git_counts(GitBadge::of(status, form)?, arrows, theme, metrics);
        Some((counts, status_summary(status)))
    };
    let stop = git
        .stop
        .map(|stop| (stop_label(stop, theme, metrics), stop_help(stop)));
    if let Some((shown, tooltip)) = stop.or_else(counts) {
        badges.push(
            div()
                .id((row.clone(), "git"))
                .debug_selector({
                    let row = row.clone();
                    move || format!("git-badge {row}")
                })
                .flex_none()
                .child(shown)
                .with_tooltip(tooltip)
                .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    show_modified_files(event, window, cx);
                })
                .into_any_element(),
        );
    }
    badges
}

fn stop_label(stop: UpdateStop, theme: &Theme, metrics: Metrics) -> AnyElement {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(metrics.badge()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.interface_color(InterfaceColorKey::Failed, InterfaceSection::States))
        .child(SharedString::from(stop_text(stop)))
        .into_any_element()
}

/// A renamed worktree's row: its name over its branch.
fn custom_name_row_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 3.2).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rows_name_is_held_back_until_it_is_selected() {
        let text = gpui::hsla(0.0, 0.0, 1.0, 1.0);
        assert_eq!(name_color(text, true), text);
        assert_eq!(name_color(text, false).a, UNSELECTED_NAME_OPACITY);
    }
}
