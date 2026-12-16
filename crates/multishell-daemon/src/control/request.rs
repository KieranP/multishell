//! A request from the command line, one JSON line in an envelope carrying the
//! protocol version. Swift's enum spelling, `{"selectTab":{"id":…}}`, is the
//! wire format; cases are only ever added.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::control_key::ControlKey;
use super::session_report::{SessionStateReport, bounded_report};
use super::wire_uuid;
use crate::git::{TextSearchQuery, UpdateMethod};
use multishell_core::model::review_comment::DiffSide;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::files_panel::ServicePage;
use multishell_core::shared::json::socket_line;
use multishell_core::shared::layout::{ProjectPlacement, SplitAxis, TabPlacement};

/// What the helper names its requests by; a request from a newer one is not
/// read, its cases possibly meaning something else by now.
pub const CONTROL_PROTOCOL_VERSION: u32 = 1;

/// The requests this build answers. Each step adds those its views need.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlRequest {
    Info {},
    /// Rust's own: what a second copy asks of the running one before it quits.
    BringForward {},
    Quit {
        force: bool,
    },
    /// The main window's content, in points.
    ResizeWindow {
        width: f64,
        height: f64,
    },
    SetFullScreen {
        on: bool,
    },
    /// The sidebar's or the Files panel's width, in points, as its edge's drag sets it.
    SetPanelWidth {
        #[serde(rename = "_0")]
        panel: ResizablePanel,
        width: f64,
    },
    /// The main window as drawn, or one pane, as a PNG.
    Screenshot {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "wire_uuid::optional"
        )]
        pane: Option<Uuid>,
    },
    NewTab {
        #[serde(rename = "_0")]
        order: NewTabOrder,
    },
    SelectTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// Every worktree's tabs and panes, or one's by its control id.
    ListTabs {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
    },
    DescribeTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// No title hands it back to the shell.
    RenameTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    DescribePane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A pane's find bar, answered with the pane described.
    FindInPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        action: FindBarAction,
    },
    /// Keystrokes, not a paste, so a shell runs the line where Return follows.
    TypeIntoPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        text: String,
        #[serde(rename = "pressingReturn")]
        pressing_return: bool,
    },
    PasteIntoPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        text: String,
    },
    PressKeys {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        keys: Vec<ControlKey>,
    },
    /// The text on the pane's screen, or of every line it keeps.
    ReadPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        #[serde(rename = "includingScrollback")]
        including_scrollback: bool,
    },
    ClearPaneState {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    ClearTabState {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    ClearWorktreeState {
        id: String,
    },
    /// Every setting, or the one `key` names.
    ReadGlobalSettings {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    WriteGlobalSetting {
        key: String,
        value: String,
    },
    /// Every one of the project's own settings, or the one `key` names.
    ReadProjectSettings {
        project: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    WriteProjectSetting {
        project: String,
        key: String,
        value: String,
    },
    ListProjects {},
    /// Nothing on disk goes. Refused while an agent in it works, bar `force`.
    RemoveProject {
        id: String,
        force: bool,
    },
    MoveProject {
        id: String,
        placement: ProjectPlacement,
        anchor: String,
    },
    SetProjectExpanded {
        id: String,
        expanded: bool,
    },
    SetHiddenSectionExpanded {
        id: String,
        expanded: bool,
    },
    /// Answered once git has listed its worktrees again.
    RefreshProject {
        id: String,
    },
    /// The sidebar's rows as drawn.
    ListSidebar {},
    /// As typed in the sidebar's field; empty closes it.
    FilterSidebar {
        text: String,
    },
    /// An absolute path; the app finds the repository's main worktree. On
    /// `host`, as ssh names it, where given; else on the asking helper's host.
    AddProject {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
    },
    /// Answered once its worktrees and merges are read again.
    FetchProject {
        id: String,
    },
    /// Every worktree, or one project's by its control id.
    ListWorktrees {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    NewWorktree {
        #[serde(rename = "_0")]
        order: NewWorktreeOrder,
    },
    RemoveWorktree {
        #[serde(rename = "_0")]
        order: WorktreeRemovalOrder,
    },
    /// Answered once git is done. What its menu item would ask about is refused.
    UpdateWorktree {
        #[serde(rename = "_0")]
        order: WorktreeUpdateOrder,
    },
    DescribeWorktree {
        id: String,
    },
    /// No name hands the row back to the branch.
    RenameWorktree {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    SelectWorktree {
        id: String,
    },
    /// Answered once the run has started; its name lands later.
    AutoRenameWorktree {
        id: String,
    },
    SetWorktreeHidden {
        id: String,
        hidden: bool,
    },
    /// Its actions as its play button lists them, those waiting on trust too.
    ListActions {
        worktree: String,
    },
    /// `restart` ends what still runs in the action's tab rather than asking,
    /// a working agent only where `force` says so too.
    RunAction {
        worktree: String,
        name: String,
        restart: bool,
        force: bool,
    },
    /// Splits the pane named, else the tab's focused one, else the one in view.
    SplitPane {
        #[serde(rename = "_0")]
        order: SplitPaneOrder,
    },
    SelectPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    ClosePane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        force: bool,
    },
    CloseTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        force: bool,
    },
    MoveTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        placement: TabPlacement,
        #[serde(with = "wire_uuid")]
        anchor: Uuid,
    },
    MoveTabToNewGroup {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A terminal tab onto another worktree's row, shells and all.
    MoveTabToWorktree {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        worktree: String,
    },
    /// A worktree's groups' shares of the width, left to right.
    ResizeGroups {
        worktree: String,
        shares: Vec<f64>,
    },
    /// The shares of the split at `path` down the tab's pane tree, `[]` its root.
    ResizeSplit {
        #[serde(with = "wire_uuid")]
        tab: Uuid,
        path: Vec<usize>,
        shares: Vec<f64>,
    },
    /// Made or turned to, without switching to its worktree.
    OpenAllChangesTab {
        worktree: String,
    },
    /// `path` is relative to the worktree, opened as a click on its Files row would.
    OpenFileTab {
        worktree: String,
        path: String,
    },
    /// A file or All changes tab's arrow on its bar, as a click would take it.
    StepToChange {
        #[serde(with = "wire_uuid")]
        tab: Uuid,
        direction: CycleDirection,
    },
    /// A file or All changes tab's find bar, answered with the tab described.
    FindInFileTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        action: FindBarAction,
    },
    /// The Agents Dashboard as built for drawing, whether or not it is up.
    ListBoard {},
    /// View > Enable Debug Tools.
    SetDebugTools {
        enabled: bool,
    },
    /// Debug Info over the panes, or the panes back.
    SetDebugInfo {
        shown: bool,
    },
    /// The newest `last` the debug tools took, oldest first.
    DebugSamples {
        last: usize,
    },
    /// The newest `last` summed up.
    DebugSummary {
        last: usize,
    },
    /// What the app's memory is held by, as of the last sample.
    DebugMemory {},
    /// The newest `last` git, gh and circleci runs, oldest first.
    DebugGitRuns {
        last: usize,
    },
    /// What the app logged in the last `seconds`.
    DebugLog {
        seconds: u64,
    },
    /// Put in the next sample, to line an action up with the figures around it.
    MarkDebugSample {
        name: String,
    },
    /// The banners posted this run and the Dock badge.
    DebugNotifications {},
    /// A state for the pane its session names, as a hook reporting it would.
    ReportPaneState {
        #[serde(rename = "_0", deserialize_with = "bounded_report")]
        report: Box<SessionStateReport>,
    },
    /// `project` names the one `project-settings` shows.
    ShowView {
        #[serde(rename = "_0")]
        view: ControlView,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    HideView {
        #[serde(rename = "_0")]
        view: ControlView,
    },
    /// The worktree's page in the Files panel, as a click on its row's glyph;
    /// none named is the one in view.
    ShowServicePage {
        #[serde(rename = "_0")]
        page: ServicePage,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
    },
    /// Answers for `gh` and `circleci` until the app quits, as the text of their
    /// JSON; none hands back to the tools.
    StandInServices {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        json: Option<String>,
    },
    /// The Files panel's rows as drawn, on its Files or Changes page.
    ListFiles {},
    FilterFiles {
        text: String,
    },
    SetFilesFolderExpanded {
        path: String,
        expanded: bool,
    },
    /// Answered once git has, with what the Search page then shows.
    SearchFiles {
        #[serde(rename = "_0")]
        query: TextSearchQuery,
    },
    /// The worktree's review comments by its control id; none named is the one
    /// in view, as for every review request.
    ListReviewComments {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
    },
    AddReviewComment {
        #[serde(rename = "_0")]
        order: ReviewCommentOrder,
    },
    /// To the agent pane named, else the one the Review page's picker shows.
    SendReview {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "wire_uuid::optional"
        )]
        to: Option<Uuid>,
    },
    /// The checked items of the kinds included, the pull request page's Send.
    SendPullRequestFeedback {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "wire_uuid::optional"
        )]
        to: Option<Uuid>,
        #[serde(rename = "includesChecks")]
        includes_checks: bool,
        #[serde(rename = "includesThreads")]
        includes_threads: bool,
    },
    /// The newest run's checked failures, the CI page's Send.
    #[serde(rename = "sendCIFailures")]
    SendCiFailures {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "wire_uuid::optional"
        )]
        to: Option<Uuid>,
    },
    /// As the page's Clear sent, or every comment where `sent_only` is false.
    ClearReviewComments {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
        #[serde(rename = "sentOnly")]
        sent_only: bool,
    },
    /// Every item of the menu bar, greyed and ticked as it would draw now.
    ListMenuItems {},
    /// A menu item by its titles, `["View", "Files Pane"]`, as a click would.
    PerformMenuItem {
        path: Vec<String>,
    },
    /// Opens the quick switcher where it is shut, then sets what the order
    /// gives, in the order a person would.
    QuickSwitcher {
        #[serde(rename = "_0")]
        order: QuickSwitcherOrder,
    },
    /// Takes down what is presented over the window, the topmost first.
    DismissPresentation {},
    /// Opens the Settings window on a page of All Projects or of a project:
    /// the one named, else the one shown, else the selection's.
    ShowSettingsPage {
        #[serde(rename = "_0")]
        page: ControlSettingsPage,
        #[serde(rename = "inProject")]
        is_in_project: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// The Settings window as drawn, as a PNG.
    SettingsScreenshot {},
}

/// A side column whose edge is dragged, by the word `window` spells it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizablePanel {
    #[serde(rename = "files-panel")]
    FilesPanel,
    #[serde(rename = "sidebar")]
    Sidebar,
}

/// What `ui show` opens and `ui hide` closes, by the word the command line
/// spells it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlView {
    #[serde(rename = "board")]
    AgentBoard,
    /// The board's Show all terminals, not only agents' and actions' panes.
    #[serde(rename = "all-terminals")]
    AllTerminals,
    #[serde(rename = "project-settings")]
    ProjectSettings,
    #[serde(rename = "settings")]
    Settings,
}

impl ControlView {
    pub const ALL: [ControlView; 4] = [
        ControlView::AgentBoard,
        ControlView::AllTerminals,
        ControlView::ProjectSettings,
        ControlView::Settings,
    ];

    pub fn word(self) -> &'static str {
        match self {
            ControlView::AgentBoard => "board",
            ControlView::AllTerminals => "all-terminals",
            ControlView::ProjectSettings => "project-settings",
            ControlView::Settings => "settings",
        }
    }

    pub fn from_word(word: &str) -> Option<ControlView> {
        ControlView::ALL
            .into_iter()
            .find(|view| view.word() == word)
    }
}

/// A settings page or part `--page` turns to, by its command-line word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlSettingsPage {
    Actions,
    AgentHooks,
    /// A project's Agents page, and All Projects' first Agents part.
    Agents,
    AgentSettings,
    Appearance,
    General,
    HooksCreate,
    HooksDelete,
    HooksEnvironment,
    Integrations,
    Notifications,
    ShortcutsEdit,
    ShortcutsFile,
    ShortcutsTerminal,
    ShortcutsView,
    Terminal,
    /// A project's Worktrees page, and All Projects' first Worktrees part.
    Worktrees,
    WorktreesExisting,
    WorktreesNew,
}

impl ControlSettingsPage {
    pub const ALL: [ControlSettingsPage; 19] = [
        ControlSettingsPage::Actions,
        ControlSettingsPage::AgentHooks,
        ControlSettingsPage::Agents,
        ControlSettingsPage::AgentSettings,
        ControlSettingsPage::Appearance,
        ControlSettingsPage::General,
        ControlSettingsPage::HooksCreate,
        ControlSettingsPage::HooksDelete,
        ControlSettingsPage::HooksEnvironment,
        ControlSettingsPage::Integrations,
        ControlSettingsPage::Notifications,
        ControlSettingsPage::ShortcutsEdit,
        ControlSettingsPage::ShortcutsFile,
        ControlSettingsPage::ShortcutsTerminal,
        ControlSettingsPage::ShortcutsView,
        ControlSettingsPage::Terminal,
        ControlSettingsPage::Worktrees,
        ControlSettingsPage::WorktreesExisting,
        ControlSettingsPage::WorktreesNew,
    ];

    pub fn word(self) -> &'static str {
        match self {
            ControlSettingsPage::Actions => "actions",
            ControlSettingsPage::AgentHooks => "agent-hooks",
            ControlSettingsPage::Agents => "agents",
            ControlSettingsPage::AgentSettings => "agent-settings",
            ControlSettingsPage::Appearance => "appearance",
            ControlSettingsPage::General => "general",
            ControlSettingsPage::HooksCreate => "hooks-create",
            ControlSettingsPage::HooksDelete => "hooks-delete",
            ControlSettingsPage::HooksEnvironment => "hooks-environment",
            ControlSettingsPage::Integrations => "integrations",
            ControlSettingsPage::Notifications => "notifications",
            ControlSettingsPage::ShortcutsEdit => "shortcuts-edit",
            ControlSettingsPage::ShortcutsFile => "shortcuts-file",
            ControlSettingsPage::ShortcutsTerminal => "shortcuts-terminal",
            ControlSettingsPage::ShortcutsView => "shortcuts-view",
            ControlSettingsPage::Terminal => "terminal",
            ControlSettingsPage::Worktrees => "worktrees",
            ControlSettingsPage::WorktreesExisting => "worktrees-existing",
            ControlSettingsPage::WorktreesNew => "worktrees-new",
        }
    }

    pub fn from_word(word: &str) -> Option<ControlSettingsPage> {
        ControlSettingsPage::ALL
            .into_iter()
            .find(|page| page.word() == word)
    }
}

/// A pane the command line asks for beside another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPaneOrder {
    pub axis: SplitAxis,
    #[serde(
        rename = "tabID",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub tab_id: Option<Uuid>,
    #[serde(
        rename = "paneID",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub pane_id: Option<Uuid>,
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Run through the login shell, a shell taking over when it quits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
}

/// What `tabs find` asks of a find bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FindBarAction {
    Close {},
    Next {},
    /// The bar opens with this text, as typing it into the field.
    Open {
        #[serde(rename = "_0")]
        text: String,
    },
    Previous {},
}

/// Which project a new worktree goes in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectReference {
    /// The project holding the directory the helper ran in.
    Holding { directory: String },
    Id {
        #[serde(rename = "_0")]
        id: String,
    },
}

/// A worktree the command line asks for, as the New Worktree sheet makes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorktreeOrder {
    pub branch: String,
    pub project: ProjectReference,
    /// False checks out `branch`, which already exists.
    pub creates_branch: bool,
    /// `None` starts at the project's default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_point: Option<String>,
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// False leaves the view where it is, for `--background`.
    pub selects_worktree: bool,
}

/// A row's Remove without its dialog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRemovalOrder {
    #[serde(rename = "worktreeID")]
    pub worktree_id: String,
    pub deletes_branch: bool,
    pub forces_branch_deletion: bool,
    pub force: bool,
}

/// A row's Merge from Base or Rebase onto Base without its question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeUpdateOrder {
    #[serde(rename = "worktreeID")]
    pub worktree_id: String,
    pub method: UpdateMethod,
    /// Past a working agent.
    pub force: bool,
    pub allows_rewriting_pushed_branch: bool,
}

/// A tab the command line asks for: a shell, an agent or a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTabOrder {
    /// The worktree's control id, `w-` and eight hex digits.
    #[serde(rename = "worktreeID")]
    pub worktree_id: String,
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Run through the login shell, a shell taking over when it quits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
}

/// A review comment the command line asks for, on lines of a file shown in a tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentOrder {
    /// The worktree's control id; `None` for the one in view.
    #[serde(
        rename = "worktreeID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub worktree_id: Option<String>,
    /// Relative to the worktree.
    pub path: String,
    pub side: DiffSide,
    /// The first and the last, any a client sends: the app refuses a file no such lines.
    pub lines: [i64; 2],
    pub text: String,
}

/// What `ui switcher` asks of the quick switcher; `None` leaves that part be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickSwitcherOrder {
    /// The scope by its command name, `all` or `files`, checked by the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<CycleDirection>,
    #[serde(default)]
    pub chooses_selected: bool,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    request: ControlRequest,
    /// Beside the request, where a report never has one, so neither reads as the other.
    v: u32,
}

impl ControlRequest {
    /// `None` for anything else: a report, a stray line, a request this build
    /// does not answer, or one from a newer helper.
    pub fn parse(line: &str) -> Option<ControlRequest> {
        let envelope: Envelope = serde_json::from_str(line.trim()).ok()?;
        (envelope.v <= CONTROL_PROTOCOL_VERSION).then_some(envelope.request)
    }

    pub fn encoded_line(&self) -> serde_json::Result<String> {
        let envelope = Envelope {
            request: self.clone(),
            v: CONTROL_PROTOCOL_VERSION,
        };
        socket_line(&envelope)
    }
}

#[cfg(test)]
mod tests {
    use super::super::session_report::ReportedState;
    use super::*;

    fn id() -> Uuid {
        Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F)
    }

    #[test]
    fn a_pane_state_request_bounds_its_report_as_a_report_line_is_bounded() {
        let message = "m".repeat(5000);
        let line = format!(
            r#"{{"request":{{"reportPaneState":{{"_0":{{"state":"running","agent":"claude","message":"{message}","resumable":"--dangerously-skip-permissions","v":1}}}}}},"v":1}}"#
        );
        let Some(ControlRequest::ReportPaneState { report }) = ControlRequest::parse(&line) else {
            panic!("not read");
        };
        assert_eq!(report.resumable_conversation_id, None);
        assert!(report.message.unwrap().chars().count() < 5000);
    }

    #[test]
    fn each_request_is_written_as_the_swift_helper_wrote_it() {
        let lines = [
            (ControlRequest::Info {}, r#"{"request":{"info":{}},"v":1}"#),
            (
                ControlRequest::BringForward {},
                r#"{"request":{"bringForward":{}},"v":1}"#,
            ),
            (
                ControlRequest::Quit { force: true },
                r#"{"request":{"quit":{"force":true}},"v":1}"#,
            ),
            (
                ControlRequest::ResizeWindow {
                    width: 1280.0,
                    height: 800.5,
                },
                r#"{"request":{"resizeWindow":{"height":800.5,"width":1280}},"v":1}"#,
            ),
            (
                ControlRequest::SetFullScreen { on: true },
                r#"{"request":{"setFullScreen":{"on":true}},"v":1}"#,
            ),
            (
                ControlRequest::SetPanelWidth {
                    panel: ResizablePanel::Sidebar,
                    width: 320.0,
                },
                r#"{"request":{"setPanelWidth":{"_0":"sidebar","width":320}},"v":1}"#,
            ),
            (
                ControlRequest::SetPanelWidth {
                    panel: ResizablePanel::FilesPanel,
                    width: 400.5,
                },
                r#"{"request":{"setPanelWidth":{"_0":"files-panel","width":400.5}},"v":1}"#,
            ),
            (
                ControlRequest::Screenshot { pane: None },
                r#"{"request":{"screenshot":{}},"v":1}"#,
            ),
            (
                ControlRequest::Screenshot { pane: Some(id()) },
                r#"{"request":{"screenshot":{"pane":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F"}},"v":1}"#,
            ),
            (
                ControlRequest::SelectTab { id: id() },
                r#"{"request":{"selectTab":{"id":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F"}},"v":1}"#,
            ),
            (
                ControlRequest::WriteGlobalSetting {
                    key: "themeID".to_owned(),
                    value: "nord".to_owned(),
                },
                r#"{"request":{"writeGlobalSetting":{"key":"themeID","value":"nord"}},"v":1}"#,
            ),
            (
                ControlRequest::ReadProjectSettings {
                    project: "p-89abcdef".to_owned(),
                    key: None,
                },
                r#"{"request":{"readProjectSettings":{"project":"p-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::WriteProjectSetting {
                    project: "p-89abcdef".to_owned(),
                    key: "iconTint".to_owned(),
                    value: "3".to_owned(),
                },
                r#"{"request":{"writeProjectSetting":{"key":"iconTint","project":"p-89abcdef","value":"3"}},"v":1}"#,
            ),
            (
                ControlRequest::ListProjects {},
                r#"{"request":{"listProjects":{}},"v":1}"#,
            ),
            (
                ControlRequest::AddProject {
                    path: "/code/widgets".to_owned(),
                    host: None,
                },
                r#"{"request":{"addProject":{"path":"/code/widgets"}},"v":1}"#,
            ),
            (
                ControlRequest::AddProject {
                    path: "/srv/widgets".to_owned(),
                    host: Some("me@build-box".to_owned()),
                },
                r#"{"request":{"addProject":{"host":"me@build-box","path":"/srv/widgets"}},"v":1}"#,
            ),
            (
                ControlRequest::FetchProject {
                    id: "p-3f9a2c1d".to_owned(),
                },
                r#"{"request":{"fetchProject":{"id":"p-3f9a2c1d"}},"v":1}"#,
            ),
            (
                ControlRequest::ListWorktrees { project: None },
                r#"{"request":{"listWorktrees":{}},"v":1}"#,
            ),
            (
                ControlRequest::NewWorktree {
                    order: NewWorktreeOrder {
                        branch: "feat/login".to_owned(),
                        project: ProjectReference::Id {
                            id: "p-3f9a2c1d".to_owned(),
                        },
                        creates_branch: true,
                        start_point: None,
                        agent_id: None,
                        task: None,
                        selects_worktree: false,
                    },
                },
                r#"{"request":{"newWorktree":{"_0":{"branch":"feat/login","createsBranch":true,"project":{"id":{"_0":"p-3f9a2c1d"}},"selectsWorktree":false}}},"v":1}"#,
            ),
            (
                ControlRequest::NewWorktree {
                    order: NewWorktreeOrder {
                        branch: "fix".to_owned(),
                        project: ProjectReference::Holding {
                            directory: "/code/widgets/src".to_owned(),
                        },
                        creates_branch: true,
                        start_point: Some("v2".to_owned()),
                        agent_id: None,
                        task: None,
                        selects_worktree: true,
                    },
                },
                r#"{"request":{"newWorktree":{"_0":{"branch":"fix","createsBranch":true,"project":{"holding":{"directory":"/code/widgets/src"}},"selectsWorktree":true,"startPoint":"v2"}}},"v":1}"#,
            ),
            (
                ControlRequest::RemoveWorktree {
                    order: WorktreeRemovalOrder {
                        worktree_id: "w-8b1e04aa".to_owned(),
                        deletes_branch: true,
                        forces_branch_deletion: false,
                        force: false,
                    },
                },
                r#"{"request":{"removeWorktree":{"_0":{"deletesBranch":true,"force":false,"forcesBranchDeletion":false,"worktreeID":"w-8b1e04aa"}}},"v":1}"#,
            ),
            (
                ControlRequest::UpdateWorktree {
                    order: WorktreeUpdateOrder {
                        worktree_id: "w-8b1e04aa".to_owned(),
                        method: UpdateMethod::Rebase,
                        force: false,
                        allows_rewriting_pushed_branch: true,
                    },
                },
                r#"{"request":{"updateWorktree":{"_0":{"allowsRewritingPushedBranch":true,"force":false,"method":"rebase","worktreeID":"w-8b1e04aa"}}},"v":1}"#,
            ),
            (
                ControlRequest::ListBoard {},
                r#"{"request":{"listBoard":{}},"v":1}"#,
            ),
            (
                ControlRequest::SetDebugTools { enabled: true },
                r#"{"request":{"setDebugTools":{"enabled":true}},"v":1}"#,
            ),
            (
                ControlRequest::SetDebugInfo { shown: true },
                r#"{"request":{"setDebugInfo":{"shown":true}},"v":1}"#,
            ),
            (
                ControlRequest::DebugSamples { last: 3 },
                r#"{"request":{"debugSamples":{"last":3}},"v":1}"#,
            ),
            (
                ControlRequest::DebugSummary { last: 60 },
                r#"{"request":{"debugSummary":{"last":60}},"v":1}"#,
            ),
            (
                ControlRequest::DebugMemory {},
                r#"{"request":{"debugMemory":{}},"v":1}"#,
            ),
            (
                ControlRequest::DebugGitRuns { last: 20 },
                r#"{"request":{"debugGitRuns":{"last":20}},"v":1}"#,
            ),
            (
                ControlRequest::DebugLog { seconds: 300 },
                r#"{"request":{"debugLog":{"seconds":300}},"v":1}"#,
            ),
            (
                ControlRequest::MarkDebugSample {
                    name: "click".to_owned(),
                },
                r#"{"request":{"markDebugSample":{"name":"click"}},"v":1}"#,
            ),
            (
                ControlRequest::DebugNotifications {},
                r#"{"request":{"debugNotifications":{}},"v":1}"#,
            ),
            (
                ControlRequest::ShowView {
                    view: ControlView::AgentBoard,
                    project: None,
                },
                r#"{"request":{"showView":{"_0":"board"}},"v":1}"#,
            ),
            (
                ControlRequest::ShowView {
                    view: ControlView::ProjectSettings,
                    project: Some("p1".to_owned()),
                },
                r#"{"request":{"showView":{"_0":"project-settings","project":"p1"}},"v":1}"#,
            ),
            (
                ControlRequest::ShowSettingsPage {
                    page: ControlSettingsPage::HooksEnvironment,
                    is_in_project: true,
                    project: None,
                },
                r#"{"request":{"showSettingsPage":{"_0":"hooks-environment","inProject":true}},"v":1}"#,
            ),
            (
                ControlRequest::SettingsScreenshot {},
                r#"{"request":{"settingsScreenshot":{}},"v":1}"#,
            ),
            (
                ControlRequest::HideView {
                    view: ControlView::AllTerminals,
                },
                r#"{"request":{"hideView":{"_0":"all-terminals"}},"v":1}"#,
            ),
            (
                ControlRequest::ShowServicePage {
                    page: ServicePage::CiRuns,
                    worktree: Some("w-89abcdef".to_owned()),
                },
                r#"{"request":{"showServicePage":{"_0":"ci","worktree":"w-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::ShowServicePage {
                    page: ServicePage::PullRequest,
                    worktree: None,
                },
                r#"{"request":{"showServicePage":{"_0":"pull-request"}},"v":1}"#,
            ),
            (
                ControlRequest::StandInServices {
                    json: Some("{}".to_owned()),
                },
                r#"{"request":{"standInServices":{"json":"{}"}},"v":1}"#,
            ),
            (
                ControlRequest::StandInServices { json: None },
                r#"{"request":{"standInServices":{}},"v":1}"#,
            ),
            (
                ControlRequest::AutoRenameWorktree {
                    id: "w-8b1e04aa".to_owned(),
                },
                r#"{"request":{"autoRenameWorktree":{"id":"w-8b1e04aa"}},"v":1}"#,
            ),
            (
                ControlRequest::RenameWorktree {
                    id: "w-8b1e04aa".to_owned(),
                    name: None,
                },
                r#"{"request":{"renameWorktree":{"id":"w-8b1e04aa"}},"v":1}"#,
            ),
            (
                ControlRequest::SetWorktreeHidden {
                    id: "w-8b1e04aa".to_owned(),
                    hidden: true,
                },
                r#"{"request":{"setWorktreeHidden":{"hidden":true,"id":"w-8b1e04aa"}},"v":1}"#,
            ),
            (
                ControlRequest::ListActions {
                    worktree: "w-8b1e04aa".to_owned(),
                },
                r#"{"request":{"listActions":{"worktree":"w-8b1e04aa"}},"v":1}"#,
            ),
            (
                ControlRequest::RunAction {
                    worktree: "w-8b1e04aa".to_owned(),
                    name: "Start Server".to_owned(),
                    restart: true,
                    force: false,
                },
                r#"{"request":{"runAction":{"force":false,"name":"Start Server","restart":true,"worktree":"w-8b1e04aa"}},"v":1}"#,
            ),
        ];
        for (request, line) in lines {
            assert_eq!(request.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlRequest::parse(line), Some(request));
        }
    }

    #[test]
    fn each_pane_and_tab_request_is_written_as_the_swift_helper_wrote_it() {
        let id_text = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";
        let lines = [
            (
                ControlRequest::SplitPane {
                    order: SplitPaneOrder {
                        axis: SplitAxis::Vertical,
                        tab_id: Some(id()),
                        pane_id: None,
                        agent_id: None,
                        task: None,
                        command: Some(vec!["top".to_owned()]),
                    },
                },
                format!(
                    r#"{{"request":{{"splitPane":{{"_0":{{"axis":"vertical","command":["top"],"tabID":"{id_text}"}}}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::ListTabs { worktree: None },
                r#"{"request":{"listTabs":{}},"v":1}"#.to_owned(),
            ),
            (
                ControlRequest::ListTabs {
                    worktree: Some("w-0123abcd".to_owned()),
                },
                r#"{"request":{"listTabs":{"worktree":"w-0123abcd"}},"v":1}"#.to_owned(),
            ),
            (
                ControlRequest::DescribeTab { id: id() },
                format!(r#"{{"request":{{"describeTab":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::RenameTab {
                    id: id(),
                    title: Some("Server".to_owned()),
                },
                format!(
                    r#"{{"request":{{"renameTab":{{"id":"{id_text}","title":"Server"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::RenameTab {
                    id: id(),
                    title: None,
                },
                format!(r#"{{"request":{{"renameTab":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::DescribePane { id: id() },
                format!(r#"{{"request":{{"describePane":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::FindInPane {
                    id: id(),
                    action: FindBarAction::Next {},
                },
                format!(
                    r#"{{"request":{{"findInPane":{{"action":{{"next":{{}}}},"id":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::TypeIntoPane {
                    id: id(),
                    text: "ls".to_owned(),
                    pressing_return: true,
                },
                format!(
                    r#"{{"request":{{"typeIntoPane":{{"id":"{id_text}","pressingReturn":true,"text":"ls"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::PasteIntoPane {
                    id: id(),
                    text: "ls".to_owned(),
                },
                format!(
                    r#"{{"request":{{"pasteIntoPane":{{"id":"{id_text}","text":"ls"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::PressKeys {
                    id: id(),
                    keys: vec![ControlKey {
                        key: "c".to_owned(),
                        modifiers: vec![crate::control::ControlKeyModifier::Control],
                    }],
                },
                format!(
                    r#"{{"request":{{"pressKeys":{{"id":"{id_text}","keys":[{{"key":"c","modifiers":["ctrl"]}}]}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::ReadPane {
                    id: id(),
                    including_scrollback: false,
                },
                format!(
                    r#"{{"request":{{"readPane":{{"id":"{id_text}","includingScrollback":false}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::ClearPaneState { id: id() },
                format!(r#"{{"request":{{"clearPaneState":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::ClearTabState { id: id() },
                format!(r#"{{"request":{{"clearTabState":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::ClearWorktreeState {
                    id: "w-0123abcd".to_owned(),
                },
                r#"{"request":{"clearWorktreeState":{"id":"w-0123abcd"}},"v":1}"#.to_owned(),
            ),
            (
                ControlRequest::SelectPane { id: id() },
                format!(r#"{{"request":{{"selectPane":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::ClosePane {
                    id: id(),
                    force: false,
                },
                format!(
                    r#"{{"request":{{"closePane":{{"force":false,"id":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::CloseTab {
                    id: id(),
                    force: true,
                },
                format!(r#"{{"request":{{"closeTab":{{"force":true,"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::MoveTab {
                    id: id(),
                    placement: TabPlacement::Before,
                    anchor: id(),
                },
                format!(
                    r#"{{"request":{{"moveTab":{{"anchor":"{id_text}","id":"{id_text}","placement":{{"before":{{}}}}}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::MoveTabToNewGroup { id: id() },
                format!(r#"{{"request":{{"moveTabToNewGroup":{{"id":"{id_text}"}}}},"v":1}}"#),
            ),
            (
                ControlRequest::MoveTabToWorktree {
                    id: id(),
                    worktree: "w-0123abcd".to_owned(),
                },
                format!(
                    r#"{{"request":{{"moveTabToWorktree":{{"id":"{id_text}","worktree":"w-0123abcd"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::ResizeGroups {
                    worktree: "w-0123abcd".to_owned(),
                    shares: vec![2.0, 1.5],
                },
                r#"{"request":{"resizeGroups":{"shares":[2,1.5],"worktree":"w-0123abcd"}},"v":1}"#
                    .to_owned(),
            ),
            (
                ControlRequest::ResizeSplit {
                    tab: id(),
                    path: vec![0, 1],
                    shares: vec![1.0, 3.0],
                },
                format!(
                    r#"{{"request":{{"resizeSplit":{{"path":[0,1],"shares":[1,3],"tab":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::OpenAllChangesTab {
                    worktree: "w-0123abcd".to_owned(),
                },
                r#"{"request":{"openAllChangesTab":{"worktree":"w-0123abcd"}},"v":1}"#.to_owned(),
            ),
            (
                ControlRequest::OpenFileTab {
                    worktree: "w-0123abcd".to_owned(),
                    path: "src/main.rs".to_owned(),
                },
                r#"{"request":{"openFileTab":{"path":"src/main.rs","worktree":"w-0123abcd"}},"v":1}"#
                    .to_owned(),
            ),
            (
                ControlRequest::StepToChange {
                    tab: id(),
                    direction: CycleDirection::Previous,
                },
                format!(
                    r#"{{"request":{{"stepToChange":{{"direction":{{"previous":{{}}}},"tab":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::FindInFileTab {
                    id: id(),
                    action: FindBarAction::Open {
                        text: "TODO".to_owned(),
                    },
                },
                format!(
                    r#"{{"request":{{"findInFileTab":{{"action":{{"open":{{"_0":"TODO"}}}},"id":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::FindInFileTab {
                    id: id(),
                    action: FindBarAction::Close {},
                },
                format!(
                    r#"{{"request":{{"findInFileTab":{{"action":{{"close":{{}}}},"id":"{id_text}"}}}},"v":1}}"#
                ),
            ),
            (
                ControlRequest::ReportPaneState {
                    report: Box::new(SessionStateReport {
                        session: Some(id()),
                        message: Some("Tests failed".to_owned()),
                        agent_id: Some("claude".to_owned()),
                        ..SessionStateReport::new(ReportedState::Error)
                    }),
                },
                format!(
                    r#"{{"request":{{"reportPaneState":{{"_0":{{"agent":"claude","message":"Tests failed","session":"{id_text}","state":"error","v":1}}}}}},"v":1}}"#
                ),
            ),
        ];
        for (request, line) in lines {
            assert_eq!(request.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlRequest::parse(&line), Some(request));
        }
    }

    #[test]
    fn each_review_request_is_written_as_the_swift_helper_wrote_it() {
        let id = Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F);
        let order = |worktree_id, side, lines| ControlRequest::AddReviewComment {
            order: ReviewCommentOrder {
                worktree_id,
                path: "src/a.rs".to_owned(),
                side,
                lines,
                text: "Why?".to_owned(),
            },
        };
        let lines = [
            (
                ControlRequest::ListReviewComments { worktree: None },
                r#"{"request":{"listReviewComments":{}},"v":1}"#,
            ),
            (
                order(None, DiffSide::OnDisk, [3, 4]),
                r#"{"request":{"addReviewComment":{"_0":{"lines":[3,4],"path":"src/a.rs","side":"onDisk","text":"Why?"}}},"v":1}"#,
            ),
            (
                order(Some("w-1".to_owned()), DiffSide::Committed, [7, 7]),
                r#"{"request":{"addReviewComment":{"_0":{"lines":[7,7],"path":"src/a.rs","side":"committed","text":"Why?","worktreeID":"w-1"}}},"v":1}"#,
            ),
            (
                ControlRequest::SendReview {
                    worktree: None,
                    to: None,
                },
                r#"{"request":{"sendReview":{}},"v":1}"#,
            ),
            (
                ControlRequest::SendReview {
                    worktree: Some("w-1".to_owned()),
                    to: Some(id),
                },
                r#"{"request":{"sendReview":{"to":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F","worktree":"w-1"}},"v":1}"#,
            ),
            (
                ControlRequest::SendPullRequestFeedback {
                    worktree: None,
                    to: None,
                    includes_checks: true,
                    includes_threads: false,
                },
                r#"{"request":{"sendPullRequestFeedback":{"includesChecks":true,"includesThreads":false}},"v":1}"#,
            ),
            (
                ControlRequest::SendPullRequestFeedback {
                    worktree: Some("w-1".to_owned()),
                    to: Some(id),
                    includes_checks: true,
                    includes_threads: true,
                },
                r#"{"request":{"sendPullRequestFeedback":{"includesChecks":true,"includesThreads":true,"to":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F","worktree":"w-1"}},"v":1}"#,
            ),
            (
                ControlRequest::SendCiFailures {
                    worktree: None,
                    to: None,
                },
                r#"{"request":{"sendCIFailures":{}},"v":1}"#,
            ),
            (
                ControlRequest::SendCiFailures {
                    worktree: Some("w-1".to_owned()),
                    to: Some(id),
                },
                r#"{"request":{"sendCIFailures":{"to":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F","worktree":"w-1"}},"v":1}"#,
            ),
            (
                ControlRequest::ClearReviewComments {
                    worktree: None,
                    sent_only: true,
                },
                r#"{"request":{"clearReviewComments":{"sentOnly":true}},"v":1}"#,
            ),
        ];
        for (request, line) in lines {
            assert_eq!(request.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlRequest::parse(line), Some(request));
        }
    }

    #[test]
    fn each_files_panel_request_is_written_as_the_swift_helper_wrote_it() {
        let lines = [
            (
                ControlRequest::ListFiles {},
                r#"{"request":{"listFiles":{}},"v":1}"#,
            ),
            (
                ControlRequest::FilterFiles {
                    text: "view".to_owned(),
                },
                r#"{"request":{"filterFiles":{"text":"view"}},"v":1}"#,
            ),
            (
                ControlRequest::SetFilesFolderExpanded {
                    path: "src".to_owned(),
                    expanded: true,
                },
                r#"{"request":{"setFilesFolderExpanded":{"expanded":true,"path":"src"}},"v":1}"#,
            ),
            (
                ControlRequest::SearchFiles {
                    query: TextSearchQuery {
                        text: "widget".to_owned(),
                        matches_case: true,
                        matches_whole_word: false,
                        is_regular_expression: false,
                        paths: "src/".to_owned(),
                    },
                },
                r#"{"request":{"searchFiles":{"_0":{"isRegularExpression":false,"matchesCase":true,"matchesWholeWord":false,"paths":"src/","text":"widget"}}},"v":1}"#,
            ),
            (
                ControlRequest::ListMenuItems {},
                r#"{"request":{"listMenuItems":{}},"v":1}"#,
            ),
            (
                ControlRequest::PerformMenuItem {
                    path: vec!["View".to_owned(), "Files Pane".to_owned()],
                },
                r#"{"request":{"performMenuItem":{"path":["View","Files Pane"]}},"v":1}"#,
            ),
            (
                ControlRequest::QuickSwitcher {
                    order: QuickSwitcherOrder {
                        scope: Some("commands".to_owned()),
                        text: Some("split".to_owned()),
                        step: Some(CycleDirection::Next),
                        chooses_selected: true,
                    },
                },
                r#"{"request":{"quickSwitcher":{"_0":{"choosesSelected":true,"scope":"commands","step":{"next":{}},"text":"split"}}},"v":1}"#,
            ),
            (
                ControlRequest::QuickSwitcher {
                    order: QuickSwitcherOrder::default(),
                },
                r#"{"request":{"quickSwitcher":{"_0":{"choosesSelected":false}}},"v":1}"#,
            ),
            (
                ControlRequest::ReadGlobalSettings { key: None },
                r#"{"request":{"readGlobalSettings":{}},"v":1}"#,
            ),
            (
                ControlRequest::ReadGlobalSettings {
                    key: Some("themeID".to_owned()),
                },
                r#"{"request":{"readGlobalSettings":{"key":"themeID"}},"v":1}"#,
            ),
            (
                ControlRequest::RemoveProject {
                    id: "p-89abcdef".to_owned(),
                    force: true,
                },
                r#"{"request":{"removeProject":{"force":true,"id":"p-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::MoveProject {
                    id: "p-89abcdef".to_owned(),
                    placement: ProjectPlacement::Above,
                    anchor: "p-01234567".to_owned(),
                },
                r#"{"request":{"moveProject":{"anchor":"p-01234567","id":"p-89abcdef","placement":{"above":{}}}},"v":1}"#,
            ),
            (
                ControlRequest::SetProjectExpanded {
                    id: "p-89abcdef".to_owned(),
                    expanded: false,
                },
                r#"{"request":{"setProjectExpanded":{"expanded":false,"id":"p-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::SetHiddenSectionExpanded {
                    id: "p-89abcdef".to_owned(),
                    expanded: true,
                },
                r#"{"request":{"setHiddenSectionExpanded":{"expanded":true,"id":"p-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::RefreshProject {
                    id: "p-89abcdef".to_owned(),
                },
                r#"{"request":{"refreshProject":{"id":"p-89abcdef"}},"v":1}"#,
            ),
            (
                ControlRequest::ListSidebar {},
                r#"{"request":{"listSidebar":{}},"v":1}"#,
            ),
            (
                ControlRequest::FilterSidebar {
                    text: "feat".to_owned(),
                },
                r#"{"request":{"filterSidebar":{"text":"feat"}},"v":1}"#,
            ),
            (
                ControlRequest::DismissPresentation {},
                r#"{"request":{"dismissPresentation":{}},"v":1}"#,
            ),
        ];
        for (request, line) in lines {
            assert_eq!(request.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlRequest::parse(line), Some(request));
        }
    }

    #[test]
    fn a_tab_order_leaves_out_what_it_does_not_ask_for() {
        let shell = ControlRequest::NewTab {
            order: NewTabOrder {
                worktree_id: "w-0123abcd".to_owned(),
                agent_id: None,
                task: None,
                command: None,
            },
        };
        assert_eq!(
            shell.encoded_line().unwrap(),
            "{\"request\":{\"newTab\":{\"_0\":{\"worktreeID\":\"w-0123abcd\"}}},\"v\":1}\n"
        );
        let command = ControlRequest::NewTab {
            order: NewTabOrder {
                worktree_id: "w-0123abcd".to_owned(),
                agent_id: Some("claude".to_owned()),
                task: Some("fix it".to_owned()),
                command: Some(vec!["git".to_owned(), "log".to_owned()]),
            },
        };
        let line = command.encoded_line().unwrap();
        assert_eq!(
            line,
            "{\"request\":{\"newTab\":{\"_0\":{\"agentID\":\"claude\",\"command\":[\"git\",\"log\"],\
             \"task\":\"fix it\",\"worktreeID\":\"w-0123abcd\"}}},\"v\":1}\n"
        );
        assert_eq!(ControlRequest::parse(&line), Some(command));
    }

    #[test]
    fn a_request_from_a_newer_helper_or_of_an_unknown_kind_is_not_read() {
        assert_eq!(
            ControlRequest::parse(r#"{"request":{"info":{}},"v":2}"#),
            None
        );
        assert_eq!(
            ControlRequest::parse(r#"{"request":{"noSuchRequest":{}},"v":1}"#),
            None
        );
        assert_eq!(
            ControlRequest::parse(r#"{"v":1,"state":"done","session":"x"}"#),
            None
        );
        assert_eq!(ControlRequest::parse(""), None);
        assert_eq!(
            ControlRequest::parse("  {\"request\":{\"info\":{}},\"v\":1}\n"),
            Some(ControlRequest::Info {})
        );
    }
}
