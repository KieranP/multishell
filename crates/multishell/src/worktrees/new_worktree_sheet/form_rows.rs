//! The sheet's rows: its pop-ups, the worktree's group and the agent's.

use std::collections::BTreeSet;

use gpui::{AnyElement, App, Context, Hsla, Window, div, prelude::*, px};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ShortcutCommand;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuAction, MenuPlacement, context_menu, dismissing,
};
use multishell_ui::components::icon_glyph::picker_glyph_drawing;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::knob_toggle::{KnobToggleColors, SwitchFace, knob_switch};
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::segmented_control::Segment;
use multishell_ui::components::sheet::{field_box, sheet_color};
use multishell_ui::components::sheet_form::{
    form_note, form_pop_up, form_row, tall_form_row, unlabelled_form_row, wrapping_form_row,
};
use multishell_ui::components::system_colors::{system_accent, system_yellow};
use multishell_ui::components::system_segmented_control::system_segmented_control;
use multishell_ui::fonts::MONOSPACED_FAMILY;
use multishell_ui::icons::Icon;
use multishell_ui::picker_glyphs::picker_glyph;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::{NewWorktreeSheet, Plan, SheetMenu};
use crate::account_folders::home_directory;
use crate::agent_launch::agent_display_name;
use crate::dialogs::ask_failure::AskFailure;
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::projects::project_picker_labels;
use crate::shared_settings::row_settings_in_force;
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::new_worktree_draft::{NewWorktreeDraft, planned_location};

/// The branch prefix and field together.
const BRANCH_CONTROL_WIDTH: f32 = 252.0;
const BRANCH_PREFIX_GAP: f32 = 2.0;
const CONTROL_TEXT_SIZE: f32 = 13.0;
const LOCATION_TEXT_SIZE: f32 = 11.0;
/// AppKit's switch in a form row.
const SWITCH_FACE: SwitchFace = SwitchFace {
    track_width: 36.0,
    track_height: 16.0,
    knob_width: 20.0,
    knob_inset: 2.0,
    has_knob_shadow: true,
};
const POP_UP_CORNER_RADIUS: f32 = 5.0;
const MARK_SIZE: f32 = 11.0;
const PROJECT_ICON_SIZE: f32 = 15.0;

impl NewWorktreeSheet {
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
        .reached_by_tab_alone(POP_UP_CORNER_RADIUS)
        .on_menu_press_or_key(cx.listener(move |sheet, _, _, cx| sheet.toggle_menu(menu, cx)))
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
                MenuAction::new(
                    (choice.label_of)(name),
                    cx.listener(move |sheet, _, _, cx| {
                        (choice.pick)(&mut sheet.draft, picked.clone());
                        sheet.menu = None;
                        cx.notify();
                    }),
                )
                .with_check(name == chosen, MARK_SIZE, mark_color)
                .into()
            })
            .collect()
    }

    /// New Branch and Existing Branch.
    fn mode_control(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let mode = |creates: bool, label: String| Segment {
            label: label.into(),
            is_chosen: self.draft.creates_branch == creates,
            on_click: Box::new(cx.listener(move |sheet, _, window, cx| {
                sheet.choose_mode(creates, window, cx);
            })),
        };
        let modes = vec![
            mode(true, t!("sheet-new-branch")),
            mode(false, t!("sheet-existing-branch")),
        ];
        system_segmented_control("sheet-branch-mode", modes, theme, window).into_any_element()
    }

    /// The worktree's rows, then its agent's; only a note where there is no project.
    pub(super) fn form_groups(
        &self,
        plan: Option<&Plan>,
        checked_out: &BTreeSet<String>,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> Vec<Vec<AnyElement>> {
        let color = |key| sheet_color(theme, key);
        if saved_workspace(cx).is_none_or(|it| it.projects.is_empty()) {
            let keys = keys_in_parentheses(ShortcutCommand::NewProject, &shortcuts_in_force(cx));
            let note = form_note(
                Icon::FolderPlus,
                color(InterfaceColorKey::TextSecondary),
                t!("sheet-no-projects", keys = keys),
                color(InterfaceColorKey::Text),
            );
            return vec![vec![note.into_any_element()]];
        }
        let no_commits = self
            .draft
            .shows_no_commits_note()
            .then(|| warning_note(t!("sheet-no-commits"), theme));
        let unread_branches = self.draft.branches_unread();
        let unread_branches =
            unread_branches.map(|failure| warning_note(unread_branches_text(failure), theme));
        let location = planned_location(
            &self.draft.branch,
            plan.map(|it| it.folder.as_path()),
            plan.and_then(|it| it.home.as_deref()),
        );
        let location = wrapping_form_row(
            t!("sheet-location"),
            read_text("sheet-planned-location", location)
                .debug_selector(|| "sheet-planned-location".to_owned())
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(LOCATION_TEXT_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary)),
        );
        let prefix = plan.map_or("", |it| it.prefix.as_str());
        let modes = self.mode_control(theme, window, cx);
        let worktree_rows = self
            .project_row(theme, cx)
            .into_iter()
            .chain(no_commits)
            .chain(unread_branches)
            .chain([unlabelled_form_row(modes).into_any_element()])
            .chain(self.branch_rows(prefix, self.qualified_branch(plan), checked_out, theme, cx))
            .chain([location.into_any_element()])
            .collect();
        vec![worktree_rows, self.agent_rows(theme, cx)]
    }

    /// Lists every project by its icon, or none picked; picking one re-reads
    /// its branches.
    fn project_row(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let workspace = saved_workspace(cx)?;
        let mark = sheet_color(theme, InterfaceColorKey::Text);
        let home = home_directory();
        let labels = project_picker_labels(&workspace.projects, home.as_deref());
        let label_of = |id: &ProjectId| labels.get(id).cloned().unwrap_or_default();
        let picked = self.draft.project();
        let items = workspace
            .projects
            .iter()
            .map(|project| {
                let id = project.id().clone();
                let is_picked = picked == Some(&id);
                MenuAction::new(
                    label_of(&id),
                    cx.listener(move |sheet, _, _, cx| {
                        sheet.menu = None;
                        sheet.pick_project(id.clone(), cx);
                    }),
                )
                .with_check(is_picked, MARK_SIZE, mark)
                .with_icon(untinted_project_glyph(project, mark, cx))
                .into()
            })
            .collect();
        let chosen = picked.map_or_else(|| t!("sheet-choose-project"), label_of);
        let icon = picked
            .and_then(|id| workspace.project(id))
            .map(|project| untinted_project_glyph(project, mark, cx));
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
        checked_out: &BTreeSet<String>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let color = |key| sheet_color(theme, key);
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
                .gap(px(BRANCH_PREFIX_GAP))
                .children(prefix)
                .child(field_box(&self.branch_field, theme));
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
        } else if draft.shows_all_checked_out_note(checked_out) {
            let dim = color(InterfaceColorKey::TextSecondary);
            let text = t!("sheet-all-branches-checked-out");
            rows.push(form_note(Icon::InfoCircle, dim, text, dim).into_any_element());
        } else {
            let available = draft.available_branches(checked_out);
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
        let color = |key| sheet_color(theme, key);
        let switch = knob_switch(
            "sheet-start-agent",
            t!("sheet-start-agent"),
            draft.starts_agent,
            SWITCH_FACE,
            agent_switch_colors(theme),
        )
        .debug_selector(|| "sheet-start-agent".to_owned())
        .reached_by_tab_alone(SWITCH_FACE.track_height / 2.0)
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
fn untinted_project_glyph(project: &Project, color: Hsla, cx: &App) -> AnyElement {
    let glyph = picker_glyph(row_settings_in_force(project, cx).icon_glyph);
    picker_glyph_drawing(glyph, PROJECT_ICON_SIZE, color).into_any_element()
}

fn unread_branches_text(failure: &AskFailure) -> String {
    match failure {
        AskFailure::HostAway => t!("sheet-host-not-connected"),
        AskFailure::Failed(reason) => t!("sheet-branches-not-read", reason = reason.as_str()),
    }
}

fn warning_note(text: String, theme: &Theme) -> AnyElement {
    let text_color = sheet_color(theme, InterfaceColorKey::Text);
    let yellow = system_yellow(theme.is_dark());
    form_note(Icon::Warning, yellow, text, text_color).into_any_element()
}

/// On, in the Create button's colour. The sheet's section sets no other switch
/// colours, so they are the header's.
fn agent_switch_colors(theme: &Theme) -> KnobToggleColors {
    let header = |key| theme.interface_color(key, InterfaceSection::Header);
    KnobToggleColors {
        track_on: system_accent(theme.is_dark()),
        track_off: header(InterfaceColorKey::Fill),
        knob: header(InterfaceColorKey::Knob),
    }
}

#[cfg(test)]
mod tests {
    use multishell_ui::theme::base_theme;

    use super::*;

    #[test]
    fn the_agent_switch_draws_in_colours_each_base_theme_sets() {
        let unset = Hsla::from(gpui::rgb(0x808080));
        for is_dark in [false, true] {
            let colors = agent_switch_colors(base_theme(is_dark));
            for color in [colors.track_on, colors.track_off, colors.knob] {
                assert_ne!(color, unset, "is_dark {is_dark}");
            }
        }
    }
}
