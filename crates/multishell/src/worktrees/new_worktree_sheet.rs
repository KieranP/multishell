//! The New Worktree sheet: the project, a new branch and its base or an
//! existing one, the folder, and whether the first tab starts an agent on a
//! task. Create stays up through the pre-create hook and git's add so its
//! Cancel can stop them. See Docs/design/worktrees/creating-and-removing.md.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, ScrollHandle,
    Subscription, Task, Window, actions, div, prelude::*, px, svg, white,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ShortcutCommand;
use multishell_daemon::Client;

use super::creation::{CreationFailure, NewWorktree, create_worktree, planned_worktree};
use super::new_worktree_draft::{
    NewWorktreeDraft, dashing_unusual_characters, planned_location, project_picker_labels,
};
use super::stage_view::stage_wording;
use super::stages;
use crate::agent_launch::{agent_display_name, known_agents, new_tab_agent_ids};
use crate::alerts::show_alert;
use crate::app::Shortcut;
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuButton, MenuPlacement, context_menu, dismissing,
};
use crate::components::grouped_form::{
    form_note, form_pop_up, form_row, grouped_form, tall_form_row, unlabelled_form_row,
};
use crate::components::knob_toggle::{KnobToggleColors, SwitchFace, knob_switch};
use crate::components::screen_reader::{DisabledControl, read_text};
use crate::components::segmented_control::{Segment, SegmentedControlColors, segmented_control};
use crate::components::sheet::{
    button_row, field_box, progress_note, recolor_fields_with_system, sheet_field_colors,
    sheet_frame, sheet_rows, sheet_theme,
};
use crate::components::system_colors::{system_blue, system_yellow};
use crate::components::text_field::{
    FocusNextField, FocusPreviousField, TextField, TextFieldEvent,
};
use crate::hosts::Hosts;
use crate::icons::Icon;
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::metrics::HAIRLINE_THICKNESS;
use crate::project_glyphs::project_glyph;
use crate::shared_settings::project_in_force;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{WorkspaceState, saved_workspace};

const SHEET_WIDTH: f32 = 520.0;
/// What AppKit's grouped form leaves above and below its cards.
const FORM_TOP_INSET: f32 = 20.0;
const FORM_BOTTOM_INSET: f32 = 13.0;
/// The branch prefix and field together.
const BRANCH_CONTROL_WIDTH: f32 = 252.0;
const CONTROL_TEXT_SIZE: f32 = 13.0;
const LOCATION_TEXT_SIZE: f32 = 11.0;
/// AppKit's switch in a form row.
const SWITCH_FACE: SwitchFace = SwitchFace {
    track_width: 36.0,
    track_height: 16.0,
    knob_width: 20.0,
    knob_inset: 2.0,
};
const MARK_SIZE: f32 = 11.0;
const PROJECT_ICON_SIZE: f32 = 13.0;
/// As Swift's task field grew, then scrolled.
const TASK_LINES: std::ops::RangeInclusive<usize> = 3..=8;
/// Create while it is off, and every row while the worktree is being made.
const DISABLED_OPACITY: f32 = 0.5;

pub(crate) const KEY_CONTEXT: &str = "NewWorktreeSheet";

actions!(new_worktree_sheet, [Create, Cancel]);

/// The sheet's own keys, for when none of its fields has the keyboard.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(Create)),
        ("escape", Box::new(Cancel)),
        ("tab", Box::new(FocusNextField)),
        ("shift-tab", Box::new(FocusPreviousField)),
    ]
}

pub(crate) enum NewWorktreeSheetEvent {
    Closed,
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
    creating: Option<PathBuf>,
    /// The picked project's branch read; picking another drops it.
    loading: Option<Task<()>>,
    rows_scroll: ScrollHandle,
    _events: [Subscription; 5],
}

impl EventEmitter<NewWorktreeSheetEvent> for NewWorktreeSheet {}

/// What the plan for the draft says: the branch as git gets it, the folder,
/// and the prefix the field shows in front of what is typed.
struct Plan {
    qualified: String,
    folder: PathBuf,
    prefix: String,
    project_name: String,
    /// This machine's, for a local folder; a remote one is shown whole.
    home: Option<PathBuf>,
}

impl NewWorktreeSheet {
    /// `None` leaves the project picker blank.
    pub(crate) fn new(
        project: Option<ProjectId>,
        window: &mut Window,
        cx: &mut Context<NewWorktreeSheet>,
    ) -> NewWorktreeSheet {
        let colors = sheet_field_colors(sheet_theme(window));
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
            window.focus(&sheet.keyboard_rest, cx);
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
                cx.emit(NewWorktreeSheetEvent::Closed);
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
            recolor_fields_with_system(vec![branch_field.clone(), task_field.clone()], window, cx);
        let mut sheet = NewWorktreeSheet {
            draft: NewWorktreeDraft::new(project.clone()),
            opened_for: project,
            branch_field,
            task_field,
            keyboard_rest,
            menu: None,
            creating: None,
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

    /// The agent rows as the picked project has them, and its branches asked
    /// of its host; a read for a project left is dropped with its task.
    fn fit_to_project(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        let workspace = saved_workspace(cx);
        let project = workspace
            .zip(self.draft.project())
            .and_then(|(workspace, id)| {
                let project = project_in_force(workspace.project(id)?, cx);
                Some((workspace, project))
            });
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
        let asked = project.and_then(|(_, project)| {
            let client = Hosts::client(project.host.as_deref(), cx)?;
            Some((
                project.id().clone(),
                client,
                project.folder().to_path_buf(),
                project.settings.default_branch.clone(),
            ))
        });
        self.loading = asked.map(|(id, client, folder, default_branch)| {
            cx.spawn(async move |sheet, cx| {
                let Ok(read) = client.new_worktree_branches(folder, default_branch).await else {
                    return;
                };
                let _closed = sheet.update(cx, |sheet, cx| {
                    let checked_out = sheet.checked_out(cx);
                    sheet.draft.finish_loading(&id, read, &checked_out);
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    /// The project's branches a worktree already has, which git will not
    /// check out twice; none while no project is picked.
    fn checked_out(&self, cx: &App) -> BTreeSet<String> {
        saved_workspace(cx)
            .zip(self.draft.project())
            .map(|(workspace, project)| {
                workspace
                    .worktrees_of(project)
                    .filter_map(|it| it.branch.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn plan(&self, cx: &App) -> Option<Plan> {
        let workspace = saved_workspace(cx)?;
        let project = &project_in_force(workspace.project(self.draft.project()?)?, cx);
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
            home: project.host.is_none().then(std::env::home_dir).flatten(),
        })
    }

    /// The agents a first tab could start, as the New Tab menu offers them.
    fn offered_agents(&self, cx: &App) -> Vec<String> {
        let Some(workspace) = saved_workspace(cx) else {
            return Vec::new();
        };
        let host = self
            .draft
            .project()
            .and_then(|id| workspace.project(id))
            .and_then(|it| it.host.as_deref());
        new_tab_agent_ids(known_agents(host, cx), &workspace.custom_agent_command)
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
            branch: self.draft.branch.clone(),
            creates_branch: self.draft.creates_branch,
            start_point: self.draft.start_point(),
            selects: true,
            first_tab: self.draft.first_tab(),
        };
        let sheet = cx.weak_entity();
        let claimed = move |folder: &Path, cx: &mut App| {
            let _closed = sheet.update(cx, |sheet, _| {
                sheet.creating = Some(folder.to_path_buf());
            });
        };
        let creating = create_worktree(order, claimed, std::future::pending(), cx);
        self.begin_creating(plan.folder, window, cx);
        cx.spawn_in(window, async move |sheet, cx| {
            let created = creating.await;
            let (failure, alerted) = match created {
                Ok(created) => (None, created.alert),
                Err(failure) => (Some(failure), None),
            };
            let _closed = sheet.update_in(cx, |sheet, window, cx| {
                sheet.creating = None;
                cx.emit(NewWorktreeSheetEvent::Closed);
                if let Some(failure) = failure {
                    alert(failure, window, cx);
                }
            });
            // Apart from the sheet, which can be gone by now.
            if let Some(words) = alerted {
                let _closed = cx.update(|_, cx| crate::workspace::alert(&words, cx));
            }
        })
        .detach();
    }

    /// The rows take no input from here on, so no field keeps the keyboard.
    fn begin_creating(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<NewWorktreeSheet>,
    ) {
        window.focus(&self.keyboard_rest, cx);
        self.creating = Some(folder);
        self.menu = None;
        cx.notify();
    }

    /// Stops the pre-create hook or git's add, whichever runs.
    fn cancel(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        match &self.creating {
            Some(folder) => stages::cancel(folder, cx),
            None => cx.emit(NewWorktreeSheetEvent::Closed),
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

    /// The pop-up for `menu`, its list under it while open.
    fn pop_up(
        &self,
        menu: SheetMenu,
        chosen: Chosen,
        label: String,
        items: Vec<ContextMenuItem>,
        theme: &Theme,
        cx: &Context<NewWorktreeSheet>,
    ) -> AnyElement {
        let list = (self.menu == Some(menu)).then(|| {
            let dismiss = dismissing(menu, |sheet: &mut NewWorktreeSheet| &mut sheet.menu, cx);
            div()
                .absolute()
                .top_full()
                .left_0()
                .debug_selector(|| "sheet-pop-up-list".to_owned())
                .child(context_menu(
                    MenuPlacement::PopUp,
                    items,
                    ContextMenuColors::of(theme),
                    CONTROL_TEXT_SIZE,
                    dismiss,
                ))
        });
        form_pop_up(
            ("sheet-pop-up", menu as usize),
            label,
            chosen.text,
            chosen.icon,
            theme,
        )
        .debug_selector(move || format!("sheet-pop-up {menu:?}"))
        .on_menu_press(cx.listener(move |sheet, _, _, cx| sheet.toggle_menu(menu, cx)))
        .children(list)
        .into_any_element()
    }

    /// One item per choice, the chosen one checked, each picking itself.
    fn choices(
        &self,
        names: &[String],
        chosen: &str,
        mark_color: Hsla,
        choice: Choice,
        cx: &Context<NewWorktreeSheet>,
    ) -> Vec<ContextMenuItem> {
        names
            .iter()
            .map(|name| {
                let picked = name.clone();
                ContextMenuItem::new(
                    (choice.label_of)(name),
                    cx.listener(move |sheet, _, _, cx| {
                        (choice.pick)(&mut sheet.draft, picked.clone());
                        sheet.menu = None;
                        cx.notify();
                    }),
                )
                .with_check(name == chosen, MARK_SIZE, mark_color)
            })
            .collect()
    }

    /// Lists every project by its icon, or none picked; picking one re-reads
    /// its branches.
    fn project_row(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let workspace = saved_workspace(cx)?;
        let mark = theme.interface_color(InterfaceColorKey::Text, InterfaceSection::QuickSwitcher);
        let home = std::env::home_dir();
        let labels = project_picker_labels(&workspace.projects, home.as_deref());
        let label_of = |id: &ProjectId| labels.get(id).cloned().unwrap_or_default();
        let picked = self.draft.project();
        let items = workspace
            .projects
            .iter()
            .map(|project| {
                let id = project.id().clone();
                let is_picked = picked == Some(&id);
                ContextMenuItem::new(
                    label_of(&id),
                    cx.listener(move |sheet, _, _, cx| {
                        sheet.menu = None;
                        sheet.pick_project(id.clone(), cx);
                    }),
                )
                .with_check(is_picked, MARK_SIZE, mark)
                .with_icon(project_icon(project, mark, cx))
            })
            .collect();
        let chosen = picked.map_or_else(|| t!("sheet-choose-project"), label_of);
        let icon = picked
            .and_then(|id| workspace.project(id))
            .map(|project| project_icon(project, mark, cx));
        let picker = self.pop_up(
            SheetMenu::Project,
            Chosen { text: chosen, icon },
            t!("sheet-project"),
            items,
            theme,
            cx,
        );
        Some(form_row(t!("sheet-project"), picker).into_any_element())
    }

    fn branch_rows(
        &self,
        prefix: &str,
        qualified: &str,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let checked_out = self.checked_out(cx);
        let draft = &self.draft;
        let mut rows = Vec::new();
        if draft.creates_branch {
            let prefix = (!prefix.is_empty()).then(|| {
                read_text("sheet-branch-prefix", prefix.to_owned())
                    .flex_none()
                    .font_family(MONOSPACED_FAMILY)
                    .text_color(color(InterfaceColorKey::TextSecondary))
            });
            let field = div()
                .flex_none()
                .w(px(BRANCH_CONTROL_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .children(prefix)
                .child(field_box(self.branch_field.clone(), theme));
            rows.push(
                form_row(t!("sheet-branch"), field)
                    .debug_selector(|| "sheet-branch".to_owned())
                    .into_any_element(),
            );
            if draft.is_branch_name_refused(qualified) {
                rows.push(warning_note(t!("sheet-branch-refused"), theme));
            }
            let mark = color(InterfaceColorKey::Text);
            let pick = Choice::branch(|draft, name| draft.base_branch = name);
            let mut items =
                self.choices(draft.local_branches(), &draft.base_branch, mark, pick, cx);
            if !draft.remote_branches().is_empty() {
                items.push(ContextMenuItem::Separator);
                items.extend(self.choices(
                    draft.remote_branches(),
                    &draft.base_branch,
                    mark,
                    pick,
                    cx,
                ));
            }
            let base = self.pop_up(
                SheetMenu::BaseBranch,
                Chosen::text(draft.base_branch.clone()),
                t!("sheet-based-on"),
                items,
                theme,
                cx,
            );
            rows.push(form_row(t!("sheet-based-on"), base).into_any_element());
        } else if draft.shows_all_checked_out_note(&checked_out) {
            let dim = color(InterfaceColorKey::TextSecondary);
            let text = t!("sheet-all-branches-checked-out");
            rows.push(form_note(Icon::InfoCircle, dim, text, dim).into_any_element());
        } else {
            let available = draft.available_branches(&checked_out);
            let pick = Choice::branch(|draft, name| draft.branch = name);
            let mark = color(InterfaceColorKey::Text);
            let items = self.choices(&available, &draft.branch, mark, pick, cx);
            let picker = self.pop_up(
                SheetMenu::ExistingBranch,
                Chosen::text(draft.branch.clone()),
                t!("sheet-branch"),
                items,
                theme,
                cx,
            );
            rows.push(form_row(t!("sheet-branch"), picker).into_any_element());
        }
        rows
    }

    fn agent_rows(&self, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let draft = &self.draft;
        if !draft.offers_agents() {
            return Vec::new();
        }
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let switch = knob_switch(
            "sheet-start-agent",
            t!("sheet-start-agent"),
            draft.starts_agent,
            SWITCH_FACE,
            agent_switch_colors(theme),
        )
        .debug_selector(|| "sheet-start-agent".to_owned())
        .on_click(cx.listener(|sheet, _, _, cx| {
            if sheet.creating.is_none() {
                sheet.draft.starts_agent = !sheet.draft.starts_agent;
                cx.notify();
            }
        }));
        let mut rows = vec![form_row(t!("sheet-start-agent"), switch).into_any_element()];
        if draft.starts_agent {
            let choice = Choice {
                label_of: agent_display_name,
                pick: NewWorktreeDraft::pick_agent,
            };
            let items = self.choices(
                &draft.offered_agent_ids,
                &draft.agent_id,
                color(InterfaceColorKey::Text),
                choice,
                cx,
            );
            let picker = self.pop_up(
                SheetMenu::Agent,
                Chosen::text(agent_display_name(&draft.agent_id)),
                t!("sheet-agent"),
                items,
                theme,
                cx,
            );
            rows.push(form_row(t!("sheet-agent"), picker).into_any_element());
            rows.push(
                tall_form_row(t!("sheet-task"), self.task_field.clone())
                    .debug_selector(|| "sheet-task".to_owned())
                    .into_any_element(),
            );
        }
        rows
    }
}

/// What a closed pop-up shows.
struct Chosen {
    text: String,
    icon: Option<AnyElement>,
}

impl Chosen {
    fn text(text: String) -> Chosen {
        Chosen { text, icon: None }
    }
}

/// How a pop-up's items read and what picking one does to the draft.
#[derive(Clone, Copy)]
struct Choice {
    label_of: fn(&str) -> String,
    pick: fn(&mut NewWorktreeDraft, String),
}

impl Choice {
    fn branch(pick: fn(&mut NewWorktreeDraft, String)) -> Choice {
        Choice {
            label_of: str::to_owned,
            pick,
        }
    }
}

/// Untinted, as a menu draws an item's image in its text colour.
fn project_icon(project: &Project, color: Hsla, cx: &App) -> AnyElement {
    let settings = project_in_force(project, cx).settings;
    svg()
        .flex_none()
        .path(project_glyph(settings.icon_glyph.as_deref()).path)
        .size(px(PROJECT_ICON_SIZE))
        .text_color(color)
        .into_any_element()
}

fn warning_note(text: String, theme: &Theme) -> AnyElement {
    let text_color =
        theme.interface_color(InterfaceColorKey::Text, InterfaceSection::QuickSwitcher);
    let yellow = system_yellow(theme.is_dark());
    form_note(Icon::Warning, yellow, text, text_color).into_any_element()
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

fn alert(failure: CreationFailure, window: &mut Window, cx: &mut App) {
    let (title, message) = match failure {
        CreationFailure::Refused { title, message } => (title, message),
        CreationFailure::InvalidBranchName(name) => (
            t!("error-worktree-not-created"),
            t!("error-invalid-branch-name", name = name),
        ),
        CreationFailure::Busy => (t!("error-worktree-not-created"), t!("error-worktree-busy")),
        CreationFailure::NoProject | CreationFailure::Stopped => return,
    };
    drop(show_alert(&title, &message, window, cx));
}

impl Render for NewWorktreeSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.offer_agents(cx);
        let theme = sheet_theme(window);
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let plan = self.plan(cx);
        let (prefix, qualified) = match &plan {
            Some(plan) => (plan.prefix.as_str(), plan.qualified.as_str()),
            None => ("", self.draft.trimmed_branch()),
        };
        let checked_out = self.checked_out(cx);
        let progress = self
            .creating
            .as_ref()
            .map(|folder| progress_note(progress_text(stages::stage_of(folder, cx)), theme));
        let is_creating = self.creating.is_some();
        let colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::TextSecondary),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let cancel = block_button("sheet-cancel", t!("action-cancel"), None, colors)
            .on_click(cx.listener(|sheet, _, _, cx| sheet.cancel(cx)));
        let can_create = self.draft.can_create(&checked_out, qualified) && !is_creating;
        let blue = system_blue(theme.is_dark());
        let default_button_colors = BlockButtonColors {
            background: blue,
            border: blue,
            text: white(),
            hovered_text: white(),
        };
        let create_colors = if can_create {
            default_button_colors
        } else {
            colors
        };
        let create = block_button(
            "sheet-create",
            self.draft.create_title(),
            None,
            create_colors,
        )
        .when(!can_create, |button| {
            button.opacity(DISABLED_OPACITY).reads_as_disabled()
        })
        .on_click(cx.listener(|sheet, _, window, cx| sheet.create(window, cx)));
        let mode = |creates: bool, label: String| Segment {
            label: label.into(),
            is_chosen: self.draft.creates_branch == creates,
            on_click: Box::new(cx.listener(move |sheet, _, window, cx| {
                if sheet.creating.is_some() {
                    return;
                }
                let checked_out = sheet.checked_out(cx);
                sheet.draft.set_creates_branch(creates, &checked_out);
                sheet.menu = None;
                if creates {
                    // The field shows what was typed before the visit to the picker.
                    let typed = sheet.draft.branch.clone();
                    sheet
                        .branch_field
                        .update(cx, |field, cx| field.set_text(&typed, cx));
                    window.focus(&sheet.branch_field.focus_handle(cx), cx);
                }
                cx.notify();
            })),
        };
        let modes = segmented_control(
            "sheet-branch-mode",
            vec![
                mode(true, t!("sheet-new-branch")),
                mode(false, t!("sheet-existing-branch")),
            ],
            CONTROL_TEXT_SIZE,
            SegmentedControlColors {
                fill: color(InterfaceColorKey::FieldBackground),
                chosen_background: color(InterfaceColorKey::SelectionBackground),
                text: color(InterfaceColorKey::TextSecondary),
                chosen_text: color(InterfaceColorKey::Text),
            },
            true,
        )
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(InterfaceColorKey::FieldBorder));
        let no_commits = self
            .draft
            .shows_no_commits_note()
            .then(|| warning_note(t!("sheet-no-commits"), theme));
        let subtitle = match &plan {
            Some(plan) => t!("sheet-creates-from", project = plan.project_name.clone()),
            None => t!("sheet-creates-from-chosen"),
        };
        let location = planned_location(
            &self.draft.branch,
            plan.as_ref().map(|it| it.folder.as_path()),
            plan.as_ref().and_then(|it| it.home.as_deref()),
        );
        let has_projects = saved_workspace(cx).is_some_and(|it| !it.projects.is_empty());
        let groups = if has_projects {
            let location = form_row(
                t!("sheet-location"),
                read_text("sheet-planned-location", location)
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .text_right()
                    .font_family(MONOSPACED_FAMILY)
                    .text_size(px(LOCATION_TEXT_SIZE))
                    .text_color(color(InterfaceColorKey::TextSecondary)),
            );
            let worktree_rows = self
                .project_row(theme, cx)
                .into_iter()
                .chain(no_commits)
                .chain([unlabelled_form_row(modes).into_any_element()])
                .chain(self.branch_rows(prefix, qualified, theme, cx))
                .chain([location.into_any_element()])
                .collect();
            vec![worktree_rows, self.agent_rows(theme, cx)]
        } else {
            let keys = keys_in_parentheses(ShortcutCommand::NewProject, &shortcuts_in_force(cx));
            let note = form_note(
                Icon::FolderPlus,
                color(InterfaceColorKey::TextSecondary),
                t!("sheet-no-projects", keys = keys),
                color(InterfaceColorKey::Text),
            );
            vec![vec![note.into_any_element()]]
        };
        let form = grouped_form(groups, theme)
            .pt(px(FORM_TOP_INSET))
            .pb(px(FORM_BOTTOM_INSET))
            .into_any_element();
        let buttons = button_row(progress).child(cancel).child(create);
        let close_menu = cx.listener(|sheet: &mut NewWorktreeSheet, _: &(), _, cx| {
            if sheet.menu.take().is_some() {
                cx.notify();
            }
        });
        let rows = sheet_rows(vec![form], &self.rows_scroll, move |window, cx| {
            close_menu(&(), window, cx);
        });
        let body = div()
            .id("sheet-body")
            .relative()
            .min_h_0()
            .flex()
            .flex_col()
            .child(rows.when(is_creating, |rows| rows.opacity(DISABLED_OPACITY)))
            .when(is_creating, |body| {
                body.child(div().absolute().inset_0().block_mouse_except_scroll())
            });
        sheet_frame(t!("sheet-new-worktree"), subtitle, body, buttons, theme)
            .w(px(SHEET_WIDTH))
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|sheet, _: &Create, window, cx| sheet.create(window, cx)))
            .on_action(cx.listener(|sheet, _: &Cancel, _, cx| sheet.cancel(cx)))
            .on_action(cx.listener(|sheet, _: &FocusNextField, window, cx| {
                if sheet.creating.is_none() {
                    window.focus_next(cx);
                }
            }))
            .on_action(cx.listener(|sheet, _: &FocusPreviousField, window, cx| {
                if sheet.creating.is_none() {
                    window.focus_prev(cx);
                }
            }))
            // Apart from the frame, where a click beside a field would take its keyboard.
            .child(div().absolute().track_focus(&self.keyboard_rest))
    }
}

/// On, in the Create button's blue. The sheet's section sets no other switch
/// colours, so they are the header's.
fn agent_switch_colors(theme: &Theme) -> KnobToggleColors {
    let header = |key| theme.interface_color(key, InterfaceSection::Header);
    KnobToggleColors {
        label: theme.interface_color(
            InterfaceColorKey::TextSecondary,
            InterfaceSection::QuickSwitcher,
        ),
        track_on: system_blue(theme.is_dark()),
        track_off: header(InterfaceColorKey::Fill),
        knob: header(InterfaceColorKey::Knob),
    }
}

#[cfg(test)]
mod in_use;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{EntityInputHandler, TestAppContext, VisualTestContext, WindowHandle};
    use multishell_core::store::{StateFile, WorkspaceStore};

    use tempfile::TempDir;

    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::components::text_field;
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::spoken::nodes_for_test::SpokenNodes;
    use crate::theme::{base_theme, default_theme};
    use crate::workspace_state::change;

    #[test]
    fn the_agent_switch_draws_in_colours_each_base_theme_sets() {
        let unset = gpui::Hsla::from(gpui::rgb(0x808080));
        for is_dark in [false, true] {
            let colors = agent_switch_colors(base_theme(is_dark));
            for color in [colors.label, colors.track_on, colors.track_off, colors.knob] {
                assert_ne!(color, unset, "is_dark {is_dark}");
            }
        }
    }

    pub(super) const WIDGETS: &str = "/repos/widgets";
    pub(super) const GADGETS: &str = "/repos/gadgets";

    pub(super) fn set_appearance(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            });
        });
    }

    pub(super) fn context_with_two_projects() -> (tempfile::TempDir, TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(Path::new(WIDGETS), None);
        store.add_project(Path::new(GADGETS), None);
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            crate::app::bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
            crate::workspace_state::set_store_for_test(store, cx);
        });
        set_appearance(&mut cx);
        (folder, cx)
    }

    #[test]
    fn a_click_on_an_item_of_an_open_pop_up_takes_its_choice_and_closes_the_list() {
        let (_folder, mut cx) = context_with_two_projects();
        let (sheet, cx) = cx.add_window_view(|window, cx| {
            NewWorktreeSheet::new(Some(ProjectId::from(WIDGETS)), window, cx)
        });
        let button = cx.debug_bounds("sheet-pop-up Project").unwrap();
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        let item = cx.debug_bounds("context-menu-item 1").unwrap();

        cx.simulate_click(item.center(), gpui::Modifiers::none());

        sheet.read_with(cx, |sheet, _| {
            assert_eq!(sheet.draft.project(), Some(&ProjectId::from(GADGETS)));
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
        let project = |index: usize| ProjectId::from(format!("/repos/p{index}"));
        cx.update(|cx| {
            change(cx, |store| {
                store.remove_project(Path::new(WIDGETS));
                store.remove_project(Path::new(GADGETS));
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
            NewWorktreeSheet::new(Some(ProjectId::from(WIDGETS)), window, cx)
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
            NewWorktreeSheet::new(Some(ProjectId::from(WIDGETS)), window, cx)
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
