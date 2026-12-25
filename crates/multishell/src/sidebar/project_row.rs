//! A project's row: its chevron, icon and name, which toggle it, and the + for a new worktree.
//! Dimmed where its folder or its host is missing.

use gpui::{
    AnyElement, App, ClickEvent, FontWeight, Hsla, IntoElement, Role, Window, div, prelude::*, px,
    svg,
};
use multishell_daemon::SessionState;
use multishell_ui::appearance::MEDIUM_WEIGHT;
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::progress_spinner::progress_spinner;
use multishell_ui::components::project_icon::{DIMMED_PROJECT_ICON_OPACITY, project_icon};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::state_dot::state_dot;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET, STATE_DOT_DIAMETER,
};
use multishell_ui::picker_glyphs::PickerGlyph;
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::row_metrics::{SIDEBAR_ROW_BUTTON_WIDTH, sidebar_chevron_side};
use crate::hosts::HostState;
use crate::spoken::state_name;
use crate::tabs::{dot_color_key, dot_kind};
use crate::words::t;

const ITEM_GAP: f32 = 6.0;
const CHEVRON_COLUMN_WIDTH: f32 = 10.0;
/// AppKit's mini spinner at 0.7 of its size, inside the icon's slot.
const FETCHING_SPINNER_SIDE: f32 = 7.0;
/// The least room the name leaves before the +.
const SPACER_MIN_WIDTH: f32 = 4.0;
const NEW_WORKTREE_GROUP: &str = "new-worktree";
const ROW_GROUP: &str = "project-row";

/// How a project's row reads, apart from its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ProjectRowLook {
    pub(crate) icon_opacity: f32,
    pub(crate) name_opacity: f32,
    pub(crate) shows_missing_badge: bool,
}

/// `is_reachable` is false for a project whose host is not connected.
pub(crate) fn project_row_look(is_missing: bool, is_reachable: bool) -> ProjectRowLook {
    let is_dimmed = is_missing || !is_reachable;
    ProjectRowLook {
        icon_opacity: if is_dimmed {
            DIMMED_PROJECT_ICON_OPACITY
        } else {
            1.0
        },
        name_opacity: if is_dimmed { 0.5 } else { 1.0 },
        shows_missing_badge: is_missing,
    }
}

/// The most urgent state of the rows collapsed away, named in its tooltip.
pub(super) fn collapsed_state_dot(
    id: impl Into<gpui::ElementId>,
    state: SessionState,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(state_dot(
            dot_kind(state),
            theme.interface_color(dot_color_key(state), InterfaceSection::States),
            STATE_DOT_DIAMETER * theme.state_dot_scale(),
        ))
        .with_tooltip(t!(
            "sidebar-collapsed-state",
            state = state_name(Some(state))
        ))
}

/// The worktree rows carry the dots while they show; the project's row
/// stands in for them only once they are collapsed away.
pub(crate) fn collapsed_state(
    is_expanded: bool,
    state: Option<SessionState>,
) -> Option<SessionState> {
    state.filter(|_| !is_expanded)
}

/// What stands before a project's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProjectRowSlot {
    Fetching,
    CollapsedState(SessionState),
    Icon,
}

pub(crate) fn project_row_slot(
    is_fetching: bool,
    collapsed_state: Option<SessionState>,
) -> ProjectRowSlot {
    match collapsed_state {
        _ if is_fetching => ProjectRowSlot::Fetching,
        Some(state) => ProjectRowSlot::CollapsedState(state),
        None => ProjectRowSlot::Icon,
    }
}

/// What a remote project's row says after its name: its host, and how the
/// connection to it stands until it is up.
pub(crate) fn host_label(host: &str, state: Option<&HostState>) -> String {
    match state {
        Some(HostState::Connected) => host.to_owned(),
        Some(HostState::Installing) => t!("sidebar-host-installing", host = host),
        Some(HostState::Unreachable(_)) => t!("sidebar-host-unreachable", host = host),
        Some(HostState::Connecting) | None => t!("sidebar-host-connecting", host = host),
    }
}

pub(crate) type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A remote project's host and what a click on it does.
pub(crate) struct HostLabel {
    pub(crate) text: String,
    pub(crate) on_click: Option<ClickHandler>,
}

/// What the toggle area shows besides the name and host.
#[derive(Clone)]
pub(crate) struct ToggleFacts {
    pub(crate) is_expanded: bool,
    pub(crate) folder: String,
    pub(crate) is_missing: bool,
    pub(crate) glyph: PickerGlyph,
    pub(crate) tint: Option<usize>,
    pub(crate) slot: ProjectRowSlot,
}

/// The chevron, icon and name, the part of the row a click toggles; the
/// caller adds the toggle, so a slightly missed + never collapses the row.
pub(crate) fn toggle_area(
    id: impl Into<gpui::ElementId>,
    name: String,
    host: Option<HostLabel>,
    look: ProjectRowLook,
    facts: ToggleFacts,
    theme: &Theme,
    metrics: Metrics,
) -> gpui::Stateful<gpui::Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let chevron = disclosure_chevron(
        facts.is_expanded,
        sidebar_chevron_side(metrics),
        color(InterfaceColorKey::TextTertiary),
    );
    let id = id.into();
    let expansion = if facts.is_expanded {
        t!("sidebar-collapse")
    } else {
        t!("sidebar-expand")
    };
    let slot: AnyElement = match facts.slot {
        ProjectRowSlot::Fetching => div()
            .id((id.clone(), "fetching"))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(metrics.project_icon_slot()))
            .child(progress_spinner(theme, FETCHING_SPINNER_SIDE))
            .with_tooltip(t!("sidebar-fetching"))
            .into_any_element(),
        ProjectRowSlot::CollapsedState(state) => {
            collapsed_state_dot((id.clone(), "state"), state, theme)
                .size(px(metrics.project_icon_slot()))
                .into_any_element()
        }
        ProjectRowSlot::Icon => div()
            .id((id.clone(), "icon"))
            .flex_none()
            .child(project_icon(
                facts.glyph,
                look.icon_opacity,
                look.shows_missing_badge,
                facts.tint,
                InterfaceSection::ProjectsPanel,
                theme,
                metrics,
            ))
            .with_tooltip(facts.folder.clone())
            .into_any_element(),
    };
    let name_tooltip = facts
        .is_missing
        .then(|| t!("sidebar-not-reachable", path = facts.folder.clone()));
    div()
        .id(id.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .h_full()
        .min_w_0()
        .child(
            div()
                .id((id.clone(), "chevron"))
                .flex_none()
                .flex()
                .justify_center()
                .w(px(CHEVRON_COLUMN_WIDTH))
                .child(chevron)
                .with_tooltip(expansion),
        )
        .child(slot)
        .child(
            div()
                .id((id, "name"))
                .min_w_0()
                .truncate()
                .text_size(px(metrics.body_size()))
                .font_weight(MEDIUM_WEIGHT)
                .text_color(color(InterfaceColorKey::Text))
                .opacity(look.name_opacity)
                .child(name)
                .when_some(name_tooltip, |name, tooltip| name.with_tooltip(tooltip)),
        )
        .when_some(host, |area, host| {
            let label = div()
                .id("project-host")
                .flex_shrink(1.0)
                .min_w_0()
                .truncate()
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(host.text);
            area.child(match host.on_click {
                Some(on_click) => label.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    on_click(event, window, cx);
                }),
                None => label,
            })
        })
}

/// The row's width with its name and its host's label whole.
pub(super) fn project_row_width(
    name: &str,
    host: Option<&str>,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let name_face = TextFace::Interface(MEDIUM_WEIGHT);
    let mut parts = vec![
        CHEVRON_COLUMN_WIDTH,
        metrics.project_icon_slot(),
        width_of(name, name_face, metrics.body_size()),
    ];
    parts.extend(host.map(|host| {
        let face = TextFace::Interface(FontWeight::NORMAL);
        width_of(host, face, metrics.secondary())
    }));
    parts.extend([SPACER_MIN_WIDTH, SIDEBAR_ROW_BUTTON_WIDTH]);
    let gaps = (parts.len() - 1) as f32 * ITEM_GAP;
    parts.iter().sum::<f32>() + gaps + 2.0 * SIDEBAR_ROW_SIDE_INSET
}

/// The row around `toggle_area`: its sides inset and the + at its end,
/// brighter while the row is pointed at and lit under the pointer itself.
pub(crate) fn project_row(
    toggle_area: impl IntoElement,
    new_worktree_id: impl Into<gpui::ElementId>,
    on_new_worktree: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> gpui::Div {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let resting = color(InterfaceColorKey::TextTertiary);
    let row_lit = color(InterfaceColorKey::TextSecondary);
    let lit = color(InterfaceColorKey::Text);
    let fill = color(InterfaceColorKey::Fill);
    let new_worktree = new_worktree_square(metrics)
        .id(new_worktree_id.into())
        .group(NEW_WORKTREE_GROUP)
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|button| button.bg(fill))
        .role(Role::Button)
        .aria_label(t!("sidebar-new-worktree"))
        .with_tooltip(t!("sidebar-new-worktree"))
        .child(
            new_worktree_glyph(resting, metrics)
                .group_hover(ROW_GROUP, |glyph| glyph.text_color(row_lit))
                .group_hover(NEW_WORKTREE_GROUP, |glyph| glyph.text_color(lit)),
        )
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
        .on_click(on_new_worktree);
    row_around(toggle_area, new_worktree, metrics).group(ROW_GROUP)
}

/// A project's row with nothing in it to press, for a drag to carry.
pub(super) struct ProjectRowPicture {
    pub(super) name: String,
    pub(super) host: Option<String>,
    pub(super) look: ProjectRowLook,
    pub(super) facts: ToggleFacts,
    pub(super) width: f32,
}

impl ProjectRowPicture {
    pub(super) fn drawn(&self, theme: &Theme, metrics: Metrics) -> gpui::Div {
        let host = self.host.clone().map(|text| HostLabel {
            text,
            on_click: None,
        });
        let toggle = toggle_area(
            "dragged-project",
            self.name.clone(),
            host,
            self.look,
            self.facts.clone(),
            theme,
            metrics,
        );
        let glyph = theme.interface_color(
            InterfaceColorKey::TextTertiary,
            InterfaceSection::ProjectsPanel,
        );
        let new_worktree = new_worktree_square(metrics).child(new_worktree_glyph(glyph, metrics));
        row_around(toggle, new_worktree, metrics).w(px(self.width))
    }
}

fn new_worktree_square(metrics: Metrics) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(SIDEBAR_ROW_BUTTON_WIDTH))
        .h(px(SIDEBAR_ROW_BUTTON_WIDTH.min(metrics.row_height())))
}

fn new_worktree_glyph(color: Hsla, metrics: Metrics) -> gpui::Svg {
    svg()
        .path(Icon::Plus.path())
        .size(px(metrics.glyph()))
        .text_color(color)
}

fn row_around(
    toggle_area: impl IntoElement,
    new_worktree: impl IntoElement,
    metrics: Metrics,
) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .h(px(metrics.row_height()))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .child(toggle_area)
        .child(spacer(SPACER_MIN_WIDTH))
        .child(new_worktree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_project_dims_its_icon_and_name_and_badges_the_icon() {
        let missing = project_row_look(true, true);
        assert_eq!((missing.icon_opacity, missing.name_opacity), (0.45, 0.5));
        assert!(missing.shows_missing_badge);
        let present = project_row_look(false, true);
        assert_eq!((present.icon_opacity, present.name_opacity), (1.0, 1.0));
        assert!(!present.shows_missing_badge);
    }

    #[test]
    fn a_project_whose_host_is_not_connected_is_dimmed_without_the_missing_badge() {
        let unreachable = project_row_look(false, false);
        assert_eq!(
            (unreachable.icon_opacity, unreachable.name_opacity),
            (0.45, 0.5)
        );
        assert!(!unreachable.shows_missing_badge);
    }

    #[test]
    fn a_hosts_label_says_how_its_connection_stands_until_it_is_up() {
        assert_eq!(
            host_label("build-box", Some(&HostState::Connected)),
            "build-box"
        );
        assert_eq!(
            host_label("build-box", Some(&HostState::Connecting)),
            "build-box · connecting…"
        );
        assert_eq!(
            host_label("build-box", Some(&HostState::Installing)),
            "build-box · copying Multishell…"
        );
        assert_eq!(
            host_label(
                "build-box",
                Some(&HostState::Unreachable("refused".to_owned()))
            ),
            "build-box · unreachable"
        );
    }

    #[test]
    fn only_a_collapsed_project_shows_its_worktrees_state_in_place_of_its_icon() {
        assert_eq!(
            collapsed_state(false, Some(SessionState::Waiting)),
            Some(SessionState::Waiting)
        );
        assert_eq!(collapsed_state(true, Some(SessionState::Waiting)), None);
    }

    #[test]
    fn a_fetch_spins_over_a_collapsed_projects_dot_which_stands_over_its_icon() {
        let waiting = SessionState::Waiting;
        assert_eq!(
            project_row_slot(true, Some(waiting)),
            ProjectRowSlot::Fetching
        );
        assert_eq!(
            project_row_slot(false, Some(waiting)),
            ProjectRowSlot::CollapsedState(waiting)
        );
        assert_eq!(project_row_slot(false, None), ProjectRowSlot::Icon);
    }
}
