//! A worktree's row under its project: its state dot, its name in the
//! monospaced face with the part up to the last slash dimmed, its git badges,
//! its services' glyphs and its tab count; and under the selected one, a row per tab. See
//! worktrees/sidebar.md.

use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, FontWeight, Hsla, Role, SharedString, Stateful,
    StyleRefinement, Window, div, prelude::*, px, relative, svg,
};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::{SessionState, WorktreeStatus};

use super::service_glyphs::{service_glyphs, service_glyphs_width};
use crate::appearance::{MEDIUM_WEIGHT, MONOSPACED_FAMILY};
use crate::components::middle_cut_text::middle_cut_text;
use crate::components::progress_spinner::progress_spinner;
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::text_field::TextField;
use crate::components::tooltip::WithTooltip;
use crate::git_state::{GitBadge, GitBadgeForm, GitBadgePart, RowBadgeFit, status_summary};
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_GLYPH_GAP, SIDEBAR_ROW_SIDE_INSET,
    STATE_DOT_DIAMETER, TEXT_LINE_HEIGHT,
};
use crate::services::{ServiceMarks, ServiceWords};
use crate::spoken::state_name;
use crate::tabs::{dot_color_key, dot_kind};
use crate::text_width::{TextFace, TextWidth, tabular_digits};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::worktrees::{
    AutoRenameState, BaseUpdateStep, UpdateStop, step_words, stop_help, stop_text,
};

const COUNT_SIDE_PADDING: f32 = 6.0;
const COUNT_VERTICAL_PADDING: f32 = 1.0;
/// Held beside 9 and 10 alike, so the glyphs before the count stay put.
const NARROWEST_COUNT: &str = "00";
const COUNT_WEIGHT: FontWeight = FontWeight::SEMIBOLD;
/// How far a row's name is held back until the row is selected.
const UNSELECTED_NAME_OPACITY: f32 = 0.85;
const DROP_BORDER_WIDTH: f32 = 2.0;
/// Between a git badge's counts, as Swift's HStack spaced them.
const BADGE_PART_GAP: f32 = 4.0;
/// What a crowded row keeps of its name, in the name's own face, before it
/// drops a badge.
const NAME_KEPT_SAMPLE: &str = "abc…";
/// After a name, besides the gap before the badges.
const NAME_TRAILING_GAP: f32 = 4.0;
/// Stands in for the part of a branch name before its last slash.
const ELIDED_PREFIX: &str = "…/";
pub(crate) const NAME_FIELD_SELECTOR: &str = "worktree-name-field";

/// How much of a branch name a row draws, widest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BranchNameForm {
    Whole {
        prefix: String,
        leaf: String,
    },
    /// `…/leaf`, the prefix given up first since branches share it.
    ElidedPrefix {
        leaf: String,
    },
    /// The leaf alone, cut in its middle where it is still too wide, so
    /// `fix-login-v2` and `-v3` still differ.
    Leaf {
        leaf: String,
    },
}

impl BranchNameForm {
    /// The dimmed part, if any, and the leaf, as a row or card draws them.
    pub(crate) fn into_drawn(self) -> (Option<String>, String) {
        match self {
            BranchNameForm::Whole { prefix, leaf } => (Some(prefix), leaf),
            BranchNameForm::ElidedPrefix { leaf } => (Some(ELIDED_PREFIX.to_owned()), leaf),
            BranchNameForm::Leaf { leaf } => (None, leaf),
        }
    }
}

/// The widest form of `name` that fits `room`, as `width_of` measures it.
pub(crate) fn branch_name_form(
    name: &str,
    room: f32,
    width_of: &dyn Fn(&str) -> f32,
) -> BranchNameForm {
    let (prefix, leaf) = split_branch_name(name);
    let leaf = leaf.to_owned();
    if prefix.is_empty() {
        return BranchNameForm::Leaf { leaf };
    }
    if width_of(name) <= room {
        return BranchNameForm::Whole {
            prefix: prefix.to_owned(),
            leaf,
        };
    }
    if width_of(&format!("{ELIDED_PREFIX}{leaf}")) <= room {
        return BranchNameForm::ElidedPrefix { leaf };
    }
    BranchNameForm::Leaf { leaf }
}

/// The widest form of `name` that `room` fits and the width it is drawn at.
/// A name the user gave is no branch, so a `/` in it parts nothing.
pub(crate) fn fitted_name(
    name: &str,
    is_branch: bool,
    room: f32,
    width_of: &dyn Fn(&str) -> f32,
) -> (BranchNameForm, f32) {
    let form = if is_branch {
        branch_name_form(name, room, width_of)
    } else {
        BranchNameForm::Leaf {
            leaf: name.to_owned(),
        }
    };
    let (prefix, leaf) = form.clone().into_drawn();
    let width = width_of(&format!("{}{leaf}", prefix.unwrap_or_default()));
    // A box a fraction short of its text would cut it.
    (form, width.ceil().min(room).max(0.0))
}

/// A branch in the `form` its room allows, the prefix in a colour of its own.
pub(crate) fn branch_name_text(form: BranchNameForm, prefix_color: Hsla, leaf_color: Hsla) -> Div {
    let (prefix, leaf) = form.into_drawn();
    div()
        .flex()
        .flex_row()
        .min_w_0()
        .overflow_hidden()
        .font_family(MONOSPACED_FAMILY)
        .whitespace_nowrap()
        .children(prefix.map(|prefix| {
            div()
                .flex_none()
                .text_color(prefix_color)
                .child(SharedString::from(prefix))
        }))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_color(leaf_color)
                .child(middle_cut_text(leaf)),
        )
}

/// What runs on a row, or failed there, each drawn at its end with its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowActivity {
    Running(String),
    Failed(String),
    /// A click clears it, its reason read.
    AutoRenameFailed(String),
}

/// A create or remove first, then an update from the base or a crowded row's
/// stop, then Auto Rename, as Swift's row drew them. `stage` is its title and
/// whether it failed.
pub(crate) fn row_activities(
    stage: Option<(String, bool)>,
    base_update: Option<BaseUpdateStep>,
    crowded_stop: Option<String>,
    auto_rename: Option<&AutoRenameState>,
) -> Vec<RowActivity> {
    let mut activities = Vec::new();
    match stage {
        Some((title, true)) => activities.push(RowActivity::Failed(title)),
        Some((title, false)) => activities.push(RowActivity::Running(title)),
        None => {}
    }
    activities.extend(base_update.map(step_words).map(RowActivity::Running));
    activities.extend(crowded_stop.map(RowActivity::Failed));
    match auto_rename {
        Some(AutoRenameState::Running) => {
            activities.push(RowActivity::Running(t!("sidebar-auto-renaming")));
        }
        Some(AutoRenameState::Failed(reason)) => activities.push(RowActivity::AutoRenameFailed(
            t!("sidebar-auto-rename-failed", reason = reason.clone()),
        )),
        None => {}
    }
    activities
}

/// Its name as drawn: the part through the last slash dimmed, the rest not.
pub(crate) fn split_branch_name(name: &str) -> (&str, &str) {
    match name.rfind('/') {
        Some(slash) => name.split_at(slash + 1),
        None => ("", name),
    }
}

/// What the row's git badges show, before the fit decides what stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowGitState {
    pub(crate) is_locked: bool,
    pub(crate) shows_merged: bool,
    /// Said in place of the status's counts.
    pub(crate) stop: Option<UpdateStop>,
    /// `None` until git has answered.
    pub(crate) status: Option<WorktreeStatus>,
}

impl RowGitState {
    /// The stop or the counts in words; `None` for a clean row in sync.
    pub(crate) fn summary(&self) -> Option<String> {
        let counts = || {
            self.status
                .as_ref()
                .filter(|status| !status.is_clean_and_in_sync())
                .map(status_summary)
        };
        self.stop.map(stop_text).or_else(counts)
    }

    /// A row too crowded for its git state keeps a stop, as a warning's words.
    pub(crate) fn crowded_stop(&self, fit: RowBadgeFit) -> Option<String> {
        self.stop.filter(|_| fit.git.is_none()).map(stop_text)
    }
}

pub(crate) struct WorktreeRowLook {
    pub(crate) name: BranchNameForm,
    /// The user's name, drawn over the branch, which drops to a second line.
    pub(crate) custom_name: Option<String>,
    /// Open while the user renames it, over the branch line.
    pub(crate) name_field: Option<Entity<TextField>>,
    pub(crate) branch: String,
    /// `Main worktree`, `Linked worktree`: what the dot's tooltip names.
    pub(crate) kind: String,
    /// The tabs' most urgent state; `None` draws the idle ring.
    pub(crate) state: Option<SessionState>,
    pub(crate) activities: Vec<RowActivity>,
    pub(crate) merged_tooltip: Option<String>,
    pub(crate) spoken: String,
    /// Why Auto Rename failed, too long to be said at every visit.
    pub(crate) spoken_hint: Option<String>,
    /// What an update from the base is doing, so the label stays as it was.
    pub(crate) spoken_value: Option<String>,
    pub(crate) tab_count: usize,
    pub(crate) is_selected: bool,
    pub(crate) git: RowGitState,
    pub(crate) services: ServiceMarks,
    pub(crate) service_words: Option<ServiceWords>,
    pub(crate) fit: RowBadgeFit,
}

/// The width the badges take at `fit`, for the row to pick the widest that
/// leaves its name a few characters. `activity_count` leaves out a crowded
/// stop's warning, which depends on the fit.
pub(crate) fn badges_width(
    git: &RowGitState,
    services: ServiceMarks,
    tab_count: usize,
    activity_count: usize,
    fit: RowBadgeFit,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let glyph_count = activity_count + usize::from(git.crowded_stop(fit).is_some());
    let mut widths = vec![metrics.badge(); glyph_count];
    if let Some(form) = fit.git {
        if git.is_locked {
            widths.push(metrics.small());
        }
        if git.shows_merged {
            widths.push(metrics.badge());
        }
        if let Some(stop) = git.stop {
            let face = TextFace::Interface(FontWeight::SEMIBOLD);
            widths.push(width_of(&stop_text(stop), face, metrics.badge()));
        } else if let Some(badge) = git
            .status
            .as_ref()
            .and_then(|status| GitBadge::of(status, form))
        {
            widths.push(git_counts_width(&badge, metrics, width_of));
        }
    }
    if fit.shows_services && services.count() > 0 {
        widths.push(service_glyphs_width(services, metrics));
    }
    if fit.shows_count && tab_count > 0 {
        let digits = |count: &str| {
            let face = TextFace::InterfaceDigits(COUNT_WEIGHT);
            width_of(count, face, metrics.badge())
        };
        let count = digits(&tab_count.to_string()).max(digits(NARROWEST_COUNT));
        widths.push(count + 2.0 * COUNT_SIDE_PADDING);
    }
    let gaps = widths.len().saturating_sub(1) as f32 * SIDEBAR_GLYPH_GAP;
    widths.iter().sum::<f32>() + gaps
}

/// What a row under a project takes besides what follows its leading glyph:
/// the indent, the glyph, the gap after it and the far inset.
pub(super) fn width_around_glyph(metrics: Metrics) -> f32 {
    metrics.worktree_indent()
        + SIDEBAR_ROW_SIDE_INSET
        + metrics.pane_glyph_size()
        + SIDEBAR_GLYPH_GAP
}

/// What a worktree or pane row of `row_width` has beside its leading glyph.
pub(super) fn width_beside_glyph(row_width: f32, metrics: Metrics) -> f32 {
    row_width - width_around_glyph(metrics)
}

/// The badges and the gap before them, nothing where there are none.
fn badges_and_gap(badges_width: f32) -> f32 {
    if badges_width > 0.0 {
        SIDEBAR_GLYPH_GAP + badges_width
    } else {
        0.0
    }
}

/// The row's width with its names whole and badges `badges_width` wide kept.
pub(super) fn worktree_row_width(
    branch: &str,
    custom_name: Option<&str>,
    badges_width: f32,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let monospaced = |text: &str, size: f32| width_of(text, TextFace::Monospaced, size);
    let names = match custom_name {
        Some(name) => {
            let face = TextFace::Interface(MEDIUM_WEIGHT);
            width_of(name, face, metrics.secondary()).max(monospaced(branch, metrics.badge()))
        }
        None => {
            let (prefix, leaf) = split_branch_name(branch);
            monospaced(prefix, metrics.branch_name()) + monospaced(leaf, metrics.branch_name())
        }
    };
    // `badge_room` sets this much aside even for a shorter name.
    let name_kept = monospaced(NAME_KEPT_SAMPLE, metrics.branch_name());
    width_around_glyph(metrics)
        + names.max(name_kept)
        + NAME_TRAILING_GAP
        + badges_and_gap(badges_width)
}

/// What a row of `row_width` leaves its badges once its name keeps
/// `abc…`, as Swift's row reserved, and the gap before them.
pub(crate) fn badge_room(row_width: f32, metrics: Metrics, width_of: TextWidth) -> f32 {
    let name_kept = width_of(
        NAME_KEPT_SAMPLE,
        TextFace::Monospaced,
        metrics.branch_name(),
    );
    width_beside_glyph(row_width, metrics) - SIDEBAR_GLYPH_GAP - NAME_TRAILING_GAP - name_kept
}

/// What the name has once badges `badges_width` wide are drawn.
pub(crate) fn name_room(row_width: f32, metrics: Metrics, badges_width: f32) -> f32 {
    width_beside_glyph(row_width, metrics) - NAME_TRAILING_GAP - badges_and_gap(badges_width)
}

/// The branch's size: smaller on a line of its own under the user's name or
/// the field for one.
fn branch_size(is_under_name: bool, metrics: Metrics) -> f32 {
    if is_under_name {
        metrics.badge()
    } else {
        metrics.branch_name()
    }
}

/// The widest form of a row's branch its room fits.
pub(super) fn row_branch_form(
    branch: &str,
    is_under_name: bool,
    room: f32,
    metrics: Metrics,
    width_of: TextWidth,
) -> BranchNameForm {
    let size = branch_size(is_under_name, metrics);
    branch_name_form(branch, room, &|text| {
        width_of(text, TextFace::Monospaced, size)
    })
}

fn name_color(text: Hsla, is_selected: bool) -> Hsla {
    if is_selected {
        text
    } else {
        text.opacity(UNSELECTED_NAME_OPACITY)
    }
}

/// `clear_auto_rename_failure` runs on a click on that warning,
/// `show_modified_files` on one on the git counts, `show_page` on a service's glyph.
pub(crate) fn worktree_row(
    id: impl Into<gpui::ElementId>,
    look: WorktreeRowLook,
    clear_auto_rename_failure: impl Fn(&mut gpui::App) + 'static,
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
        metrics.custom_name_row_height()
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
    let count = (look.fit.shows_count && look.tab_count > 0).then(|| {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .px(px(COUNT_SIDE_PADDING))
            .py(px(COUNT_VERTICAL_PADDING))
            .line_height(relative(TEXT_LINE_HEIGHT))
            .rounded_full()
            .bg(color(InterfaceColorKey::Fill))
            .text_size(px(metrics.badge()))
            .font_weight(COUNT_WEIGHT)
            .font_features(tabular_digits())
            .text_color(color(InterfaceColorKey::TextSecondary))
            .child(div().h_0().invisible().child(NARROWEST_COUNT))
            .child(SharedString::from(look.tab_count.to_string()))
            .id((id.clone(), "count"))
            .with_tooltip(t!("count-terminals", count = look.tab_count))
    });
    let dot_tooltip = t!(
        "sidebar-kind-and-state",
        kind = look.kind,
        state = state_name(look.state)
    );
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
        .pl(px(metrics.worktree_indent()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(look.is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .child(
            div()
                .id((id, "dot"))
                .flex_none()
                .flex()
                .justify_center()
                .w(px(metrics.pane_glyph_size()))
                .child(worktree_dot(
                    look.state,
                    theme,
                    color(InterfaceColorKey::TextTertiary),
                ))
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
    let (start, end) = (px(metrics.worktree_indent()), px(SIDEBAR_ROW_SIDE_INSET));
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
    clear_auto_rename_failure: impl Fn(&mut gpui::App) + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> Vec<AnyElement> {
    let side = metrics.badge();
    let failure = theme.interface_color(InterfaceColorKey::Failed, InterfaceSection::States);
    let warning = move || {
        svg()
            .path(Icon::Warning.path())
            .size(px(side))
            .text_color(failure)
    };
    let mut clear = Some(clear_auto_rename_failure);
    activities
        .into_iter()
        .enumerate()
        .map(|(index, activity)| {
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
                        Some(clear) => slot.on_click(move |_, _, cx| {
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
            .child(svg().path(icon.path()).size(px(side)).text_color(color))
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

/// What `git_counts` draws `badge` across.
pub(crate) fn git_counts_width(badge: &GitBadge, metrics: Metrics, width_of: TextWidth) -> f32 {
    let parts: Vec<f32> = badge
        .0
        .iter()
        .map(|(_, text)| {
            width_of(
                text,
                TextFace::InterfaceDigits(MEDIUM_WEIGHT),
                metrics.badge(),
            )
        })
        .collect();
    let gaps = parts.len().saturating_sub(1) as f32 * BADGE_PART_GAP;
    parts.iter().sum::<f32>() + gaps
}

/// The line counts in git's colours, the arrows in `arrows`.
pub(crate) fn git_counts(
    badge: GitBadge,
    arrows: Hsla,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let git_color = |key| theme.interface_color(key, InterfaceSection::Git);
    let parts = badge.0.into_iter().map(|(part, text)| {
        let color = match part {
            GitBadgePart::Insertions => git_color(InterfaceColorKey::Added),
            GitBadgePart::Deletions => git_color(InterfaceColorKey::Removed),
            GitBadgePart::UnscoredFiles => git_color(InterfaceColorKey::Changed),
            GitBadgePart::Ahead | GitBadgePart::Behind => arrows,
        };
        div().text_color(color).child(SharedString::from(text))
    });
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(BADGE_PART_GAP))
        .whitespace_nowrap()
        .text_size(px(metrics.badge()))
        .font_weight(MEDIUM_WEIGHT)
        .font_features(tabular_digits())
        .children(parts)
        .into_any_element()
}

fn worktree_dot(state: Option<SessionState>, theme: &Theme, idle: Hsla) -> AnyElement {
    let diameter = STATE_DOT_DIAMETER * theme.state_dot_scale();
    match state {
        None => state_dot(StateDotKind::Ring, idle, diameter),
        Some(state) => state_dot(
            dot_kind(state),
            theme.interface_color(dot_color_key(state), InterfaceSection::States),
            diameter,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_running_or_failed_comes_before_auto_rename_at_the_rows_end() {
        let failed = AutoRenameState::Failed("no name".to_owned());
        assert_eq!(
            row_activities(
                Some(("Running git worktree add…".to_owned(), false)),
                None,
                None,
                Some(&failed)
            ),
            [
                RowActivity::Running("Running git worktree add…".to_owned()),
                RowActivity::AutoRenameFailed(
                    "Auto Rename failed: no name\nClick to clear.".to_owned()
                ),
            ]
        );
        assert_eq!(
            row_activities(
                Some(("The post-create hook failed".to_owned(), true)),
                None,
                None,
                None
            ),
            [RowActivity::Failed(
                "The post-create hook failed".to_owned()
            )]
        );
        assert!(row_activities(None, None, None, None).is_empty());
    }

    #[test]
    fn a_running_auto_rename_says_it_is_asking_the_agent() {
        assert_eq!(
            row_activities(None, None, None, Some(&AutoRenameState::Running)),
            [RowActivity::Running(
                "Auto Rename is asking the agent for a name".to_owned()
            )]
        );
    }

    #[test]
    fn an_update_from_the_base_names_its_step_before_auto_rename() {
        let running = AutoRenameState::Running;
        let activities = row_activities(None, Some(BaseUpdateStep::Fetching), None, Some(&running));
        assert_eq!(
            activities[0],
            RowActivity::Running("Fetching the base".to_owned())
        );
        assert_eq!(activities.len(), 2);
    }

    fn stopped() -> RowGitState {
        RowGitState {
            stop: Some(UpdateStop {
                method: multishell_daemon::worktrees::UpdateMethod::Rebase,
                conflicts: 2,
            }),
            status: Some(WorktreeStatus {
                changed_files: 2,
                insertions: 9,
                ..WorktreeStatus::default()
            }),
            ..RowGitState::default()
        }
    }

    const CROWDED: RowBadgeFit = RowBadgeFit {
        shows_count: false,
        shows_services: false,
        git: None,
    };

    #[test]
    fn a_stop_is_spoken_in_place_of_the_counts_even_with_nothing_changed() {
        let counts = RowGitState {
            stop: None,
            ..stopped()
        };
        let unchanged = RowGitState {
            status: Some(WorktreeStatus::default()),
            ..stopped()
        };

        assert_eq!(counts.summary().as_deref(), Some("+9 −0"));
        assert_eq!(
            stopped().summary().as_deref(),
            Some("Rebasing · 2 conflicts")
        );
        assert_eq!(unchanged.summary(), stopped().summary());
    }

    #[test]
    fn a_row_too_crowded_for_its_stop_keeps_it_as_a_warning_before_auto_rename() {
        let roomy = RowBadgeFit {
            git: Some(GitBadgeForm::Essentials),
            ..CROWDED
        };
        assert_eq!(stopped().crowded_stop(roomy), None);
        assert_eq!(RowGitState::default().crowded_stop(CROWDED), None);

        let updating = Some(BaseUpdateStep::Checking);
        let running = AutoRenameState::Running;
        let crowded = stopped().crowded_stop(CROWDED);
        let activities = row_activities(None, updating, crowded, Some(&running));

        assert_eq!(activities.len(), 3);
        assert_eq!(
            activities[1],
            RowActivity::Failed("Rebasing · 2 conflicts".to_owned())
        );
    }

    #[test]
    fn a_crowded_stops_warning_is_counted_in_the_width_its_badges_take() {
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let width = |git: &RowGitState| {
            let no_services = ServiceMarks::default();
            badges_width(git, no_services, 0, 0, CROWDED, metrics, &|_, _, _| 99.0)
        };

        assert_eq!(width(&stopped()), metrics.badge());
        assert_eq!(width(&RowGitState::default()), 0.0);
    }

    #[test]
    fn a_count_of_one_digit_takes_the_width_of_two_and_three_take_their_own() {
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let fit = RowBadgeFit {
            shows_count: true,
            ..CROWDED
        };
        let width = |tab_count| {
            let (git, services) = (RowGitState::default(), ServiceMarks::default());
            badges_width(&git, services, tab_count, 0, fit, metrics, &|text, _, _| {
                text.len() as f32 * 7.0
            })
        };

        assert_eq!(width(9), 26.0);
        assert_eq!(width(10), width(9));
        assert_eq!(width(100), 33.0);
    }

    #[test]
    fn a_rows_name_is_held_back_until_it_is_selected() {
        let text = gpui::hsla(0.0, 0.0, 1.0, 1.0);
        assert_eq!(name_color(text, true), text);
        assert_eq!(name_color(text, false).a, UNSELECTED_NAME_OPACITY);
    }

    #[test]
    fn a_cramped_branch_name_gives_up_its_prefix_then_cuts_its_leaf_in_the_middle() {
        let width = |text: &str| text.chars().count() as f32 * 10.0;
        let form = |name, room| branch_name_form(name, room, &width);
        assert_eq!(
            form("feature/search", 140.0),
            BranchNameForm::Whole {
                prefix: "feature/".to_owned(),
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 139.0),
            BranchNameForm::ElidedPrefix {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 79.0),
            BranchNameForm::Leaf {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("main", 10.0),
            BranchNameForm::Leaf {
                leaf: "main".to_owned()
            }
        );
    }

    #[test]
    fn a_branch_under_a_custom_name_gives_up_its_prefix_too_but_at_its_smaller_size() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let whole_when_small = 14.0 * metrics.badge();
        let drawn = |is_under_name, room| {
            row_branch_form("feature/search", is_under_name, room, metrics, &width_of)
                .into_drawn()
                .0
        };
        assert_eq!(drawn(true, whole_when_small).as_deref(), Some("feature/"));
        assert_eq!(drawn(false, whole_when_small).as_deref(), Some("…/"));
        assert_eq!(drawn(true, whole_when_small - 1.0).as_deref(), Some("…/"));
    }

    #[test]
    fn a_name_keeps_room_for_abc_and_an_ellipsis_in_its_own_face_before_a_badge_drops() {
        let width_of = |text: &str, face: TextFace, _: f32| match face {
            TextFace::Monospaced => text.chars().count() as f32 * 10.0,
            TextFace::Interface(_) | TextFace::InterfaceDigits(_) => {
                text.chars().count() as f32 * 5.0
            }
        };
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let wide = badge_room(400.0, metrics, &width_of);
        let room_without_name = 400.0
            - metrics.worktree_indent()
            - SIDEBAR_ROW_SIDE_INSET
            - metrics.pane_glyph_size()
            - 2.0 * SIDEBAR_GLYPH_GAP
            - NAME_TRAILING_GAP;
        assert_eq!(wide, room_without_name - 40.0);
    }

    #[test]
    fn a_row_at_its_own_width_draws_its_whole_name_and_every_badge_and_no_narrower_one_does() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let badges = 60.0;
        for name in ["feature/search", "main", "a"] {
            let draws_whole = |row_width: f32| {
                let name_width =
                    |text: &str| width_of(text, TextFace::Monospaced, metrics.branch_name());
                let room = name_room(row_width, metrics, badges);
                badge_room(row_width, metrics, &width_of) >= badges && name_width(name) <= room
            };

            let width = worktree_row_width(name, None, badges, metrics, &width_of);

            assert!(draws_whole(width), "{name}");
            assert!(!draws_whole(width - 1.0), "{name}");
        }
    }

    #[test]
    fn a_renamed_row_is_as_wide_as_the_longer_of_its_name_and_the_branch_under_it() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let width = |branch: &str, name: &str| {
            worktree_row_width(branch, Some(name), 0.0, metrics, &width_of)
        };
        let around = width_around_glyph(metrics) + NAME_TRAILING_GAP;

        assert_eq!(
            width("main", "A longer name"),
            around + 13.0 * metrics.secondary()
        );
        assert_eq!(
            width("feature/a-long-branch", "Short"),
            around + 21.0 * metrics.badge()
        );
    }

    #[test]
    fn a_branch_name_is_dimmed_through_its_last_slash() {
        assert_eq!(
            split_branch_name("fix/parser-crash"),
            ("fix/", "parser-crash")
        );
        assert_eq!(split_branch_name("kp/fix/x"), ("kp/fix/", "x"));
        assert_eq!(split_branch_name("main"), ("", "main"));
    }
}
