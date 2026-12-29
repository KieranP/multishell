//! A project's settings beside the global ones they override: each row, and the controls in its
//! cell.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use multishell_core::model::settings::ProjectSettings;
use multishell_ui::components::settings_style::controls::{field_box, glyph_button, switch};
use multishell_ui::components::settings_style::form::{FormRow, caption, group, label_with_info};
use multishell_ui::icons::Icon;

use super::ProjectPage;
use crate::settings::choice_options::title_of;
use crate::settings::host_tools::refresh_tools;
use crate::settings::inherited::{FollowedValue, Inherited};
use crate::settings::location::SettingsSection;
use crate::settings::override_table::{
    column_headings, override_columns, override_start_button, put_back_button,
};
use crate::settings::page_controls::FieldShape;
use crate::settings::window::SettingsView;
use crate::words::t;
use crate::workspace_state::change_project_settings;

/// One table row: the setting, what the project follows, and its own value
/// or the button that starts one.
struct OverrideRow {
    id: &'static str,
    label: String,
    info: String,
    followed: FollowedValue,
    own: Option<Vec<AnyElement>>,
    caption: Option<String>,
}

/// A row whose override is text on the project's settings.
pub(super) struct TextOverride {
    pub(super) id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    pub(super) followed: FollowedValue,
    /// What the override starts as.
    pub(super) seed: String,
    pub(super) placeholder: Option<String>,
    pub(super) is_monospaced: bool,
    pub(super) caption: Option<String>,
    pub(super) read: fn(&ProjectSettings) -> Option<&str>,
    pub(super) set: fn(&mut ProjectSettings, Option<String>),
}

/// A row whose override is a switch on the project's settings.
pub(super) struct SwitchOverride {
    pub(super) id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    /// What the override starts as too.
    pub(super) followed: Inherited<bool>,
    /// The All Projects page that sets the global.
    pub(super) set_on: Option<SettingsSection>,
    pub(super) own: Option<bool>,
    pub(super) is_enabled: bool,
    pub(super) caption: Option<String>,
    pub(super) set: fn(&mut ProjectSettings, Option<bool>),
}

/// A row whose override is chosen from a pop-up on the project's settings.
pub(super) struct PopUpOverride<T> {
    pub(super) id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    pub(super) followed: FollowedValue,
    /// What the override starts as.
    pub(super) seed: T,
    pub(super) options: Vec<(String, T)>,
    pub(super) own: Option<T>,
    /// Of a button that looks on the host again, where the options come from there.
    pub(super) refresh_button_id: Option<&'static str>,
    pub(super) set: fn(&mut ProjectSettings, Option<T>),
}

impl ProjectPage<'_> {
    pub(super) fn table(&self, title: String, rows: Vec<FormRow>) -> AnyElement {
        let headings = column_headings(
            title.into(),
            t!("project-column-global").into(),
            t!("project-column-override").into(),
            self.colors,
        );
        group(
            None,
            std::iter::once(headings).chain(rows).collect(),
            self.colors,
        )
    }

    /// `start` seeds the override with the value in force; the arrow clears it.
    fn override_row(
        &self,
        row: OverrideRow,
        start: impl Fn(&mut ProjectSettings) + 'static,
        clear: impl Fn(&mut ProjectSettings) + 'static,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        let colors = self.colors;
        let is_overridden = row.own.is_some();
        let id = self.id();
        let cell: Vec<AnyElement> = match row.own {
            Some(mut controls) => {
                controls.push(
                    put_back_button(
                        SharedString::from(format!("{}-use-global", row.id)),
                        t!("project-use-global"),
                        colors,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        change_project_settings(&id, &clear, cx);
                        view.forget_field(row.id);
                    }))
                    .into_any_element(),
                );
                controls
            }
            None => vec![
                override_start_button(
                    row.id,
                    t!("project-override-help", setting = row.label.clone()),
                    colors,
                )
                .on_click(move |_, _, cx| change_project_settings(&id, &start, cx))
                .into_any_element(),
            ],
        };
        let name = div()
            .flex()
            .flex_row()
            .items_center()
            .child(label_with_info(
                row.id,
                row.label.clone().into(),
                Some(row.info.into()),
                colors,
            ))
            .when(is_overridden, |name| {
                name.font_weight(gpui::FontWeight::SEMIBOLD)
            })
            .into_any_element();
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(override_columns(
                    name,
                    row.followed.cell(row.id, colors, cx),
                    cell,
                ))
                .children(row.caption.map(|it| caption(it.into(), colors)))
                .into_any_element(),
        )
    }

    /// Looks again on the project's own host for what a pop-up lists.
    fn refresh_button(&self, id: &'static str) -> AnyElement {
        let host = self.project.host.clone();
        glyph_button(id, Icon::Refresh, t!("action-refresh"), self.colors)
            .on_click(move |_, _, cx| refresh_tools(host.clone(), cx))
            .into_any_element()
    }

    #[expect(clippy::too_many_arguments, reason = "each is one part of the cell")]
    fn pop_up_cell<T: Clone + PartialEq + 'static>(
        &self,
        view: &SettingsView,
        id: &'static str,
        label: String,
        options: Vec<(String, T)>,
        chosen: T,
        write: impl Fn(T, &mut ProjectSettings) + 'static,
        cx: &Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let title = title_of(&options, &chosen);
        let project = self.id();
        let write = Rc::new(write);
        let items = view.choices(
            options,
            &chosen,
            Rc::new(move |value: T, cx: &mut App| {
                let write = write.clone();
                change_project_settings(&project, move |settings| write(value, settings), cx);
            }),
            self.colors,
            cx,
        );
        vec![view.pop_up(id, label, title, true, items, self.colors, cx)]
    }

    fn switch_cell(
        &self,
        id: &'static str,
        label: String,
        is_on: bool,
        is_enabled: bool,
        write: impl Fn(bool, &mut ProjectSettings) + 'static,
    ) -> Vec<AnyElement> {
        let project = self.id();
        let write = Rc::new(write);
        vec![
            switch(id, label, is_on, is_enabled, self.colors)
                .when(is_enabled, |switch| {
                    switch.on_click(move |_, _, cx| {
                        let write = write.clone();
                        change_project_settings(
                            &project,
                            move |settings| write(!is_on, settings),
                            cx,
                        );
                    })
                })
                .into_any_element(),
        ]
    }

    pub(super) fn switch_row(&self, row: SwitchOverride, cx: &Context<SettingsView>) -> FormRow {
        let SwitchOverride {
            id,
            label,
            followed,
            is_enabled,
            set,
            ..
        } = row;
        let seed = followed.value;
        let shown = match row.set_on {
            Some(section) => followed.shown().set_on(section),
            None => followed.shown(),
        };
        self.override_row(
            OverrideRow {
                id,
                label: label.clone(),
                info: row.info,
                followed: shown,
                own: row.own.map(|is_on| {
                    self.switch_cell(id, label, is_on, is_enabled, move |is_on, settings| {
                        set(settings, Some(is_on))
                    })
                }),
                caption: row.caption,
            },
            move |settings| set(settings, Some(seed)),
            move |settings| set(settings, None),
            cx,
        )
    }

    pub(super) fn pop_up_row<T: Clone + PartialEq + 'static>(
        &self,
        view: &SettingsView,
        row: PopUpOverride<T>,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        let PopUpOverride {
            id,
            label,
            seed,
            options,
            refresh_button_id,
            set,
            ..
        } = row;
        let own = row.own.map(|chosen| {
            let mut cell = self.pop_up_cell(
                view,
                id,
                label.clone(),
                options,
                chosen,
                move |value, settings| set(settings, Some(value)),
                cx,
            );
            cell.extend(refresh_button_id.map(|id| self.refresh_button(id)));
            cell
        });
        self.override_row(
            OverrideRow {
                id,
                label,
                info: row.info,
                followed: row.followed,
                own,
                caption: None,
            },
            move |settings| set(settings, Some(seed.clone())),
            move |settings| set(settings, None),
            cx,
        )
    }

    /// A row whose override is typed into a field filling its cell.
    pub(super) fn text_row(
        &self,
        view: &mut SettingsView,
        text: TextOverride,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let TextOverride {
            id,
            label,
            read,
            set,
            ..
        } = text;
        let own = read(self.settings()).is_some().then(|| {
            let field = self.field(
                view,
                id,
                label.clone(),
                text.placeholder,
                FieldShape::OneLine,
                move |settings| read(settings).unwrap_or_default().to_owned(),
                move |settings, typed| set(settings, Some(typed.to_owned())),
                window,
                cx,
            );
            vec![field_box(&field, text.is_monospaced, self.colors).into_any_element()]
        });
        self.override_row(
            OverrideRow {
                id,
                label,
                info: text.info,
                followed: text.followed,
                own,
                caption: text.caption,
            },
            move |settings| set(settings, Some(text.seed.clone())),
            move |settings| set(settings, None),
            cx,
        )
    }
}
