//! The New Worktree sheet. Create stays up through the pre-create hook and git's add, so its Cancel
//! can stop them. See docs/design/worktrees/creating.md.

mod form_rows;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Subscription,
    Task, Window, actions, div, prelude::*, px,
};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{Client, ClientError};
use multishell_platform::is_keyboard_navigation_on;
use multishell_ui::components::sheet::{
    button_row, progress_note, recolor_fields_with_window, sheet_button, sheet_field_colors,
    sheet_frame, sheet_rows, sheet_theme,
};
use multishell_ui::components::sheet_form::sheet_form;
use multishell_ui::components::system_button::SystemButtonStyle::{Disabled, Plain, Prominent};
use multishell_ui::components::tab_stepping;
use multishell_ui::components::text_field::{
    FocusNextField, FocusPreviousField, TextField, TextFieldEvent, focus_next_field,
    focus_previous_field,
};
use multishell_ui::key_binding::{Shortcut, cancel_shortcuts};
use multishell_ui::metrics::DISABLED_OPACITY;
use multishell_ui::theme::Theme;
use tokio::sync::oneshot;

use super::creation::{CreationFailure, NewWorktree, create_worktree, planned_worktree};
use super::new_worktree_draft::{NewWorktreeDraft, dashing_unusual_characters};
use super::stage_view::stage_wording;
use super::stages;
use crate::abbreviated_path::local_home_for;
use crate::account_folders::home_directory;
use crate::agent_launch::{find_agents_if_unanswered, new_tab_agents_on};
use crate::app::log_error;
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::show_alert;
use crate::dialogs::ask_failure::AskFailure;
use crate::git_state::default_branch_of;
use crate::hosts::Hosts;
use crate::shared_settings::project_in_force;
use crate::words::t;
use crate::workspace::SheetClosed;
use crate::workspace_state::{WorkspaceState, saved_workspace};

const SHEET_WIDTH: f32 = 520.0;
/// The task field grows from the first to the last, then scrolls.
const TASK_LINES: std::ops::RangeInclusive<usize> = 3..=8;

pub(crate) const KEY_CONTEXT: &str = "NewWorktreeSheet";

actions!(new_worktree_sheet, [Create, Cancel]);

/// The sheet's own keys, for when none of its fields has the keyboard.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    let mut shortcuts = cancel_shortcuts(Cancel);
    shortcuts.push(("enter", Box::new(Create)));
    shortcuts.extend(tab_stepping::shortcuts());
    shortcuts
}

/// The pop-up whose list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SheetMenu {
    Project,
    BaseBranch,
    ExistingBranch,
    Agent,
}

pub(crate) struct NewWorktreeSheet {
    draft: NewWorktreeDraft,
    /// Removed, it takes the sheet with it, whatever the picker is on by then.
    opened_for: Option<ProjectId>,
    branch_field: Entity<TextField>,
    task_field: Entity<TextField>,
    /// Has the keyboard where no field can, so Return and Escape still work.
    keyboard_rest: FocusHandle,
    menu: Option<SheetMenu>,
    /// The folder of the create under way, which keeps the sheet up.
    creating: Option<WorktreeId>,
    /// Ends that create, whatever it is waiting for; taken by the first Cancel.
    stop_creating: Option<oneshot::Sender<()>>,
    /// The picked project's branch read; picking another drops it.
    loading: Option<Task<()>>,
    rows_scroll: ScrollHandle,
    _events: [Subscription; 5],
}

impl EventEmitter<SheetClosed> for NewWorktreeSheet {}

/// What the plan for the draft says: the branch as git gets it, the folder,
/// and the prefix the field shows in front of what is typed.
struct Plan {
    qualified: String,
    folder: WorktreeId,
    prefix: String,
    project_name: String,
    /// This machine's, for a local folder; a remote one is shown whole.
    home: Option<PathBuf>,
}

impl NewWorktreeSheet {
    pub(crate) fn title() -> String {
        t!("sheet-new-worktree")
    }

    /// `None` leaves the project picker blank.
    pub(crate) fn new(
        project: Option<ProjectId>,
        window: &mut Window,
        cx: &mut Context<NewWorktreeSheet>,
    ) -> NewWorktreeSheet {
        let colors = sheet_field_colors(sheet_theme(window, cx));
        let branch_field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .rewriting_text(dashing_unusual_characters)
                .with_placeholder(t!("sheet-branch-prompt").into())
                .spoken_as(t!("sheet-branch"))
        });
        let task_field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .multi_line(TASK_LINES)
                .aligned_right()
                .with_placeholder(t!("sheet-task-prompt").into())
                .spoken_as(t!("sheet-task"))
        });
        let keyboard_rest = cx.focus_handle();
        let has_projects = saved_workspace(cx).is_some_and(|it| !it.projects.is_empty());
        if has_projects {
            window.focus(&branch_field.focus_handle(cx), cx);
        } else {
            window.focus(&keyboard_rest, cx);
        }
        let field_gone = cx.on_focus_lost(window, |sheet, window, cx| {
            tab_stepping::rest_keyboard_on(&sheet.keyboard_rest, window, cx);
        });
        let branch_events =
            cx.subscribe_in(&branch_field, window, |sheet, _, event, window, cx| {
                match event {
                    // Text still being composed reaches here unchanged.
                    TextFieldEvent::Changed(text) => {
                        sheet.draft.branch = dashing_unusual_characters(text);
                    }
                    TextFieldEvent::Commit(_) => sheet.create(window, cx),
                    TextFieldEvent::Cancel => sheet.cancel(cx),
                }
                cx.notify();
            });
        let task_events = cx.subscribe_in(&task_field, window, |sheet, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed(text) => sheet.draft.task = text.clone(),
                TextFieldEvent::Commit(_) => sheet.create(window, cx),
                TextFieldEvent::Cancel => sheet.cancel(cx),
            }
            cx.notify();
        });
        let project_changes = cx.observe_global::<WorkspaceState>(|sheet, cx| {
            let Some(workspace) = saved_workspace(cx) else {
                return;
            };
            let is_listed = |id| workspace.project(id).is_some();
            if sheet.opened_for.as_ref().is_some_and(|it| !is_listed(it)) {
                cx.emit(SheetClosed);
                return;
            }
            let had_project = sheet.draft.project().is_some();
            sheet
                .draft
                .forget_project_unless_in(workspace.projects.iter().map(|it| it.id()));
            if had_project && sheet.draft.project().is_none() {
                sheet.fit_to_project(cx);
            }
        });
        let recolors =
            recolor_fields_with_window(vec![branch_field.clone(), task_field.clone()], window, cx);
        let mut sheet = NewWorktreeSheet {
            draft: NewWorktreeDraft::new(project.clone()),
            opened_for: project,
            branch_field,
            task_field,
            keyboard_rest,
            menu: None,
            creating: None,
            stop_creating: None,
            loading: None,
            rows_scroll: ScrollHandle::new(),
            _events: [
                branch_events,
                task_events,
                project_changes,
                recolors,
                field_gone,
            ],
        };
        sheet.fit_to_project(cx);
        sheet
    }

    fn pick_project(&mut self, project: ProjectId, cx: &mut Context<NewWorktreeSheet>) {
        if self.draft.pick_project(project) {
            self.fit_to_project(cx);
        }
    }

    /// The agent rows as the picked project has them, and its branches read.
    fn fit_to_project(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        let host = self.picked_host(cx);
        find_agents_if_unanswered(host.as_deref(), cx);
        let project = self
            .picked_project(cx)
            .map(|(workspace, project)| (workspace, project_in_force(project, cx)));
        self.draft.fit_agent(
            project
                .as_ref()
                .is_some_and(|(workspace, it)| workspace.auto_starts_agent_on_create(it)),
            project
                .as_ref()
                .and_then(|(workspace, it)| workspace.effective_agent_id(it))
                .map(str::to_owned),
            self.offered_agents(cx),
        );
        self.read_branches(cx);
        cx.notify();
    }

    fn picked_project<'a>(&self, cx: &'a App) -> Option<(&'a SavedWorkspace, &'a Project)> {
        let workspace = saved_workspace(cx)?;
        Some((workspace, workspace.project(self.draft.project()?)?))
    }

    fn picked_host(&self, cx: &App) -> Option<HostName> {
        self.picked_project(cx)?.1.host.clone()
    }

    /// Asked of the project's host; a read for a project left is dropped with
    /// its task.
    fn read_branches(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        let Some((_, project)) = self.picked_project(cx) else {
            self.loading = None;
            return;
        };
        let project = project_in_force(project, cx);
        let (id, host) = (project.id().clone(), project.host.clone());
        let Some(client) = Hosts::client(host.as_deref(), cx) else {
            let failure = AskFailure::of(host.as_deref(), &ClientError::Disconnected);
            self.draft.fail_loading(&id, failure);
            self.loading = None;
            return;
        };
        self.loading = Some(cx.spawn(async move |sheet, cx| {
            let folder = project.folder().to_path_buf();
            let default_branch_override = project.settings.default_branch;
            let read = client
                .new_worktree_branches(folder, default_branch_override)
                .await;
            let _closed = sheet.update(cx, |sheet, cx| {
                match read {
                    Ok(read) => {
                        let checked_out = sheet.checked_out(cx);
                        let read = read.or_from_scan(default_branch_of(&id, cx));
                        sheet.draft.finish_loading(&id, read, &checked_out);
                    }
                    Err(error) => {
                        log_error("reading a project's branches", &error);
                        let failure = AskFailure::of(host.as_deref(), &error);
                        sheet.draft.fail_loading(&id, failure);
                    }
                }
                cx.notify();
            });
        }));
    }

    /// `host` is connected again, so branches it could not give are asked for.
    pub(crate) fn hear_host_back(
        &mut self,
        host: Option<&str>,
        cx: &mut Context<NewWorktreeSheet>,
    ) {
        if self.draft.branches_unread().is_some() && self.picked_host(cx).as_deref() == host {
            self.read_branches(cx);
            cx.notify();
        }
    }

    fn checked_out(&self, cx: &App) -> BTreeSet<String> {
        saved_workspace(cx)
            .zip(self.draft.project())
            .map(|(workspace, project)| branches_checked_out(workspace, project))
            .unwrap_or_default()
    }

    fn plan(&self, cx: &App) -> Option<Plan> {
        let (workspace, project) = self.picked_project(cx)?;
        let project = &project_in_force(project, cx);
        let client = Hosts::client(project.host.as_deref(), cx);
        let (qualified, folder) = planned_worktree(
            project,
            &workspace.worktree_defaults,
            &self.draft.branch,
            self.draft.creates_branch,
            client.as_ref().and_then(Client::home),
        );
        let prefix = project
            .settings
            .effective_worktree_settings(&workspace.worktree_defaults)
            .branch_prefix;
        Some(Plan {
            qualified,
            folder,
            prefix,
            project_name: project.name(),
            home: local_home_for(project, home_directory().as_deref()).map(Path::to_owned),
        })
    }

    /// The agents a first tab could start, as the New Tab menu offers them.
    fn offered_agents(&self, cx: &App) -> Vec<String> {
        new_tab_agents_on(self.picked_host(cx).as_deref(), cx)
    }

    /// The host's scan can land while the sheet is up.
    fn offer_agents(&mut self, cx: &App) {
        let offered = self.offered_agents(cx);
        if offered != self.draft.offered_agent_ids {
            self.draft.offer_agents(offered);
        }
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<NewWorktreeSheet>) {
        let (Some(plan), Some(project)) = (self.plan(cx), self.draft.project()) else {
            return;
        };
        let checked_out = self.checked_out(cx);
        if self.creating.is_some() || !self.draft.can_create(&checked_out, &plan.qualified) {
            return;
        }
        let order = NewWorktree {
            project: project.clone(),
            branch: self.draft.branch_choice(),
            selects: true,
            first_tab: self.draft.first_tab(),
        };
        let sheet = cx.weak_entity();
        let claimed = move |folder: &WorktreeId, cx: &mut App| {
            let _closed = sheet.update(cx, |sheet, _| {
                sheet.creating = Some(folder.clone());
            });
        };
        let (stop_creating, stopping) = oneshot::channel::<()>();
        let stopped = async move {
            if stopping.await.is_err() {
                // The sheet went with nothing cancelled.
                std::future::pending::<()>().await;
            }
        };
        let creating = create_worktree(order, claimed, stopped, cx);
        let had_keyboard = window.focused(cx);
        self.begin_creating(plan.folder, window, cx);
        self.stop_creating = Some(stop_creating);
        cx.spawn_in(window, async move |sheet, cx| {
            let created = creating.await;
            let (failure, alerted) = match created {
                Ok(created) => (None, created.alert.or(created.missing_port)),
                Err(failure) => (Some(failure), None),
            };
            let _closed = sheet.update_in(cx, |sheet, window, cx| {
                sheet.creating = None;
                sheet.stop_creating = None;
                match (&failure, had_keyboard) {
                    (Some(CreationFailure::HostAway(_)), Some(field)) => window.focus(&field, cx),
                    (Some(CreationFailure::HostAway(_)), None) => {}
                    _ => cx.emit(SheetClosed),
                }
                cx.notify();
                if let Some(words) = failure.and_then(failure_words) {
                    drop(show_alert(&words, window, cx));
                }
            });
            // Apart from the sheet, which can be gone by now.
            if let Some(words) = alerted {
                let _closed = cx.update(|_, cx| crate::dialogs::alerts::alert(&words, cx));
            }
        })
        .detach();
    }

    /// The rows take no input from here on, so no field keeps the keyboard.
    fn begin_creating(
        &mut self,
        folder: WorktreeId,
        window: &mut Window,
        cx: &mut Context<NewWorktreeSheet>,
    ) {
        window.focus(&self.keyboard_rest, cx);
        self.creating = Some(folder);
        self.menu = None;
        cx.notify();
    }

    /// To Cancel alone while the worktree is being made, its rows passed by.
    fn can_tab(&self) -> bool {
        self.creating.is_none() || is_keyboard_navigation_on()
    }

    /// Stops the read of the project's file, the pre-create hook or git's add, whichever runs.
    fn cancel(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        if self.creating.is_none() {
            cx.emit(SheetClosed);
        } else if let Some(stop) = self.stop_creating.take() {
            let _already_over = stop.send(());
        }
    }

    fn toggle_menu(&mut self, menu: SheetMenu, cx: &mut Context<NewWorktreeSheet>) {
        if self.creating.is_some() {
            return;
        }
        self.menu = match self.menu {
            Some(open) if open == menu => None,
            _ => Some(menu),
        };
        cx.notify();
    }

    fn choose_mode(&mut self, creates: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        let checked_out = self.checked_out(cx);
        self.draft.set_creates_branch(creates, &checked_out);
        self.menu = None;
        if creates {
            // The field shows what was typed before the visit to the picker.
            let typed = self.draft.branch.clone();
            self.branch_field
                .update(cx, |field, cx| field.set_text(&typed, cx));
            window.focus(&self.branch_field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn qualified_branch<'a>(&'a self, plan: Option<&'a Plan>) -> &'a str {
        plan.map_or_else(|| self.draft.trimmed_branch(), |it| &it.qualified)
    }

    /// Cancel and Create, beside what a create is doing.
    fn buttons(&self, can_create: bool, theme: &Theme, window: &Window, cx: &Context<Self>) -> Div {
        let progress = self
            .creating
            .as_ref()
            .map(|folder| progress_note(progress_text(stages::stage_of(folder, cx)), theme));
        let button = |id, label, style| sheet_button(id, label, style, theme, window);
        let cancel = button("sheet-cancel", t!("action-cancel"), Plain)
            .on_click(cx.listener(|sheet, _, _, cx| sheet.cancel(cx)));
        let create_style = if can_create { Prominent } else { Disabled };
        let create = button("sheet-create", self.draft.create_title(), create_style)
            .on_click(cx.listener(|sheet, _, window, cx| sheet.create(window, cx)));
        button_row(progress).child(cancel).child(create)
    }
}

/// The project's branches a worktree already has, which git will not check out twice.
fn branches_checked_out(workspace: &SavedWorkspace, project: &ProjectId) -> BTreeSet<String> {
    workspace
        .worktrees_of(project)
        .filter_map(|it| it.branch.clone())
        .collect()
}

/// The step Cancel can stop, else that the worktree is being made at all.
fn progress_text(stage: Option<&stages::WorktreeStage>) -> String {
    stage
        .filter(|it| it.stage.is_cancellable_from_sheet())
        .map_or_else(
            || t!("step-creating-worktree"),
            |stage| stage_wording(stage).0,
        )
}

/// `None` for what ends the create with nothing to say.
fn failure_words(failure: CreationFailure) -> Option<AlertWords> {
    match failure {
        CreationFailure::HostAway(words) | CreationFailure::Refused(words) => Some(words),
        CreationFailure::InvalidBranchName(name) => {
            let why = t!("error-invalid-branch-name", name = name);
            failure_words(CreationFailure::not_created(why))
        }
        CreationFailure::Busy => {
            failure_words(CreationFailure::not_created(t!("error-worktree-busy")))
        }
        CreationFailure::NoProject | CreationFailure::Stopped => None,
    }
}

impl Render for NewWorktreeSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.offer_agents(cx);
        let theme = sheet_theme(window, cx);
        let plan = self.plan(cx);
        let checked_out = self.checked_out(cx);
        let is_creating = self.creating.is_some();
        let qualified = self.qualified_branch(plan.as_ref());
        let can_create = self.draft.can_create(&checked_out, qualified) && !is_creating;
        let subtitle = match &plan {
            Some(plan) => t!("sheet-creates-from", project = plan.project_name.clone()),
            None => t!("sheet-creates-from-chosen"),
        };
        let groups = self.form_groups(plan.as_ref(), &checked_out, theme, window, cx);
        let form = sheet_form(groups, theme).into_any_element();
        let buttons = self.buttons(can_create, theme, window, cx);
        let close_menu = cx.listener(|sheet: &mut NewWorktreeSheet, _: &(), _, cx| {
            if sheet.menu.take().is_some() {
                cx.notify();
            }
        });
        let rows = sheet_rows(
            vec![form],
            &self.rows_scroll,
            move |window, cx| close_menu(&(), window, cx),
            theme,
            window,
            cx,
        );
        let body = div()
            .id("sheet-body")
            .relative()
            .min_h_0()
            .flex()
            .flex_col()
            .child(rows.when(is_creating, |rows| rows.opacity(DISABLED_OPACITY)))
            .when(is_creating, |body| {
                body.key_context(tab_stepping::PASSED_BY_KEY_CONTEXT)
                    .child(div().absolute().inset_0().block_mouse_except_scroll())
            });
        sheet_frame(NewWorktreeSheet::title(), subtitle, body, buttons, theme)
            .w(px(SHEET_WIDTH))
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|sheet, _: &Create, window, cx| sheet.create(window, cx)))
            .on_action(cx.listener(|sheet, _: &Cancel, _, cx| sheet.cancel(cx)))
            .on_action(cx.listener(|sheet, _: &FocusNextField, window, cx| {
                if sheet.can_tab() {
                    focus_next_field(window, cx);
                }
            }))
            .on_action(cx.listener(|sheet, _: &FocusPreviousField, window, cx| {
                if sheet.can_tab() {
                    focus_previous_field(window, cx);
                }
            }))
            // Apart from the frame, where a click beside a field would take its keyboard.
            .child(div().absolute().track_focus(&self.keyboard_rest))
    }
}

#[cfg(test)]
mod drawn_sheet_tests;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{EntityInputHandler, TestAppContext, VisualTestContext, WindowHandle};
    use multishell_core::model::worktree::Worktree;

    use multishell_ui::appearance::set_default_appearance_for_test;

    use multishell_ui::nodes_for_test::SpokenNodes;
    use tempfile::TempDir;

    use super::*;
    use crate::workspace_state::change;

    #[test]
    fn a_name_git_refuses_is_told_as_the_branch_field_tells_it() {
        let failure = CreationFailure::InvalidBranchName("a..b".to_owned());

        let words = failure_words(failure).unwrap();

        assert_eq!(words.title, "Worktree not created");
        assert_eq!(words.message, "git will not take a..b as a branch name.");
    }

    #[test]
    fn only_a_branch_a_worktree_of_the_same_project_is_on_counts_as_checked_out() {
        let row = |folder: &str, project: &str, branch: Option<&str>| {
            let mut worktree =
                Worktree::new(Path::new(folder), ProjectId::new(project), "abc".to_owned());
            worktree.branch = branch.map(str::to_owned);
            worktree
        };
        let workspace = SavedWorkspace {
            worktrees: vec![
                row("/repos/widgets", WIDGETS, Some("main")),
                row("/repos/widgets-detached", WIDGETS, None),
                row("/repos/gadgets", GADGETS, Some("feat")),
            ],
            ..SavedWorkspace::default()
        };

        let checked_out = branches_checked_out(&workspace, &ProjectId::new(WIDGETS));

        assert_eq!(checked_out, BTreeSet::from(["main".to_owned()]));
    }

    pub(super) const WIDGETS: &str = "/repos/widgets";
    pub(super) const GADGETS: &str = "/repos/gadgets";

    pub(super) fn set_appearance(cx: &mut TestAppContext) {
        cx.update(|cx| {
            set_default_appearance_for_test(cx);
        });
    }

    pub(super) fn context_with_two_projects() -> (TempDir, TestAppContext) {
        let (folder, mut store) = crate::workspace_state::empty_store_for_test();
        store.add_project(Path::new(WIDGETS), None);
        store.add_project(Path::new(GADGETS), None);
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            crate::key_bindings::bind_text_field_for_test(cx);
            crate::workspace_state::set_store_for_test(store, cx);
        });
        set_appearance(&mut cx);
        (folder, cx)
    }

    #[test]
    fn a_click_on_an_item_of_an_open_pop_up_takes_its_choice_and_closes_the_list() {
        let (_folder, mut cx) = context_with_two_projects();
        let (sheet, cx) = cx.add_window_view(|window, cx| {
            NewWorktreeSheet::new(Some(ProjectId::new(WIDGETS)), window, cx)
        });
        let button = cx.debug_bounds("sheet-pop-up Project").unwrap();
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        let item = cx.debug_bounds("context-menu-item 1").unwrap();

        cx.simulate_click(item.center(), gpui::Modifiers::none());

        sheet.read_with(cx, |sheet, _| {
            assert_eq!(sheet.draft.project(), Some(&ProjectId::new(GADGETS)));
            assert_eq!(sheet.menu, None);
        });
    }

    #[test]
    fn a_click_on_an_item_drawn_over_its_own_button_in_a_short_window_takes_its_choice() {
        const ITEMS: [&str; 8] = [
            "context-menu-item 0",
            "context-menu-item 1",
            "context-menu-item 2",
            "context-menu-item 3",
            "context-menu-item 4",
            "context-menu-item 5",
            "context-menu-item 6",
            "context-menu-item 7",
        ];
        let (_folder, mut cx) = context_with_two_projects();
        let project = |index: usize| ProjectId::new(format!("/repos/p{index}"));
        cx.update(|cx| {
            change(cx, |store| {
                store.remove_project(&ProjectId::new(WIDGETS));
                store.remove_project(&ProjectId::new(GADGETS));
                for index in 0..ITEMS.len() {
                    store.add_project(&project(index), None);
                }
            });
        });
        let (sheet, cx) =
            cx.add_window_view(|window, cx| NewWorktreeSheet::new(Some(project(0)), window, cx));
        let button = cx.debug_bounds("sheet-pop-up Project").unwrap();
        let footer = cx.debug_bounds("sheet-create").unwrap().size.height;
        cx.simulate_resize(gpui::size(px(600.0), button.bottom() + footer + px(60.0)));
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        let button = cx.debug_bounds("sheet-pop-up Project").unwrap();
        let (index, covered) = (1..ITEMS.len())
            .filter_map(|index| Some((index, cx.debug_bounds(ITEMS[index])?.intersect(&button))))
            .find(|(_, covered)| covered.contains(&covered.center()))
            .unwrap();

        cx.simulate_click(covered.center(), gpui::Modifiers::none());

        sheet.read_with(cx, |sheet, _| {
            assert_eq!(sheet.draft.project(), Some(&project(index)));
            assert_eq!(sheet.menu, None);
        });
    }

    #[test]
    fn a_screen_reader_is_given_the_sheets_words_and_its_controls_by_their_rows() {
        let (_folder, mut cx) = context_with_two_projects();
        let (_sheet, cx) = cx.add_window_view(|window, cx| {
            NewWorktreeSheet::new(Some(ProjectId::new(WIDGETS)), window, cx)
        });

        let nodes = SpokenNodes::of(cx);

        assert_eq!(nodes.labels("Dialog"), ["New Worktree"]);
        assert_eq!(nodes.labels("TextInput"), ["Branch:"]);
        let project = nodes.labelled("Project:");
        assert_eq!(project.len(), 1);
        assert_eq!(project[0].value, "widgets");
        let words = nodes.values("Label");
        for said in ["New Worktree", "Project:", "Branch:", "Location:"] {
            assert!(words.contains(&said), "{said} in {words:?}");
        }
        assert!(nodes.labels("Button").contains(&"Cancel"));
    }

    fn sheet_creating_in_widgets() -> (TempDir, TestAppContext, WindowHandle<NewWorktreeSheet>) {
        let (folder, mut cx) = context_with_two_projects();
        let window = cx.add_window(|window, cx| {
            NewWorktreeSheet::new(Some(ProjectId::new(WIDGETS)), window, cx)
        });
        (folder, cx, window)
    }

    #[test]
    fn an_unusual_character_typed_mid_name_becomes_a_dash_with_the_caret_after_it() {
        let (_folder, cx, window) = sheet_creating_in_widgets();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        visual.run_until_parked();

        visual.simulate_input("fixlogin");
        visual.simulate_keystrokes("left left left left left");
        visual.simulate_input("#a");

        let branch = window
            .update(&mut visual, |sheet, _, _| sheet.draft.branch.clone())
            .unwrap();
        assert_eq!(branch, "fix-alogin");
    }

    #[test]
    fn an_accent_being_composed_is_left_for_the_letter_it_lands_on() {
        let (_folder, cx, window) = sheet_creating_in_widgets();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        visual.run_until_parked();
        visual.simulate_input("caf");
        let field = window
            .update(&mut visual, |sheet, _, _| sheet.branch_field.clone())
            .unwrap();

        field.update_in(&mut visual, |field, window, cx| {
            field.replace_and_mark_text_in_range(None, "\u{b4}", Some(1..1), window, cx);
        });
        visual.run_until_parked();
        let composing = field.update_in(&mut visual, |field, window, cx| {
            field.marked_text_range(window, cx)
        });
        field.update_in(&mut visual, |field, window, cx| {
            field.replace_text_in_range(None, "\u{e9}", window, cx);
        });
        visual.run_until_parked();

        let branch = window
            .update(&mut visual, |sheet, _, _| sheet.draft.branch.clone())
            .unwrap();
        assert_eq!((composing, branch.as_str()), (Some(3..4), "caf\u{e9}"));
    }
}
