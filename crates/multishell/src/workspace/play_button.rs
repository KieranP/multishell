//! The header's play button and its menu: the worktree's actions, each with
//! its run, and the way to the page that lists them. See docs/design/actions.md.

use gpui::{AnyElement, App, Context, div, prelude::*, px};
use multishell_core::model::settings::{KeyCombination, ShortcutPlatform};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_daemon::SessionState;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{ContextMenuItem, MenuAction, dismissing};
use multishell_ui::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_menu_button};
use multishell_ui::components::state_dot::state_dot;
use multishell_ui::icons::Icon;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::Workspace;
use super::header_buttons::{header_menu, toggling};
use crate::agents::short_elapsed_since;
use crate::menus::shortcuts_in_force;
use crate::project_actions::{
    ActionRunState, OfferedAction, OfferedActions, actions_of, can_run_actions_in, run_action,
    run_state,
};
use crate::settings::show_project_actions;
use crate::spoken::state_name;
use crate::tabs::{dot_color_key, dot_kind};
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(crate) const PLAY_BUTTON: &str = "play-actions";
const MARK_DOT_SIZE: f32 = 7.0;
const MENU_GAP: f32 = 4.0;
/// The size the badge is laid out on, smaller than the box its glyph fills.
const BADGED_GLYPH_SIZE: f32 = 13.0;

#[derive(Debug, PartialEq)]
enum PlayMenuRow {
    Action {
        name: String,
        keys: Option<KeyCombination>,
        state: ActionRunState,
    },
    Divider,
    UntrustedHeading,
    Untrusted(String),
    ReviewAndTrust,
    EditActions,
}

fn play_menu_rows(
    offered: OfferedActions,
    state_of: impl Fn(&str) -> ActionRunState,
) -> Vec<PlayMenuRow> {
    let mut rows = Vec::new();
    for group in offered.in_force {
        divide(&mut rows);
        rows.extend(
            group
                .into_iter()
                .map(|OfferedAction { name, keys }| PlayMenuRow::Action {
                    state: state_of(&name),
                    name,
                    keys,
                }),
        );
    }
    let has_untrusted = !offered.untrusted.is_empty();
    if has_untrusted {
        divide(&mut rows);
        rows.push(PlayMenuRow::UntrustedHeading);
        rows.extend(offered.untrusted.into_iter().map(PlayMenuRow::Untrusted));
    }
    divide(&mut rows);
    if has_untrusted {
        rows.push(PlayMenuRow::ReviewAndTrust);
    }
    rows.push(PlayMenuRow::EditActions);
    rows
}

fn divide(rows: &mut Vec<PlayMenuRow>) {
    if !rows.is_empty() {
        rows.push(PlayMenuRow::Divider);
    }
}

/// The dot and words a run has; none for an action with nothing to say.
fn run_mark(state: ActionRunState, now: ContinuousInstant) -> Option<(SessionState, String)> {
    match state {
        ActionRunState::Idle => None,
        ActionRunState::Running { since } => {
            let elapsed = short_elapsed_since(Some(since), now)?;
            let words = t!("project-action-running-for", elapsed = elapsed);
            Some((SessionState::Running, words))
        }
        ActionRunState::Done => Some((SessionState::Done, t!("project-action-done"))),
        ActionRunState::Failed => Some((SessionState::Failed, t!("project-action-failed"))),
    }
}

impl Workspace {
    fn play_menu_rows(&self, worktree: &WorktreeId, cx: &App) -> Vec<PlayMenuRow> {
        let panes = self.panes.read(cx);
        play_menu_rows(actions_of(worktree, cx), |name| {
            run_state(name, worktree, panes, cx)
        })
    }

    pub(super) fn is_action_running(&self, worktree: &WorktreeId, cx: &App) -> bool {
        self.play_menu_rows(worktree, cx).iter().any(|row| {
            matches!(
                row,
                PlayMenuRow::Action {
                    state: ActionRunState::Running { .. },
                    ..
                }
            )
        })
    }

    pub(super) fn play_button(
        &self,
        worktree: &WorktreeId,
        is_action_running: bool,
        cx: &Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let is_open = self.play_menu.as_ref() == Some(worktree);
        let button = glyph_menu_button(
            PLAY_BUTTON,
            Icon::Play,
            t!("actions-play-help"),
            is_open,
            GlyphButtonColors::of(theme, InterfaceSection::Header),
            toggling(worktree, |workspace| &mut workspace.play_menu, cx),
        )
        .relative()
        .when(is_action_running, |button| {
            button
                .aria_value(state_name(Some(SessionState::Running)))
                .child(running_badge(theme))
        });
        let menu = is_open.then(|| {
            let items = self
                .play_menu_rows(worktree, cx)
                .into_iter()
                .map(|row| play_menu_item(row, worktree, cx))
                .collect();
            let close = dismissing(
                worktree.clone(),
                |workspace: &mut Workspace| &mut workspace.play_menu,
                cx,
            );
            header_menu(items, close, appearance).pt(px(MENU_GAP))
        });
        div().relative().child(button).children(menu)
    }
}

fn play_menu_item(row: PlayMenuRow, worktree: &WorktreeId, cx: &App) -> ContextMenuItem {
    let worktree = worktree.clone();
    match row {
        PlayMenuRow::Divider => ContextMenuItem::Separator,
        PlayMenuRow::UntrustedHeading => {
            ContextMenuItem::Heading(t!("actions-untrusted-title").into())
        }
        PlayMenuRow::Untrusted(name) => ContextMenuItem::new(name, |_, _, _| {}).disabled(true),
        PlayMenuRow::ReviewAndTrust => actions_page_item(t!("actions-review-and-trust"), worktree),
        PlayMenuRow::EditActions => actions_page_item(t!("actions-edit"), worktree),
        PlayMenuRow::Action { name, keys, state } => {
            let platform = shortcuts_in_force(cx).platform();
            action_item(name, keys, platform, state, worktree, cx)
        }
    }
}

fn action_item(
    name: String,
    keys: Option<KeyCombination>,
    platform: ShortcutPlatform,
    state: ActionRunState,
    worktree: WorktreeId,
    cx: &App,
) -> ContextMenuItem {
    let label = name.clone();
    let can_run = can_run_actions_in(&worktree, cx);
    let mut item = MenuAction::new(label, move |_, _, cx| {
        let (name, worktree) = (name.clone(), worktree.clone());
        cx.defer(move |cx| run_action(&name, &worktree, cx));
    });
    if let Some((dot, words)) = run_mark(state, ContinuousInstant::now()) {
        let color = cx
            .global::<Appearance>()
            .theme
            .interface_color(dot_color_key(dot), InterfaceSection::States);
        item = item
            .with_mark(state_dot(dot_kind(dot), color, MARK_DOT_SIZE))
            .with_subtitle(words);
    }
    if let Some(keys) = keys {
        item = item.with_keys(keys.label(platform));
    }
    ContextMenuItem::from(item).disabled(!can_run)
}

/// Review and Trust… opens the page too, where the yes is given beside what
/// each action runs.
fn actions_page_item(label: String, worktree: WorktreeId) -> ContextMenuItem {
    ContextMenuItem::new(label, move |_, _, cx| {
        let project = saved_workspace(cx)
            .and_then(|it| it.worktree(&worktree))
            .map(|it| it.project_id.clone());
        if let Some(project) = project {
            cx.defer(move |cx| show_project_actions(&project, cx));
        }
    })
}

/// On the glyph's corner, as a tab's state is on its own.
fn running_badge(theme: &Theme) -> AnyElement {
    let layout = CornerBadgeLayout::on_glyph(BADGED_GLYPH_SIZE, theme.state_dot_scale());
    let state = SessionState::Running;
    let color = theme.interface_color(dot_color_key(state), InterfaceSection::States);
    let badged = with_corner_badge(
        div().size(px(BADGED_GLYPH_SIZE)),
        Some(state_dot(dot_kind(state), color, layout.diameter)),
        layout,
        theme.interface_color(InterfaceColorKey::Background, InterfaceSection::Header),
        None,
    );
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(badged)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn action(name: &str) -> OfferedAction {
        OfferedAction {
            name: name.to_owned(),
            keys: None,
        }
    }

    fn row(name: &str) -> PlayMenuRow {
        PlayMenuRow::Action {
            name: name.to_owned(),
            keys: None,
            state: ActionRunState::Idle,
        }
    }

    #[test]
    fn groups_are_divided_and_the_untrusted_stand_under_their_heading_with_the_way_to_trust_them() {
        let offered = OfferedActions {
            in_force: vec![vec![action("Test")], vec![action("Serve")]],
            untrusted: vec!["Migrate".to_owned()],
        };
        assert_eq!(
            play_menu_rows(offered, |_| ActionRunState::Idle),
            [
                row("Test"),
                PlayMenuRow::Divider,
                row("Serve"),
                PlayMenuRow::Divider,
                PlayMenuRow::UntrustedHeading,
                PlayMenuRow::Untrusted("Migrate".to_owned()),
                PlayMenuRow::Divider,
                PlayMenuRow::ReviewAndTrust,
                PlayMenuRow::EditActions,
            ]
        );
    }

    #[test]
    fn a_project_with_no_actions_offers_the_way_to_add_one_alone() {
        let rows = play_menu_rows(OfferedActions::default(), |_| ActionRunState::Idle);
        assert_eq!(rows, [PlayMenuRow::EditActions]);
    }

    #[test]
    fn a_run_says_how_long_it_has_gone_on_and_how_the_last_one_ended() {
        let now = ContinuousInstant::now();
        let since = now.checked_sub(Duration::from_secs(125)).unwrap();
        let mark = |state| run_mark(state, now);
        assert_eq!(mark(ActionRunState::Idle), None);
        assert_eq!(
            mark(ActionRunState::Running { since }),
            Some((SessionState::Running, "running 2m".to_owned()))
        );
        assert_eq!(
            mark(ActionRunState::Done),
            Some((SessionState::Done, "done".to_owned()))
        );
        assert_eq!(
            mark(ActionRunState::Failed),
            Some((SessionState::Failed, "failed".to_owned()))
        );
    }
}
