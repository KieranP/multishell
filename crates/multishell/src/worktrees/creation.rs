//! A new worktree from the sheet or the helper, answered before its post-create hook, which runs on
//! in the pane. See docs/design/worktrees/creating.md.

use std::path::Path;

use gpui::{App, AsyncApp, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{SharedProjectSettings, WorktreeSettings};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::text::case_folded;
use multishell_core::trimming::trimmed_spaces;
use multishell_daemon::worktrees::{HookFailure, StartPoint, WorktreeAddition};
use multishell_daemon::{Client, ClientError, RequestFailure};
use multishell_git::is_valid_branch_name;
use uuid::Uuid;

use super::folder_places::{FolderPlaces, Unread};
use super::hooks::{
    HookStage, HookWorktree, first_creation_stage, hook_outcome, hook_report, run_stage_hook,
};
use super::refresh_project;
use super::setup::{has_setup, place_listed_files, run_post_create_hook};
use super::stages::{self, Stage, StageClaim};
use crate::agent_launch::{self, FirstTab};
use crate::detail_cover::uncover_detail;
use crate::dialogs::alert_words::{AlertWords, add_cut_off, no_port_block, worktree_not_added};
use crate::dialogs::alerts::outcome_or_newest_alert;
use crate::dialogs::ask_failure::{client_or_away_alert, host_away_alert};
use crate::git_state::default_branch_of;
use crate::shared_settings::{ProjectJustRead, ProjectNotRead, read_project_now};
use crate::words::t;
use crate::workspace_state::{change, is_project_listed, listed_project, saved_workspace};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewWorktree {
    pub(crate) project: ProjectId,
    pub(crate) branch: BranchChoice,
    pub(crate) selects: bool,
    pub(crate) first_tab: FirstTab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BranchChoice {
    New {
        /// The project's branch prefix goes in front.
        typed: String,
        /// `None` starts where the sheet would first suggest.
        start_point: Option<String>,
    },
    Existing(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CreationFailure {
    NoProject,
    InvalidBranchName(String),
    /// Another create or a removal holds the path.
    Busy,
    /// The pre-create hook or git's add was stopped, the user's own doing.
    Stopped,
    /// Before git was asked to add it, so nothing is made and the same order can be given again.
    HostAway(AlertWords),
    /// For an alert, with what the hook or git said.
    Refused(AlertWords),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CreatedWorktree {
    pub(crate) id: WorktreeId,
    /// What handing it over alerted, shown nowhere: its asker shows or answers it.
    pub(crate) alert: Option<AlertWords>,
    /// That no port block was left, `None` under another alert: a create that
    /// is made without one has still done what its asker wanted.
    pub(crate) missing_port: Option<AlertWords>,
}

/// The branch a create makes and the folder it goes in, as the sheet shows
/// them before git is asked.
pub(crate) fn planned_worktree(
    project: &Project,
    defaults: &WorktreeSettings,
    typed: &str,
    creates_branch: bool,
    home: Option<&Path>,
) -> (String, WorktreeId) {
    let settings = project.settings.effective_worktree_settings(defaults);
    let branch = if creates_branch {
        settings.qualified_branch(typed)
    } else {
        trimmed_spaces(typed).to_owned()
    };
    let folder = settings.worktree_path(&branch, &project.name(), project.folder(), home);
    (branch, WorktreeId::new(&folder))
}

/// Its id once git has made it and the list has it, its setup running on.
/// `claimed` hears the folder, which the file read now may have moved.
pub(crate) fn create_worktree(
    order: NewWorktree,
    claimed: impl FnOnce(&WorktreeId, &mut App) + 'static,
    stopped_by: impl Future<Output = ()> + 'static,
    cx: &mut App,
) -> Task<Result<CreatedWorktree, CreationFailure>> {
    let Some(host) = listed_project(&order.project, cx).map(|project| project.host.clone()) else {
        return Task::ready(Err(CreationFailure::NoProject));
    };
    let client = match client_or_away_alert(host.as_deref(), cx) {
        Ok(client) => client,
        Err(words) => return Task::ready(Err(CreationFailure::HostAway(words))),
    };
    cx.spawn(async move |cx| {
        let mut stopped_by = Box::pin(stopped_by);
        let claiming = async {
            let read = read_project_now(&order.project, &client, cx).await;
            let project = read.map_err(|failure| {
                cx.update(|cx| unless_host_left(failure.into(), &client, host.as_deref(), cx))
            })?;
            Creation::claim(order, project, client, claimed, cx).await
        };
        let creation = tokio::select! {
            creation = claiming => creation?,
            () = &mut stopped_by => return Err(CreationFailure::Stopped),
        };
        let folder = creation.folder.clone();
        let stopping = cx.spawn(async move |cx| {
            stopped_by.await;
            cx.update(|cx| stages::cancel(&folder, cx));
        });
        let created = creation.run(cx).await;
        drop(stopping);
        created
    })
}

impl CreationFailure {
    pub(super) fn not_created(why: String) -> CreationFailure {
        CreationFailure::Refused(AlertWords::new(t!("error-worktree-not-created"), why))
    }
}

impl From<ProjectNotRead> for CreationFailure {
    fn from(failure: ProjectNotRead) -> CreationFailure {
        match failure {
            ProjectNotRead::ProjectGone => CreationFailure::NoProject,
            ProjectNotRead::FileUnread { problem } => CreationFailure::not_created(problem),
        }
    }
}

/// A refusal before git was asked to add it, unless the connection dropping is what stopped it.
fn unless_host_left(
    refusal: CreationFailure,
    client: &Client,
    host: Option<&str>,
    cx: &App,
) -> CreationFailure {
    match refusal {
        CreationFailure::Refused(_) if client.is_closed() => {
            CreationFailure::HostAway(host_away_alert(host, cx))
        }
        refusal => refusal,
    }
}

fn removal_still_running_at(folder: &WorktreeId) -> CreationFailure {
    CreationFailure::Refused(AlertWords::new(
        t!("error-removal-still-running-title"),
        t!(
            "error-removal-still-running",
            path = folder.display().to_string()
        ),
    ))
}

/// Not yet made, and none other's: neither being removed, nor listed, nor another create's.
struct ClaimedFolder {
    branch: String,
    stage: StageClaim,
}

impl ClaimedFolder {
    fn claim(
        order: &NewWorktree,
        project: &Project,
        client: &Client,
        places: &FolderPlaces,
        cx: &mut App,
    ) -> Result<Result<ClaimedFolder, CreationFailure>, Unread> {
        // The project may have gone while its folders were read.
        let Some(workspace) = saved_workspace(cx).filter(|it| it.project(&order.project).is_some())
        else {
            return Ok(Err(CreationFailure::NoProject));
        };
        let (asked, creates_branch) = match &order.branch {
            BranchChoice::New { typed, .. } => (typed, true),
            BranchChoice::Existing(name) => (name, false),
        };
        let (branch, folder) = planned_worktree(
            project,
            &workspace.worktree_defaults,
            asked,
            creates_branch,
            client.home(),
        );
        let removing = stages::folders_being_removed(cx);
        if places.find(&folder, &removing)?.is_some() {
            return Ok(Err(removal_still_running_at(&folder)));
        }
        if !is_valid_branch_name(&branch) {
            return Ok(Err(CreationFailure::InvalidBranchName(branch)));
        }
        // Claimed, a listed path's row would show a create git is bound to refuse. A removal
        // running keeps its row, whose entry and port block a create there would take.
        let worktrees: Vec<&WorktreeId> = workspace
            .worktrees_of(&order.project)
            .map(Worktree::id)
            .collect();
        if let Some(listed) = places.find(&folder, &worktrees)? {
            return Ok(Err(CreationFailure::not_created(t!(
                "error-worktree-path-listed",
                path = listed.display().to_string()
            ))));
        }
        let first = first_creation_stage(project);
        let Some(stage) = stages::begin(&folder, &order.project, first, cx) else {
            return Ok(Err(CreationFailure::Busy));
        };
        Ok(Ok(ClaimedFolder { branch, stage }))
    }
}

struct Creation {
    order: NewWorktree,
    /// As it was when the folder was claimed.
    project: ProjectJustRead,
    branch: String,
    /// As asked for, where git may list it at another path.
    folder: WorktreeId,
    stage: StageClaim,
    client: Client,
}

impl Creation {
    /// Plans the worktree and takes its folder, so no other create or removal can. `claimed`
    /// hears it in the same step.
    async fn claim(
        order: NewWorktree,
        project: ProjectJustRead,
        client: Client,
        claimed: impl FnOnce(&WorktreeId, &mut App),
        cx: &mut AsyncApp,
    ) -> Result<Creation, CreationFailure> {
        let mut claimed = Some(claimed);
        let places = FolderPlaces::on(project.in_force.host.as_deref());
        let claiming = places.decided(cx, |places, cx| {
            let claim = ClaimedFolder::claim(&order, &project.in_force, &client, places, cx)?;
            if let (Ok(claim), Some(claimed)) = (&claim, claimed.take()) {
                claimed(claim.stage.folder(), cx);
            }
            Ok(claim)
        });
        let ClaimedFolder { branch, stage } = claiming.await?;
        Ok(Creation {
            order,
            project,
            branch,
            folder: stage.folder().clone(),
            stage,
            client,
        })
    }

    async fn run(mut self, cx: &mut AsyncApp) -> Result<CreatedWorktree, CreationFailure> {
        let added = self.add(cx).await;
        if added.is_err() {
            cx.update(|cx| stages::end(&self.stage, cx));
        }
        let id = added?;
        let read = read_project_now(&self.order.project, &self.client, cx).await;
        let is_ready = read.as_ref().is_ok_and(|project| !has_setup(project));
        let (created, port) = cx.update(|cx| {
            let handed_over = outcome_or_newest_alert(|cx| self.hand_over(&id, is_ready, cx), cx);
            let alert = handed_over.err();
            let created = CreatedWorktree {
                id: id.clone(),
                missing_port: missing_port(&id, cx).filter(|_| alert.is_none()),
                alert,
            };
            let port = saved_workspace(cx).and_then(|workspace| workspace.port_of(&id));
            (created, port)
        });
        if is_ready {
            return Ok(created);
        }
        let worktree = HookWorktree {
            folder: id.clone(),
            branch: self.branch.clone(),
            port,
        };
        let (project, stage, client) = (self.order.project, self.stage, self.client);
        cx.spawn(async move |cx| {
            if place_listed_files(read, &stage, &client, cx).await {
                run_post_create_hook(&project, &worktree, &stage, &client, cx).await;
            }
        })
        .detach();
        Ok(created)
    }

    /// The first tab of a worktree that needs no setup opens here, so its asker
    /// hears what that alerts; another's waits for the setup to end.
    fn hand_over(&self, id: &WorktreeId, is_ready: bool, cx: &mut App) {
        agent_launch::expect_first_tab(id, self.order.first_tab.clone(), cx);
        if self.order.selects {
            uncover_detail(cx);
            change(cx, |store| store.select_worktree(Some(id)));
        }
        if is_ready {
            stages::end_setup(&self.stage, cx);
        }
    }

    /// What git is to add, once its pre-create hook has run. Nothing is on the host yet.
    async fn prepare(&self, cx: &mut AsyncApp) -> Result<WorktreeAddition, CreationFailure> {
        let start_point = match &self.order.branch {
            BranchChoice::New { start_point, .. } => {
                self.refuse_a_taken_branch().await?;
                Some(self.start_point(start_point.clone(), cx).await?)
            }
            BranchChoice::Existing(_) => None,
        };
        if cx.update(|cx| stages::is_stopped(&self.stage, cx)) {
            return Err(CreationFailure::Stopped);
        }
        let worktree = HookWorktree {
            folder: self.folder.clone(),
            branch: self.branch.clone(),
            port: None,
        };
        let pre_create = run_stage_hook(
            HookStage::PreCreate,
            &self.order.project,
            &worktree,
            &self.stage,
            &self.client,
            cx,
        )
        .await;
        match pre_create {
            Ok(()) => {}
            Err(HookFailure::Stopped { .. }) => return Err(CreationFailure::Stopped),
            Err(failure) => {
                return Err(CreationFailure::Refused(AlertWords::new(
                    t!("error-pre-create-hook", outcome = hook_outcome(&failure)),
                    hook_report(&failure),
                )));
            }
        }
        // The project may have gone, or its file changed, while the hook ran.
        let now = read_project_now(&self.order.project, &self.client, cx).await?;
        self.refuse_while_a_removal_runs_there(cx).await?;
        if cx.update(|cx| stages::is_stopped(&self.stage, cx)) {
            return Err(CreationFailure::Stopped);
        }
        if is_folder_taken_back(&self.project, &now) {
            return Err(CreationFailure::not_created(t!(
                "error-worktree-directory-changed",
                file = SharedProjectSettings::FILE_NAME
            )));
        }
        Ok(WorktreeAddition {
            project: now.in_force.folder().to_path_buf(),
            folder: self.folder.to_path_buf(),
            branch: self.branch.clone(),
            start_point,
        })
    }

    /// The folder's claim is by its spelling, so a removal by another could begin meanwhile.
    async fn refuse_while_a_removal_runs_there(
        &self,
        cx: &mut AsyncApp,
    ) -> Result<(), CreationFailure> {
        let is_removing = |places: &FolderPlaces, cx: &mut App| {
            let removing = stages::folders_being_removed(cx);
            Ok(places.find(&self.folder, &removing)?.is_some())
        };
        match self.places().decided(cx, is_removing).await {
            true => Err(removal_still_running_at(&self.folder)),
            false => Ok(()),
        }
    }

    fn places(&self) -> FolderPlaces {
        FolderPlaces::on(self.project.in_force.host.as_deref())
    }

    /// By branch first, as git may spell the path otherwise through a symlink;
    /// by folder for a tag or commit checked out detached.
    async fn listed(&self, cx: &mut AsyncApp) -> Option<WorktreeId> {
        let find = |places: &FolderPlaces, cx: &mut App| {
            let worktrees: Vec<&Worktree> = saved_workspace(cx)
                .into_iter()
                .flat_map(|workspace| workspace.worktrees_of(&self.order.project))
                .collect();
            if let Some(on_branch) = worktree_on(&self.branch, &worktrees) {
                return Ok(Some(on_branch.id().clone()));
            }
            let folders: Vec<&WorktreeId> = worktrees.iter().map(|it| it.id()).collect();
            Ok(places.find(&self.folder, &folders)?.cloned())
        };
        self.places().decided(cx, find).await
    }

    async fn refuse_a_taken_branch(&self) -> Result<(), CreationFailure> {
        let project = self.project.in_force.folder().to_path_buf();
        let blocking = self
            .client
            .blocking_branch(project, self.branch.clone())
            .await;
        let Ok(Some(existing)) = blocking else {
            return Ok(());
        };
        Err(CreationFailure::not_created(branch_taken_message(
            &self.branch,
            &existing,
        )))
    }

    /// Its Cancel is the reason where one was pressed, whatever ended it since.
    fn ended_before_git(&self, refusal: CreationFailure, cx: &App) -> CreationFailure {
        if stages::is_stopped(&self.stage, cx) {
            return CreationFailure::Stopped;
        }
        let host = self.project.in_force.host.as_deref();
        unless_host_left(refusal, &self.client, host, cx)
    }

    /// Up to the refresh that lists it, its stage moved to the id git gave it.
    async fn add(&mut self, cx: &mut AsyncApp) -> Result<WorktreeId, CreationFailure> {
        let host = self.project.in_force.host.as_deref();
        let addition = self
            .prepare(cx)
            .await
            .map_err(|refusal| cx.update(|cx| self.ended_before_git(refusal, cx)))?;
        // A project file last read as absent lets `prepare` past a dropped connection.
        if self.client.is_closed() {
            return Err(cx.update(|cx| {
                let away = CreationFailure::HostAway(host_away_alert(host, cx));
                self.ended_before_git(away, cx)
            }));
        }
        let project_id = self.order.project.clone();
        let operation = Uuid::new_v4();
        cx.update(|cx| stages::advance(&self.stage, Stage::AddingWorktree, Some(operation), cx));
        match self.client.add_worktree(operation, addition).await {
            Ok(()) => {}
            Err(ClientError::Refused(RequestFailure::Stopped)) => {
                return Err(CreationFailure::Stopped);
            }
            Err(error) => return Err(self.not_added(&error)),
        }
        cx.update(|cx| refresh_project(project_id.clone(), cx))
            .await;
        if !cx.update(|cx| is_project_listed(&project_id, cx)) {
            return Err(CreationFailure::NoProject);
        }
        let Some(id) = self.listed(cx).await else {
            if self.client.is_closed() {
                return Err(self.not_added(&ClientError::Disconnected));
            }
            return Err(CreationFailure::not_created(t!(
                "error-worktree-not-listed",
                path = self.folder.display().to_string()
            )));
        };
        cx.update(|cx| stages::rekey(&mut self.stage, &id, cx));
        Ok(id)
    }

    /// Asks git only where nothing was picked, or before the first branch scan.
    async fn start_point(
        &self,
        picked: Option<String>,
        cx: &mut AsyncApp,
    ) -> Result<StartPoint, CreationFailure> {
        let scanned = cx.update(|cx| {
            default_branch_of(&self.order.project, cx).map(|branch| branch.short_name.clone())
        });
        if let (Some(picked), Some(scanned)) = (&picked, &scanned) {
            return Ok(start_point(picked.clone(), Some(scanned)));
        }
        let project = &self.project.in_force;
        let default_branch_override = project.settings.default_branch.clone();
        let reading = self
            .client
            .new_worktree_branches(project.folder().to_path_buf(), default_branch_override);
        let read = reading.await.map_err(|error| self.not_added(&error))?;
        let read = cx.update(|cx| read.or_from_scan(default_branch_of(&self.order.project, cx)));
        let name = picked.unwrap_or(read.suggested_base);
        Ok(start_point(name, read.default_branch.as_deref()))
    }

    fn not_added(&self, error: &ClientError) -> CreationFailure {
        let host = self.project.in_force.host.as_deref();
        CreationFailure::Refused(match (error, host) {
            (ClientError::Disconnected, Some(host)) => add_cut_off(host, &self.folder),
            _ => worktree_not_added(error, host),
        })
    }
}

/// The default branch is the only start git may track; see
/// docs/design/services/branch-matching.md.
fn start_point(name: String, default_branch: Option<&str>) -> StartPoint {
    if default_branch == Some(name.as_str()) {
        StartPoint::DefaultBranch(name)
    } else {
        StartPoint::Named(name)
    }
}

/// Whether the folder came from the project's file and no longer does: the file
/// edited, its answer withdrawn, or a link now leading out of the checkout.
fn is_folder_taken_back(claimed: &ProjectJustRead, now: &ProjectJustRead) -> bool {
    let directory = &claimed.in_force.settings.worktree_directory;
    claimed.own.worktree_directory.is_none()
        && directory.is_some()
        && *directory != now.in_force.settings.worktree_directory
}

fn missing_port(worktree: &WorktreeId, cx: &App) -> Option<AlertWords> {
    let workspace = saved_workspace(cx)?;
    let created = workspace.worktree(worktree)?;
    let has_port = workspace.port_of(worktree).is_some();
    (!has_port).then(|| no_port_block(&workspace.display_name_of(created)))
}

fn worktree_on<'a>(branch: &str, worktrees: &[&'a Worktree]) -> Option<&'a Worktree> {
    let is_on_it = |worktree: &&&Worktree| worktree.branch.as_deref() == Some(branch);
    worktrees.iter().find(is_on_it).copied()
}

/// Taken by the name itself, or one git keeps as a folder of the other.
fn branch_taken_message(branch: &str, existing: &str) -> String {
    if case_folded(existing).eq(case_folded(branch)) {
        t!("branch-name-exists", branch = existing.to_owned())
    } else {
        t!(
            "branch-name-clashes",
            branch = branch.to_owned(),
            existing = existing.to_owned()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{read, settings};
    use super::*;
    use crate::hosts::Hosts;
    use crate::test_support::scratch_project::{Scratch, scratch};

    #[test]
    fn only_the_default_branch_by_the_name_it_is_measured_by_starts_a_branch_that_may_track_it() {
        let start = |name: &str| start_point(name.to_owned(), Some("origin/main"));

        assert_eq!(
            start("origin/main"),
            StartPoint::DefaultBranch("origin/main".to_owned())
        );
        for other in ["main", "origin/release", "upstream/main"] {
            assert_eq!(start(other), StartPoint::Named(other.to_owned()));
        }
        assert_eq!(
            start_point("HEAD".to_owned(), None),
            StartPoint::Named("HEAD".to_owned())
        );
    }

    #[test]
    fn a_folder_is_taken_back_only_where_the_file_gave_it_and_gives_another_or_none_now() {
        let directory = |it: Option<&str>| {
            settings(|settings| settings.worktree_directory = it.map(str::to_owned))
        };
        let files = |it| read(directory(None), directory(it));
        let own = read(directory(Some("trees")), directory(Some("trees")));

        assert!(is_folder_taken_back(&files(Some("trees")), &files(None)));
        assert!(is_folder_taken_back(
            &files(Some("trees")),
            &files(Some("other"))
        ));
        assert!(!is_folder_taken_back(
            &files(Some("trees")),
            &files(Some("trees"))
        ));
        assert!(!is_folder_taken_back(&files(None), &files(Some("trees"))));
        assert!(!is_folder_taken_back(&own, &files(None)));
    }

    fn claim_changed_while_folders_are_read(
        scratch: &mut Scratch,
        change_meanwhile: impl FnOnce(&mut App),
    ) -> Result<WorktreeId, CreationFailure> {
        let order = scratch.order("feat");
        let client = scratch.cx.read(|cx| Hosts::client(None, cx)).unwrap();
        let (id, reader) = (order.project.clone(), client.clone());
        let reading = scratch
            .cx
            .spawn(async move |mut cx| read_project_now(&id, &reader, &mut cx).await);
        let project = scratch.finish(reading).unwrap();
        let claiming = scratch.cx.spawn(async move |mut cx| {
            let claimed = Creation::claim(order, project, client, |_, _| {}, &mut cx).await;
            claimed.map(|creation| creation.folder)
        });
        scratch.cx.executor().tick();
        assert_eq!(scratch.cx.read(stages::folders_for_test), []);
        scratch.cx.update(change_meanwhile);
        scratch.finish(claiming)
    }

    #[test]
    fn a_create_whose_project_goes_while_its_folders_are_read_claims_nothing() {
        let mut scratch = scratch();
        let project = scratch.order("feat").project;

        let claimed = claim_changed_while_folders_are_read(&mut scratch, |cx| {
            change(cx, |store| store.remove_project(&project));
        });

        assert_eq!(claimed, Err(CreationFailure::NoProject));
        assert_eq!(scratch.cx.read(stages::folders_for_test), []);
    }

    #[test]
    fn a_create_is_refused_where_a_removal_or_another_create_takes_its_folder_as_folders_are_read()
    {
        for stage in [Stage::PreCreateHook, Stage::PreDeleteHook] {
            let mut scratch = scratch();
            let project = scratch.order("feat").project;
            let made = scratch.root.join("repo-worktrees/feat");

            let claimed = claim_changed_while_folders_are_read(&mut scratch, |cx| {
                stages::begin(&WorktreeId::new(&made), &project, stage, cx);
            });

            let refusal = match stage {
                Stage::PreCreateHook => CreationFailure::Busy,
                _ => removal_still_running_at(&WorktreeId::new(&made)),
            };
            assert_eq!(claimed, Err(refusal));
        }
    }

    #[test]
    fn a_taken_branch_is_worded_as_the_name_itself_or_a_folder_clash() {
        assert_eq!(
            branch_taken_message("feat", "feat"),
            "A branch named feat already exists. Choose it as an existing branch, or pick another name."
        );
        assert_eq!(
            branch_taken_message("STRASSE", "straße"),
            "A branch named straße already exists. Choose it as an existing branch, or pick another name."
        );
        assert_eq!(
            branch_taken_message("feat/tabs", "feat"),
            "git will not make feat/tabs beside the branch feat: it keeps one as a folder of the other."
        );
    }

    #[test]
    fn a_new_branch_takes_the_prefix_and_its_folder_is_named_for_it() {
        let mut project = Project::new(Path::new("/repos/widgets"));
        project.settings.branch_prefix = Some("kp/".to_owned());
        let defaults = WorktreeSettings {
            worktree_directory: "../{project}-worktrees".to_owned(),
            branch_prefix: String::new(),
        };

        let (branch, folder) = planned_worktree(&project, &defaults, " feat/tabs ", true, None);

        assert_eq!(branch, "kp/feat/tabs");
        assert_eq!(
            folder,
            WorktreeId::new("/repos/widgets-worktrees/kp-feat-tabs")
        );
        let (existing, _) = planned_worktree(&project, &defaults, " main\u{200b}", false, None);
        assert_eq!(existing, "main");
    }

    #[test]
    fn a_tilde_in_the_folder_setting_leads_to_the_home_on_the_project_s_host() {
        let mut project = Project::new(Path::new("/home/dev/code/widgets"));
        project.host = Some("build-box".to_owned());
        let defaults = WorktreeSettings {
            worktree_directory: "~/trees/{project}".to_owned(),
            branch_prefix: String::new(),
        };

        let (_, folder) = planned_worktree(
            &project,
            &defaults,
            "feat",
            true,
            Some(Path::new("/home/dev")),
        );

        assert_eq!(folder, WorktreeId::new("/home/dev/trees/widgets/feat"));
    }
}
