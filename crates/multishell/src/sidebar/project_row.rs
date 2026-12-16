//! A project's row: its chevron, icon and name, which toggle it, and the +
//! that opens the New Worktree sheet. A missing project's icon and name are
//! dimmed, as are those of one whose host is not connected, named after it.

use gpui::{
    AnyElement, App, ClickEvent, FontWeight, Hsla, IntoElement, Role, Window, div, prelude::*, px,
    svg,
};
use multishell_daemon::SessionState;

use crate::components::corner_badge::CornerBadgeLayout;
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::tooltip::WithTooltip;
use crate::hosts::HostState;
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_BUTTON_WIDTH, SIDEBAR_ROW_SIDE_INSET,
    STATE_DOT_DIAMETER,
};
use crate::spoken::state_name;
use crate::tabs::{dot_color_key, dot_kind};
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{ANSI_SLOT_COUNT, InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const ITEM_GAP: f32 = 6.0;
const CHEVRON_COLUMN_WIDTH: f32 = 10.0;
/// The least room the name leaves before the +.
const SPACER_MIN_WIDTH: f32 = 4.0;
const NEW_WORKTREE_GROUP: &str = "new-worktree";
const ROW_GROUP: &str = "project-row";
/// Where the missing badge's corner sits past the icon slot's, as Swift set it.
const MISSING_BADGE_OFFSET: (f32, f32) = (3.0, 2.0);
/// A missing or unreachable project's icon, in the sidebar and the header.
pub(crate) const DIMMED_PROJECT_ICON_OPACITY: f32 = 0.45;

/// How a project's row reads, apart from its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ProjectRowLook {
    pub(crate) icon_opacity: f32,
    pub(crate) name_opacity: f32,
    pub(crate) shows_missing_badge: bool,
    /// A quarter turn down when its worktrees show.
    pub(crate) chevron_turn: f32,
}

/// `is_reachable` is false for a project whose host is not connected.
pub(crate) fn project_row_look(
    is_expanded: bool,
    is_missing: bool,
    is_reachable: bool,
) -> ProjectRowLook {
    let is_dimmed = is_missing || !is_reachable;
    ProjectRowLook {
        icon_opacity: if is_dimmed {
            DIMMED_PROJECT_ICON_OPACITY
        } else {
            1.0
        },
        name_opacity: if is_dimmed { 0.5 } else { 1.0 },
        shows_missing_badge: is_missing,
        chevron_turn: chevron_turn(is_expanded),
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

/// The palette slot a project's icon is tinted with: none for no setting,
/// the `-1` that stands over a repository's, or a slot the theme lacks.
pub(crate) fn icon_tint_slot(setting: Option<i64>) -> Option<usize> {
    let slot = usize::try_from(setting?).ok()?;
    (slot < ANSI_SLOT_COUNT).then_some(slot)
}

/// The SF Symbol names Swift's picker offered that have a drawing here, each
/// hand-drawn after it, as Apple's licence keeps the symbols to its platforms.
pub(crate) const DRAWN_PROJECT_GLYPHS: [(&str, Icon); 25] = [
    ("arrow.triangle.branch", Icon::Branch),
    ("arrow.triangle.merge", Icon::Merge),
    ("bell", Icon::ProjectBell),
    ("bolt", Icon::ProjectBolt),
    ("book", Icon::ProjectBook),
    ("cloud", Icon::ProjectCloud),
    ("cube", Icon::ProjectCube),
    ("doc", Icon::ProjectDoc),
    ("exclamationmark.triangle", Icon::Warning),
    ("flag", Icon::ProjectFlag),
    ("folder", Icon::Folder),
    ("folder.badge.plus", Icon::FolderPlus),
    ("globe", Icon::Globe),
    ("heart", Icon::ProjectHeart),
    ("heart.fill", Icon::ProjectHeartFill),
    ("house", Icon::ProjectHouse),
    ("lock", Icon::Lock),
    ("lock.fill", Icon::Lock),
    ("magnifyingglass", Icon::MagnifyingGlass),
    ("server.rack", Icon::ProjectServer),
    ("shippingbox", Icon::ProjectCube),
    ("square.grid.2x2", Icon::Grid),
    ("star", Icon::ProjectStar),
    ("star.fill", Icon::ProjectStarFill),
    ("tag", Icon::ProjectTag),
];

/// A project's glyph: the drawing for its symbol name, else the folder, as
/// for no glyph, an emoji or a name with no drawing.
pub(crate) fn project_glyph(glyph: Option<&str>) -> Icon {
    let name = glyph.map(str::trim).unwrap_or_default();
    DRAWN_PROJECT_GLYPHS
        .iter()
        .find(|(symbol, _)| *symbol == name)
        .map_or(Icon::Folder, |(_, icon)| *icon)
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

/// The chevron, icon and name, the part of the row a click toggles; the
/// caller adds the toggle, so a slightly missed + never collapses the row.
pub(crate) type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A remote project's host and what a click on it does.
pub(crate) struct HostLabel {
    pub(crate) text: String,
    pub(crate) on_click: Option<ClickHandler>,
}

/// What the toggle area shows besides the name and host.
pub(crate) struct ToggleFacts {
    pub(crate) is_expanded: bool,
    pub(crate) folder: String,
    pub(crate) is_missing: bool,
    pub(crate) glyph: Icon,
    pub(crate) tint: Option<usize>,
    pub(crate) slot: ProjectRowSlot,
}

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
        look.chevron_turn,
        metrics.glyph(),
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
            .child(state_dot(
                StateDotKind::OrbitingArc,
                color(InterfaceColorKey::TextSecondary),
                metrics.badge(),
            ))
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
                .font_weight(FontWeight::MEDIUM)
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
                Some(on_click) => label.cursor_pointer().on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    on_click(event, window, cx);
                }),
                None => label,
            })
        })
}

/// The glyph, in the theme's project colour for `tint`, else as an untinted
/// project's is in `section`; a missing project's under a question mark.
pub(crate) fn project_icon(
    glyph: Icon,
    opacity: f32,
    shows_missing_badge: bool,
    tint: Option<usize>,
    section: InterfaceSection,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let color = |key| theme.interface_color(key, section);
    let slot = px(metrics.project_icon_slot());
    let folder = svg()
        .path(glyph.path())
        .size(px(metrics.pane_glyph_size()))
        .text_color(tint.map_or_else(
            || color(InterfaceColorKey::TextSecondary),
            |slot| theme.project_icon_rgb(slot).into(),
        ))
        .opacity(opacity);
    let badge_side = CornerBadgeLayout::on_glyph(metrics.glyph(), 1.0).diameter;
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(slot)
        .child(folder)
        .when(shows_missing_badge, |icon| {
            icon.child(missing_badge(
                badge_side,
                color(InterfaceColorKey::TextSecondary),
                color(InterfaceColorKey::Background),
            ))
        })
        .into_any_element()
}

fn missing_badge(side: f32, disc: Hsla, mark: Hsla) -> impl IntoElement {
    div()
        .absolute()
        .right(px(-MISSING_BADGE_OFFSET.0))
        .bottom(px(-MISSING_BADGE_OFFSET.1))
        .size(px(side))
        .rounded_full()
        .bg(disc)
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(Icon::QuestionMark.path())
                .size(px(side))
                .text_color(mark),
        )
}

/// The row's width with its name and its host's label whole.
pub(super) fn project_row_width(
    name: &str,
    host: Option<&str>,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let name_face = TextFace::Interface(FontWeight::MEDIUM);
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
    let button_side = SIDEBAR_ROW_BUTTON_WIDTH.min(metrics.row_height());
    let new_worktree = div()
        .id(new_worktree_id.into())
        .group(NEW_WORKTREE_GROUP)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(SIDEBAR_ROW_BUTTON_WIDTH))
        .h(px(button_side))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|button| button.bg(fill))
        .role(Role::Button)
        .aria_label(t!("sidebar-new-worktree"))
        .with_tooltip(t!("sidebar-new-worktree"))
        .child(
            svg()
                .path(Icon::Plus.path())
                .size(px(metrics.glyph()))
                .text_color(resting)
                .group_hover(ROW_GROUP, |glyph| glyph.text_color(row_lit))
                .group_hover(NEW_WORKTREE_GROUP, |glyph| glyph.text_color(lit)),
        )
        .on_click(on_new_worktree);
    div()
        .group(ROW_GROUP)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .h(px(metrics.row_height()))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .child(toggle_area)
        .child(div().flex_1().min_w(px(SPACER_MIN_WIDTH)))
        .child(new_worktree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_project_dims_its_icon_and_name_and_badges_the_icon() {
        let missing = project_row_look(true, true, true);
        assert_eq!((missing.icon_opacity, missing.name_opacity), (0.45, 0.5));
        assert!(missing.shows_missing_badge);
        let present = project_row_look(true, false, true);
        assert_eq!((present.icon_opacity, present.name_opacity), (1.0, 1.0));
        assert!(!present.shows_missing_badge);
    }

    #[test]
    fn a_project_whose_host_is_not_connected_is_dimmed_without_the_missing_badge() {
        let unreachable = project_row_look(true, false, false);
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
    fn a_project_icon_takes_a_palette_slot_and_no_tint_for_minus_one_or_a_slot_past_it() {
        assert_eq!(icon_tint_slot(Some(4)), Some(4));
        assert_eq!(icon_tint_slot(Some(-1)), None);
        assert_eq!(icon_tint_slot(Some(16)), None);
        assert_eq!(icon_tint_slot(None), None);
    }

    #[test]
    fn a_project_glyph_draws_its_symbol_and_anything_without_a_drawing_is_the_folder() {
        assert_eq!(project_glyph(Some(" star.fill ")), Icon::ProjectStarFill);
        assert_eq!(project_glyph(Some("server.rack")), Icon::ProjectServer);
        assert_eq!(project_glyph(Some("tortoise")), Icon::Folder);
        assert_eq!(project_glyph(Some("🚀")), Icon::Folder);
        assert_eq!(project_glyph(None), Icon::Folder);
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

    #[test]
    fn the_chevron_turns_down_while_the_project_is_expanded() {
        assert_eq!(project_row_look(true, false, true).chevron_turn, 0.25);
        assert_eq!(project_row_look(false, false, true).chevron_turn, 0.0);
    }
}
