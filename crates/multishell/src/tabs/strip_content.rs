//! What a group's strip is drawn from, read once a draw. While it is the same the strip keeps
//! its last drawing, so a pane printing beside it does not draw it again.

use gpui::{AnyElement, App, Context, Window, prelude::*, px};
use multishell_core::model::session::TerminalSession;
use multishell_core::model::settings::ShortcutOverrides;
use multishell_core::model::tabs::TabId;
use multishell_core::shared::layout::SplitAxis;
use multishell_daemon::SessionState;
use multishell_git::ChangeKind;
use multishell_ui::appearance::Appearance;
use multishell_ui::text_width::line_width_in;

use super::drawn_group::{DrawnGroup, StripTab};
use super::strip_layout::fit;
use super::strip_scroll::travelled;
use super::tab_area::TabArea;
use super::tab_menus::OpenTabMenu;
use crate::agents::agent_at_prompt;
use crate::menus::shortcuts_in_force;
use crate::review_comments::{pending_count, pending_count_on};
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// A value the strip reads elsewhere would leave it drawn as it was. The theme and the sizes
/// are not here: a change of either draws the whole window.
#[derive(PartialEq)]
pub(super) struct StripContent {
    pub(super) group: DrawnGroup,
    /// One for each of the group's tabs.
    pub(super) tabs: Vec<TabContent>,
    /// Which group's strip it is, where there are several.
    pub(super) spoken_position: Option<String>,
    pub(super) width: f32,
    /// How far the tabs have scrolled.
    pub(super) travelled: f32,
    pub(super) hovered_split: Option<SplitAxis>,
    pub(super) shortcuts: ShortcutOverrides,
}

#[derive(PartialEq)]
pub(super) struct TabContent {
    pub(super) title: String,
    pub(super) is_hovered: bool,
    pub(super) state: Option<SessionState>,
    /// The agent whose mark it draws: its focused pane's.
    pub(super) agent: Option<String>,
    /// Whether its focused pane is an action's, as its agent is that pane's.
    pub(super) is_action: bool,
    pub(super) change: Option<ChangeKind>,
    pub(super) is_file_gone: bool,
    pub(super) pending_comments: usize,
}

impl TabArea {
    pub(super) fn kept_strip(
        &mut self,
        group: &DrawnGroup,
        spoken_position: Option<String>,
        width: f32,
        window: &Window,
        cx: &mut Context<TabArea>,
    ) -> AnyElement {
        let metrics = cx.global::<Appearance>().metrics;
        let fit = fit(width, group.tabs.len(), metrics);
        let scroll = self.reveal_shown_tab(group, fit, cx.background_executor().now(), cx);
        let content = StripContent {
            group: group.clone(),
            tabs: group
                .tabs
                .iter()
                .map(|tab| self.tab_content(tab, cx))
                .collect(),
            spoken_position,
            width,
            travelled: travelled(&scroll, fit),
            hovered_split: self
                .hovered_split
                .filter(|(hovered, _)| *hovered == group.id)
                .map(|(_, axis)| axis),
            shortcuts: shortcuts_in_force(cx),
        };
        let is_at_rest = self.rename.is_none()
            && self.tab_drag.is_none()
            && !self.slides.is_moving()
            && self.menu != Some(OpenTabMenu::NewTab(group.id));
        let strip = self.strips.entry(group.id).or_default();
        let is_at_rest = is_at_rest && strip.glide.is_none();
        strip.drawing.band(
            px(metrics.tab_height()),
            content,
            is_at_rest,
            |area, content, window, cx| {
                let font = cx.global::<Appearance>().ui_font_family.clone();
                let width_of = line_width_in(window, font);
                let now = cx.background_executor().now();
                area.strip(content, &width_of, now, cx).into_any_element()
            },
            window,
            cx,
        )
    }

    /// The tab in the air through a drag, as GPUI hovers nothing then.
    fn lit_tab(&self, cx: &App) -> Option<TabId> {
        let drag = self.tab_drag.as_ref().filter(|_| cx.has_active_drag());
        drag.map(|drag| drag.tab).or(self.hovered)
    }

    fn tab_content(&self, tab: &StripTab, cx: &App) -> TabContent {
        let content = TabContent {
            title: String::new(),
            is_hovered: self.lit_tab(cx) == Some(tab.id()),
            state: None,
            agent: None,
            is_action: false,
            change: None,
            is_file_gone: false,
            pending_comments: 0,
        };
        match tab {
            StripTab::Terminal(tab) => {
                let pane = tab.focused_session_id;
                let session = saved_workspace(cx).and_then(|workspace| workspace.session(pane));
                let summary = self.panes.read(cx).summary(pane);
                TabContent {
                    title: self.tab_title(tab, cx),
                    state: self.tab_state(tab, cx),
                    agent: agent_at_prompt(summary, session).map(str::to_owned),
                    is_action: session.is_some_and(TerminalSession::is_action),
                    ..content
                }
            }
            StripTab::File { id, title, path } => {
                let view = self.file_tab(*id).map(|view| view.read(cx));
                TabContent {
                    title: title.clone(),
                    change: view.and_then(|view| view.change()),
                    is_file_gone: view.is_some_and(|view| view.is_file_gone()),
                    pending_comments: pending_count_on(path, &self.worktree, cx),
                    ..content
                }
            }
            StripTab::AllChanges { .. } => TabContent {
                title: t!("all-changes-tab-title"),
                pending_comments: pending_count(&self.worktree, cx),
                ..content
            },
        }
    }
}
