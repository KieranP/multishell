//! A project's Hooks pages: its scripts, the paths a new worktree is given, and
//! the variables a hook reads.

use std::rc::Rc;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use multishell_core::model::settings::{ProjectSettings, SharedProjectSettings};
use multishell_ui::appearance::MONOSPACED_FAMILY;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::copy_button::CopyButton;
use multishell_ui::components::settings_style::form::{
    FormRow, ROW_TEXT_SIZE, SMALL_TEXT_SIZE, group, group_with_info, label_with_info,
};
use multishell_ui::components::text_editor_box::{text_editor_box, text_editor_box_height};

use super::{ProjectPage, project_settings};
use crate::hidden_characters::with_hidden_characters_spelled_out;
use crate::settings::window::{FieldShape, SettingsView};
use crate::words::t;
use crate::workspace_state::change_project_settings;
use crate::worktrees::HookVariable;

const SCRIPT_LABEL_GAP: f32 = 4.0;
const SCRIPT_ROW_VERTICAL_INSET: f32 = 2.0;
const SCRIPT_TEXT_HEIGHT: f32 = 56.0;

fn hook_variable_meaning(variable: HookVariable) -> String {
    match variable {
        HookVariable::ProjectPath => t!("hook-variable-project-path"),
        HookVariable::ProjectName => t!("hook-variable-project-name"),
        HookVariable::WorktreePath => t!("hook-variable-worktree-path"),
        HookVariable::Branch => t!("hook-variable-branch"),
        HookVariable::Port => t!("hook-variable-port"),
    }
}

impl ProjectPage<'_> {
    /// A hook or list of paths: a monospaced box of several lines, written as
    /// typed. Blank, it shows `in_file` in grey, whether or not that is trusted.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
    fn script_row(
        &self,
        view: &mut SettingsView,
        id: &'static str,
        label: String,
        info: String,
        in_file: Option<&str>,
        read: fn(&ProjectSettings) -> String,
        write: fn(&mut ProjectSettings, &str),
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let project = self.id();
        let read_from = project.clone();
        let field = view.field(
            id,
            label.clone(),
            move |cx| read(&project_settings(&read_from, cx)),
            in_file.map(with_hidden_characters_spelled_out),
            FieldShape::SeveralLines,
            Rc::new(move |text, cx| {
                change_project_settings(&project, |settings| write(settings, text), cx)
            }),
            window,
            cx,
        );
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(SCRIPT_LABEL_GAP))
                .py(px(SCRIPT_ROW_VERTICAL_INSET))
                .child(label_with_info(
                    id,
                    label.into(),
                    Some(info.into()),
                    self.colors,
                ))
                .child(
                    text_editor_box(
                        field,
                        SMALL_TEXT_SIZE,
                        self.colors.field,
                        Some(self.colors.outline),
                    )
                    .debug_selector(|| format!("{id}-box"))
                    .h(px(text_editor_box_height(SCRIPT_TEXT_HEIGHT))),
                )
                .into_any_element(),
        )
    }

    pub(super) fn hooks_create(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let file = SharedProjectSettings::FILE_NAME;
        let rows = vec![
            self.script_row(
                view,
                "hooks-pre-create",
                t!("hooks-pre-create"),
                t!("hooks-pre-create-info"),
                self.file.pre_create_hook.as_deref(),
                |it| it.pre_create_hook.clone(),
                |it, text| it.pre_create_hook = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-linked-paths",
                t!("hooks-linked-paths"),
                t!("hooks-linked-paths-info", file = file),
                self.file.linked_paths.as_deref(),
                |it| it.linked_paths.clone(),
                |it, text| it.linked_paths = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-copied-paths",
                t!("hooks-copied-paths"),
                t!("hooks-copied-paths-info", file = file),
                self.file.copied_paths.as_deref(),
                |it| it.copied_paths.clone(),
                |it, text| it.copied_paths = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-post-create",
                t!("hooks-post-create"),
                t!("hooks-post-create-info"),
                self.file.post_create_hook.as_deref(),
                |it| it.post_create_hook.clone(),
                |it, text| it.post_create_hook = text.to_owned(),
                window,
                cx,
            ),
        ];
        vec![group(None, rows, self.colors)]
    }

    pub(super) fn hooks_delete(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let rows = vec![
            self.script_row(
                view,
                "hooks-pre-delete",
                t!("hooks-pre-delete"),
                t!("hooks-pre-delete-info"),
                self.file.pre_delete_hook.as_deref(),
                |it| it.pre_delete_hook.clone(),
                |it, text| it.pre_delete_hook = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-post-delete",
                t!("hooks-post-delete"),
                t!("hooks-post-delete-info"),
                self.file.post_delete_hook.as_deref(),
                |it| it.post_delete_hook.clone(),
                |it, text| it.post_delete_hook = text.to_owned(),
                window,
                cx,
            ),
        ];
        vec![group(None, rows, self.colors)]
    }

    pub(super) fn hooks_environment(&self) -> Vec<AnyElement> {
        let colors = self.colors;
        let rows = HookVariable::ALL
            .iter()
            .copied()
            .map(|variable| {
                let name = variable.name();
                let variable_text = format!("${name}");
                FormRow::Row(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            read_text("hook-variable", name)
                                .font_family(MONOSPACED_FAMILY)
                                .text_size(px(SMALL_TEXT_SIZE)),
                        )
                        .child(CopyButton {
                            label: t!("action-copy-value", value = variable_text.as_str()).into(),
                            text: variable_text.into(),
                            colors,
                        })
                        .child(div().flex_1())
                        .child(
                            read_text("hook-variable-meaning", hook_variable_meaning(variable))
                                .text_size(px(ROW_TEXT_SIZE))
                                .text_color(colors.secondary_text),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        vec![group_with_info(
            "hooks-environment",
            t!("hooks-environment").into(),
            t!("hooks-environment-info").into(),
            rows,
            colors,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_part_lists_the_project_then_the_worktree_then_its_branch_and_port() {
        let names: Vec<&str> = HookVariable::ALL
            .iter()
            .copied()
            .map(HookVariable::name)
            .collect();
        assert_eq!(
            names,
            [
                "MULTISHELL_PROJECT_PATH",
                "MULTISHELL_PROJECT_NAME",
                "MULTISHELL_WORKTREE_PATH",
                "MULTISHELL_BRANCH",
                "MULTISHELL_PORT"
            ]
        );
    }
}
