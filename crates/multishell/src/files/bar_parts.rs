//! What the bars of a file tab and of All changes are made of: their face, the
//! counts, the step buttons and the switches.

use gpui::{App, Div, SharedString, Stateful, div, prelude::*, px, svg};
use multishell_core::model::settings::{ChangeScope, FileTabLayout, FileTabRendering};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::{DisabledControl, ScreenReaderText};
use multishell_ui::components::segmented_control::{
    SEGMENT_CORNER_RADIUS, SEGMENT_HEIGHT, Segment, SegmentedControlColors,
    disabled_segmented_control, segment_well, segment_well_width, segmented_control,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{DISABLED_OPACITY, HAIRLINE_THICKNESS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::diff::diff_rows::LineCounts;
use crate::git_state;
use crate::git_state::line_counts::{line_counts, line_counts_in};
use crate::spoken;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

pub(super) const BAR_HEIGHT: f32 = 30.0;
pub(super) const BAR_LEADING: f32 = 12.0;
pub(super) const BAR_TRAILING: f32 = 8.0;
pub(super) const BAR_SPACING: f32 = 6.0;
/// Kept clear between what a bar says and its buttons.
pub(super) const SPACER_WIDTH: f32 = 8.0;
const STEP_GLYPH_SIDE_INSET: f32 = 8.25;

/// The box that draws a chevron as wide as SF Symbols' at `text_size`, measured from 8 to 16 pt.
pub(super) fn chevron_side(text_size: f32) -> f32 {
    text_size + 1.0
}

pub(super) fn empty_bar(theme: &Theme, metrics: Metrics) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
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
        .text_size(px(metrics.secondary()))
        .bg(color(InterfaceColorKey::Background))
        .border_b(px(HAIRLINE_THICKNESS))
        .border_color(color(InterfaceColorKey::Border))
}

/// Spoken in words, as a bar's counts are no part of another label. Faded over a page, which
/// draws none of the changes counted.
pub(super) fn bar_line_counts(
    counts: LineCounts,
    is_faded: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let LineCounts { added, removed } = counts;
    let size = metrics.caption();
    let drawn = if is_faded {
        let faded =
            theme.interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::FileTab);
        line_counts_in([faded; 2], added, removed, false, size)
    } else {
        line_counts(added, removed, false, theme, size)
    };
    div()
        .id("line-counts")
        .debug_selector(|| "line-counts".to_owned())
        .when_some(
            spoken::line_counts(added, removed),
            ScreenReaderText::reads_as,
        )
        .flex_none()
        .child(drawn)
}

/// Branch has something to count against once the project's base is known.
pub(super) fn offers_change_scope(worktree: &WorktreeId, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .is_some_and(|worktree| git_state::default_branch_of(&worktree.project_id, cx).is_some())
}

/// The arrows stepping to the previous and the next change, in one well, each
/// dimmed with none there.
pub(super) fn step_buttons<F: Fn(CycleDirection, &mut App) + Clone + 'static>(
    (can_go_up, can_go_down): (bool, bool),
    theme: &Theme,
    metrics: Metrics,
    on_step: F,
) -> Div {
    let fill = theme.interface_color(InterfaceColorKey::Fill, InterfaceSection::FileTab);
    segment_well(fill)
        .flex_none()
        .child(step_button(
            CycleDirection::Previous,
            can_go_up,
            theme,
            metrics,
            on_step.clone(),
        ))
        .child(step_button(
            CycleDirection::Next,
            can_go_down,
            theme,
            metrics,
            on_step,
        ))
}

pub(super) fn step_buttons_width(metrics: Metrics) -> f32 {
    segment_well_width(&[step_button_width(metrics); 2])
}

fn step_button_width(metrics: Metrics) -> f32 {
    chevron_side(metrics.caption()) + 2.0 * STEP_GLYPH_SIDE_INSET
}

fn step_button<F: Fn(CycleDirection, &mut App) + 'static>(
    direction: CycleDirection,
    is_enabled: bool,
    theme: &Theme,
    metrics: Metrics,
    on_step: F,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let glyph = if is_enabled {
        color(InterfaceColorKey::TextSecondary)
    } else {
        color(InterfaceColorKey::TextTertiary).opacity(DISABLED_OPACITY)
    };
    let (id, icon, label) = match direction {
        CycleDirection::Previous => (
            "previous-change",
            Icon::ChevronUp,
            t!("file-previous-change"),
        ),
        CycleDirection::Next => ("next-change", Icon::ChevronDown, t!("file-next-change")),
    };
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(step_button_width(metrics)))
        .h(px(SEGMENT_HEIGHT))
        .child(
            svg()
                .path(icon.path())
                .size(px(chevron_side(metrics.caption())))
                .text_color(glyph),
        )
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(label.clone()))
        .with_tooltip(label)
        .map(|button| match is_enabled {
            true => button
                .reached_by_tab_alone(SEGMENT_CORNER_RADIUS)
                .on_click(move |_, _, cx| on_step(direction, cx)),
            false => button.reads_as_disabled(),
        })
}

/// In the order a switch and a menu list them.
pub(super) const CHANGE_SCOPES: [ChangeScope; 2] = [ChangeScope::Modified, ChangeScope::Branch];
pub(super) const FILE_TAB_LAYOUTS: [FileTabLayout; 2] =
    [FileTabLayout::Unified, FileTabLayout::Split];
pub(super) const FILE_TAB_RENDERINGS: [FileTabRendering; 2] =
    [FileTabRendering::Source, FileTabRendering::Rendered];

pub(super) fn change_scope_name(scope: ChangeScope) -> String {
    match scope {
        ChangeScope::Modified => t!("files-panel-modified"),
        ChangeScope::Branch => t!("files-panel-branch"),
    }
}

pub(super) fn layout_name(layout: FileTabLayout) -> String {
    match layout {
        FileTabLayout::Unified => t!("file-unified"),
        FileTabLayout::Split => t!("file-split"),
    }
}

pub(super) fn rendering_name(rendering: FileTabRendering) -> String {
    match rendering {
        FileTabRendering::Source => t!("file-source"),
        FileTabRendering::Rendered => t!("file-rendered"),
    }
}

pub(super) fn chosen_change_scope(cx: &App) -> ChangeScope {
    saved_workspace(cx)
        .map(|it| it.change_scope)
        .unwrap_or_default()
}

pub(super) fn chosen_layout(cx: &App) -> FileTabLayout {
    saved_workspace(cx)
        .map(|it| it.file_tab_layout)
        .unwrap_or_default()
}

pub(super) fn chosen_rendering(cx: &App) -> FileTabRendering {
    saved_workspace(cx)
        .map(|it| it.file_tab_rendering)
        .unwrap_or_default()
}

/// Modified and Branch for a switch, the Files panel's included.
pub(crate) fn change_scope_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_change_scope(cx);
    CHANGE_SCOPES
        .into_iter()
        .map(|scope| Segment {
            label: change_scope_name(scope).into(),
            is_chosen: scope == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_change_scope(scope));
            }),
        })
        .collect()
}

pub(super) fn layout_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_layout(cx);
    FILE_TAB_LAYOUTS
        .into_iter()
        .map(|layout| Segment {
            label: layout_name(layout).into(),
            is_chosen: layout == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_file_tab_layout(layout));
            }),
        })
        .collect()
}

pub(super) fn rendering_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_rendering(cx);
    FILE_TAB_RENDERINGS
        .into_iter()
        .map(|rendering| Segment {
            label: rendering_name(rendering).into(),
            is_chosen: rendering == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_file_tab_rendering(rendering));
            }),
        })
        .collect()
}

/// What a bar's switches size their words by.
pub(super) fn switch_text_size(metrics: Metrics) -> f32 {
    metrics.caption()
}

fn bar_switch(
    id: &'static str,
    label: String,
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let colors = SegmentedControlColors::of(theme, InterfaceSection::FileTab);
    let size = switch_text_size(metrics);
    labelled_switch(
        id,
        label,
        segmented_control(id, segments, size, colors, false),
    )
}

fn labelled_switch(id: &'static str, label: String, control: Div) -> Stateful<Div> {
    div()
        .id(id)
        .role(gpui::Role::RadioGroup)
        .aria_label(label)
        .flex_none()
        .child(control)
}

pub(super) fn scope_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let label = t!("files-panel-change-scope");
    bar_switch("file-change-scope", label, segments, theme, metrics)
        .with_tooltip(t!("files-panel-change-scope-help"))
}

pub(super) fn layout_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    bar_switch("file-layout", t!("file-layout"), segments, theme, metrics)
}

/// Over a page, which shows changes in neither layout; kept so the bar keeps its width.
pub(super) fn disabled_layout_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let (id, size) = ("file-layout", switch_text_size(metrics));
    let colors = SegmentedControlColors::disabled(theme, InterfaceSection::FileTab);
    let control = disabled_segmented_control(id, segments, size, colors);
    labelled_switch(id, t!("file-layout"), control)
}

pub(super) fn rendering_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let label = t!("file-rendering");
    bar_switch("file-rendering", label, segments, theme, metrics)
}
