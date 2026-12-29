//! The app's answer to a request, one line on its connection, and why it
//! may refuse one. Data, not words: the helper says each refusal in English.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::control_id::{ProjectControlId, WorktreeControlId};
use super::view_words::ControlSettingsPage;
use super::wire_uuid;
use multishell_core::shared::files_panel::ServicePage;
use multishell_core::shared::json::socket_line;
use multishell_git::UpdateMethod;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControlReply {
    /// For the helper to print; `None` for a request that prints nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<ControlRefusal>,
    /// The app's launch, another each time it starts, where `output` is records numbered from it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub run: Option<Uuid>,
}

/// Every refusal a request may get. One with no values has braces, so that it
/// is written `{"noWindow":{}}` as the rest are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlRefusal {
    /// The worktree's project has none of that name in force.
    ActionNotFound {
        name: String,
    },
    /// The repository's file has it, and the user has not trusted that file.
    ActionNotTrusted {
        name: String,
    },
    /// By its last run or what came after; `--restart` ends it.
    ActionTabOccupied {
        name: String,
    },
    /// Not on the PATH of the login shell of the host the worktree is on.
    AgentNotInstalled {
        id: String,
    },
    AgentWorking {},
    /// What an alert in the window would have said.
    Alert {
        title: String,
        message: String,
    },
    /// The menu item would be greyed out: a bare worktree, one renaming or
    /// busy, no base branch known, or no agent to run.
    AutoRenameUnavailable {
        id: WorktreeControlId,
    },
    /// Detached, bare, on the default branch itself, or in a project with none
    /// resolved, so its menu offers no update.
    BaseUpdateUnavailable {
        id: WorktreeControlId,
    },
    /// Nothing was sent; why, in the tool's words.
    ChecksNotRead {
        id: WorktreeControlId,
        reason: String,
    },
    /// `None` where git could not count them.
    CommitsOnNoBranch {
        id: WorktreeControlId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<i64>,
    },
    /// Nothing is sampled, so there is no reading to give.
    DebugToolsOff {},
    /// Not the worktree's, gone with no copy in git, neither text nor an
    /// image, or one opening in another app, as a PDF does.
    FileNotOpenable {
        path: String,
    },
    /// Its rows are still being read; the helper asks again for a while.
    FileTabNotRead {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    FileTabShowsImage {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// Too large, binary, missing or unreadable, so it has no rows.
    FileTabShowsNotice {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    FileTabShowsRenderedPage {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The Files panel is shut, or open on a page with no files.
    FilesPanelListsNoFiles {},
    /// No git on the PATH of the login shell of the worktree's host.
    GitNotFound {},
    /// A Send from the worktree's pull request page has not ended.
    HandoffUnderWay {
        id: WorktreeControlId,
    },
    InvalidBranchName {
        #[serde(rename = "_0")]
        name: String,
    },
    InvalidValue {
        key: String,
        value: String,
    },
    /// No catalogue agent, nor `custom`, has this id.
    NoAgent {
        id: String,
    },
    /// A prompt with no agent named, where no project prefers one.
    NoAgentChosen {},
    /// The bar's arrow that way is greyed out, or the bar has none.
    NoChangeThatWay {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The Files panel lists no folder at this path.
    NoFilesFolder {
        path: String,
    },
    /// `tabs find` acting on a bar that is not up.
    NoFindBar {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A find with nothing to find.
    NoFindText {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The worktree has no groups, so no tab, to resize.
    NoGroups {
        id: WorktreeControlId,
    },
    /// None of the project's worktrees is hidden, so it has no Hidden row.
    NoHiddenWorktrees {
        id: ProjectControlId,
    },
    /// The menu item at this path, its titles joined with ` > `, is greyed.
    MenuItemDisabled {
        path: String,
    },
    /// A key `panes key` could not name, asked for by another client.
    NoKey {
        name: String,
    },
    /// The menu holds no item at this path, its titles joined with ` > `.
    NoMenuItem {
        path: String,
    },
    NoPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    NoProject {
        id: ProjectControlId,
    },
    /// Project settings asked for with no project named, shown or selected.
    NoProjectChosen {},
    NoProjectHolding {
        path: String,
    },
    /// The worktree has no pane with an agent to send to, or not the one named.
    NoRecipient {
        id: WorktreeControlId,
    },
    /// `--removed` on lines none of which the file has lost.
    NoRemovedLines {
        path: String,
    },
    /// The file's tab holds no such lines on that side.
    NoReviewLines {
        path: String,
    },
    /// No file tab of the worktree shows the file.
    NoReviewTab {
        path: String,
    },
    /// The worktree's row draws no such glyph, so there is no page to open.
    NoServicePage {
        #[serde(rename = "_0")]
        page: ServicePage,
        id: WorktreeControlId,
    },
    /// The tab's pane tree has no split at that path.
    NoSplit {
        #[serde(with = "wire_uuid")]
        id: Uuid,
        path: Vec<usize>,
    },
    NoSetting {
        key: String,
    },
    /// The quick switcher lists nothing for Return to choose.
    NoSwitcherRow {},
    NoSwitcherScope {
        name: String,
        scopes: Vec<String>,
    },
    /// The scope asked for has no such page; `pages` lists those it has.
    NoSettingsPage {
        #[serde(rename = "_0")]
        page: ControlSettingsPage,
        pages: Vec<ControlSettingsPage>,
    },
    NoTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The main window is closed, so there is nothing to size or draw.
    NoWindow {},
    /// No worktree is selected, or its group in focus shows no terminal tab.
    NothingInView {},
    /// No sheet or quick switcher is up to take down.
    NothingPresented {},
    /// The page has nothing checked and not sent already.
    NothingToHandoff {
        #[serde(rename = "_0")]
        page: ServicePage,
        id: WorktreeControlId,
    },
    /// The worktree has no review comment waiting to be sent.
    NothingToSend {
        id: WorktreeControlId,
    },
    /// Move Tab to New Group on a group's only tab, which has no group to leave.
    OnlyTabInGroup {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    NoWorktree {
        id: WorktreeControlId,
    },
    /// In a tab, but its shell has not started or has ended.
    PaneNotLive {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A cherry-pick, revert or `git am` stopped partway there.
    PickingCommits {
        id: WorktreeControlId,
    },
    /// Asked to move above or below itself.
    ProjectBesideItself {
        id: ProjectControlId,
    },
    ProjectFolderMissing {
        id: ProjectControlId,
    },
    ProjectWithNoWorktree {
        id: ProjectControlId,
    },
    /// Shut while the request was waiting on the files it lists.
    QuickSwitcherClosed {},
    /// The pre-delete hook refused, in its words.
    RemovalVetoed {
        id: WorktreeControlId,
        message: String,
    },
    /// The app did what was asked but could not write its answer down.
    ReplyNotEncoded {},
    /// A rebase would rewrite commits the remote holds.
    RewritesPushedBranch {
        id: WorktreeControlId,
    },
    /// Off screen, or not yet drawn, so there is nothing to capture.
    ScreenshotFailed {},
    /// The search was cleared or replaced before git answered.
    SearchCancelled {},
    /// The JSON holds a key or value no stand-in has.
    ServiceStandInUnreadable {
        reason: String,
    },
    /// The view has not drawn since its last step, so it would count from before it.
    StepNotYetTaken {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The worktree, tab or pane a row led to went after it was listed.
    SwitcherRowGone {},
    /// A share leaving a pane or group narrower than a drag would, in points.
    ShareBelowMinimum {
        points: f64,
    },
    /// A tab moved onto the worktree it is already in.
    TabAlreadyThere {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The anchor of a move is in another worktree.
    TabInAnotherWorktree {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The store refused the move with the tab and its group still there.
    TabNotMoved {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// Not in front of its group in the worktree on screen.
    TabNotShown {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A file tab, where only a terminal tab will do.
    TabShowsAFile {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// An All changes tab, with no panes and no one file.
    TabShowsAllChanges {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// A terminal tab, with no file's bar.
    TabShowsNoFile {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// Nothing was sent; why, in the tool's words.
    ThreadsNotRead {
        id: WorktreeControlId,
        reason: String,
    },
    /// Never stashed, so an update over them is refused; as status prints each.
    UncommittedChanges {
        id: WorktreeControlId,
        changes: Vec<String>,
    },
    /// A merge or rebase stopped partway there, whoever began it.
    UnfinishedUpdate {
        id: WorktreeControlId,
        method: UpdateMethod,
    },
    /// The app is busy with the base there: its checks, the fetch or the update.
    UpdateUnderWay {
        id: WorktreeControlId,
    },
    /// A panel width a drag could not reach, in points.
    WidthOutOfRange {
        minimum: f64,
        maximum: f64,
    },
    /// Open but behind another window or on another Space, where nothing reads a
    /// file or All changes tab, or the panel.
    WindowCovered {},
    /// Sized there, the window shrinks inside the full-screen space.
    WindowInFullScreen {},
    /// In the Dock: nothing draws it, and it takes no size.
    WindowMinimized {},
    WorktreeNotCreated {},
    WorktreeNotHideable {
        id: WorktreeControlId,
    },
    /// Being created or removed, or showing a failed stage.
    WorktreeNotReady {
        id: WorktreeControlId,
    },
    /// The project's own checkout.
    WorktreeNotRemovable {
        id: WorktreeControlId,
    },
    WorktreeNotRemoved {
        id: WorktreeControlId,
    },
    /// A share count other than the split's or the worktree's groups'.
    WrongShareCount {
        expected: usize,
    },
}

impl From<Result<ControlReply, ControlRefusal>> for ControlReply {
    fn from(answered: Result<ControlReply, ControlRefusal>) -> ControlReply {
        answered.unwrap_or_else(ControlReply::refused)
    }
}

/// An answer that prints nothing.
impl From<Result<(), ControlRefusal>> for ControlReply {
    fn from(answered: Result<(), ControlRefusal>) -> ControlReply {
        answered.map(|()| ControlReply::done()).into()
    }
}

impl ControlReply {
    pub fn done() -> ControlReply {
        ControlReply::default()
    }

    pub fn output(text: String) -> ControlReply {
        ControlReply {
            output: Some(text),
            ..ControlReply::default()
        }
    }

    pub fn refused(refusal: ControlRefusal) -> ControlReply {
        ControlReply {
            refusal: Some(refusal),
            ..ControlReply::default()
        }
    }

    /// `None` for a line that is not one reply, as from an app of another kind.
    pub fn parse(line: &str) -> Option<ControlReply> {
        serde_json::from_str(line).ok()
    }

    pub fn encoded_line(&self) -> serde_json::Result<String> {
        socket_line(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_leaves_out_what_it_lacks_and_writes_a_refusal_over_its_values() {
        let id = Uuid::from_u128(1);
        let replies = [
            (ControlReply::done(), "{}"),
            (
                ControlReply::output("{\n  \"a\" : 1\n}".to_owned()),
                r#"{"output":"{\n  \"a\" : 1\n}"}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoTab { id }),
                r#"{"refusal":{"noTab":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoWindow {}),
                r#"{"refusal":{"noWindow":{}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::WindowCovered {}),
                r#"{"refusal":{"windowCovered":{}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoServicePage {
                    page: ServicePage::CiRuns,
                    id: "w-89abcdef".into(),
                }),
                r#"{"refusal":{"noServicePage":{"_0":"ci","id":"w-89abcdef"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ServiceStandInUnreadable {
                    reason: "not JSON".to_owned(),
                }),
                r#"{"refusal":{"serviceStandInUnreadable":{"reason":"not JSON"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::InvalidValue {
                    key: "themeID".to_owned(),
                    value: "x".to_owned(),
                }),
                r#"{"refusal":{"invalidValue":{"key":"themeID","value":"x"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::InvalidBranchName {
                    name: "a..b".to_owned(),
                }),
                r#"{"refusal":{"invalidBranchName":{"_0":"a..b"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::CommitsOnNoBranch {
                    id: "w-1".into(),
                    count: None,
                }),
                r#"{"refusal":{"commitsOnNoBranch":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::UnfinishedUpdate {
                    id: "w-1".into(),
                    method: UpdateMethod::Merge,
                }),
                r#"{"refusal":{"unfinishedUpdate":{"id":"w-1","method":"merge"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::UncommittedChanges {
                    id: "w-1".into(),
                    changes: vec!["M a.txt".to_owned()],
                }),
                r#"{"refusal":{"uncommittedChanges":{"changes":["M a.txt"],"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::RewritesPushedBranch { id: "w-1".into() }),
                r#"{"refusal":{"rewritesPushedBranch":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::BaseUpdateUnavailable { id: "w-1".into() }),
                r#"{"refusal":{"baseUpdateUnavailable":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::PickingCommits { id: "w-1".into() }),
                r#"{"refusal":{"pickingCommits":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::WorktreeNotCreated {}),
                r#"{"refusal":{"worktreeNotCreated":{}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ActionNotFound {
                    name: "Serve".to_owned(),
                }),
                r#"{"refusal":{"actionNotFound":{"name":"Serve"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ActionNotTrusted {
                    name: "Serve".to_owned(),
                }),
                r#"{"refusal":{"actionNotTrusted":{"name":"Serve"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ActionTabOccupied {
                    name: "Serve".to_owned(),
                }),
                r#"{"refusal":{"actionTabOccupied":{"name":"Serve"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::AgentNotInstalled {
                    id: "codex".to_owned(),
                }),
                r#"{"refusal":{"agentNotInstalled":{"id":"codex"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::AutoRenameUnavailable { id: "w-1".into() }),
                r#"{"refusal":{"autoRenameUnavailable":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoSplit {
                    id: Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F),
                    path: vec![1, 0],
                }),
                r#"{"refusal":{"noSplit":{"id":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F","path":[1,0]}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoKey {
                    name: "hyper".to_owned(),
                }),
                r#"{"refusal":{"noKey":{"name":"hyper"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::PaneNotLive {
                    id: Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F),
                }),
                r#"{"refusal":{"paneNotLive":{"id":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ShareBelowMinimum { points: 80.0 }),
                r#"{"refusal":{"shareBelowMinimum":{"points":80}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::WidthOutOfRange {
                    minimum: 180.0,
                    maximum: 640.5,
                }),
                r#"{"refusal":{"widthOutOfRange":{"maximum":640.5,"minimum":180}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::WrongShareCount { expected: 3 }),
                r#"{"refusal":{"wrongShareCount":{"expected":3}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoSettingsPage {
                    page: ControlSettingsPage::Appearance,
                    pages: vec![ControlSettingsPage::General, ControlSettingsPage::Terminal],
                }),
                r#"{"refusal":{"noSettingsPage":{"_0":"appearance","pages":["general","terminal"]}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoProjectChosen {}),
                r#"{"refusal":{"noProjectChosen":{}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::StepNotYetTaken { id }),
                r#"{"refusal":{"stepNotYetTaken":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::TabShowsAFile { id }),
                r#"{"refusal":{"tabShowsAFile":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::TabShowsAllChanges { id }),
                r#"{"refusal":{"tabShowsAllChanges":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoFindBar { id }),
                r#"{"refusal":{"noFindBar":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::FileTabShowsNotice { id }),
                r#"{"refusal":{"fileTabShowsNotice":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoRecipient { id: "w-1".into() }),
                r#"{"refusal":{"noRecipient":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoRemovedLines {
                    path: "a.rs".to_owned(),
                }),
                r#"{"refusal":{"noRemovedLines":{"path":"a.rs"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoReviewLines {
                    path: "a.rs".to_owned(),
                }),
                r#"{"refusal":{"noReviewLines":{"path":"a.rs"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoReviewTab {
                    path: "a.rs".to_owned(),
                }),
                r#"{"refusal":{"noReviewTab":{"path":"a.rs"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NothingToSend { id: "w-1".into() }),
                r#"{"refusal":{"nothingToSend":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NothingToHandoff {
                    page: ServicePage::PullRequest,
                    id: "w-1".into(),
                }),
                r#"{"refusal":{"nothingToHandoff":{"_0":"pull-request","id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::HandoffUnderWay { id: "w-1".into() }),
                r#"{"refusal":{"handoffUnderWay":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ChecksNotRead {
                    id: "w-1".into(),
                    reason: "x".to_owned(),
                }),
                r#"{"refusal":{"checksNotRead":{"id":"w-1","reason":"x"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ThreadsNotRead {
                    id: "w-1".into(),
                    reason: "x".to_owned(),
                }),
                r#"{"refusal":{"threadsNotRead":{"id":"w-1","reason":"x"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::FileNotOpenable {
                    path: "docs/a.pdf".to_owned(),
                }),
                r#"{"refusal":{"fileNotOpenable":{"path":"docs/a.pdf"}}}"#,
            ),
        ];
        for (reply, line) in replies {
            assert_eq!(reply.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlReply::parse(line), Some(reply));
        }
    }

    #[test]
    fn an_empty_answer_or_a_refusal_this_build_does_not_know_is_no_reply() {
        assert_eq!(ControlReply::parse(""), None);
        assert_eq!(
            ControlReply::parse(r#"{"refusal":{"heldByAnotherApp":{"id":"w-1"}}}"#),
            None
        );
    }
}
