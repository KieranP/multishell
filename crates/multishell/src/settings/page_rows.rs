//! The rows several pages share.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, prelude::*};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::store::WorkspaceStore;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{glyph_button, number_field, switch};
use multishell_ui::components::settings_style::form::{FormRow, group, labelled_row};
use multishell_ui::icons::Icon;

use super::choice_options::title_of;
use super::host_tools::refresh_tools;
use super::page_controls::{ChoiceWrite, FieldShape, write_store};
use super::window::SettingsView;
use crate::file_actions::reveal_in_file_browser_label;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(super) fn titled(title: String, rows: Vec<FormRow>, colors: SettingsColors) -> AnyElement {
    group(Some(title.into()), rows, colors)
}

/// A row whose pop-up is titled by the chosen option.
pub(super) struct PopUpSetting<'a, T> {
    pub(super) id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    pub(super) options: Vec<(String, T)>,
    pub(super) chosen: &'a T,
    pub(super) is_enabled: bool,
    pub(super) write: ChoiceWrite<T>,
    /// At the pop-up's right.
    pub(super) beside: Option<AnyElement>,
}

pub(super) fn pop_up_row<T: Clone + PartialEq + 'static>(
    setting: PopUpSetting<'_, T>,
    view: &SettingsView,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> FormRow {
    let (id, label) = (setting.id, setting.label);
    let title = title_of(&setting.options, setting.chosen);
    let items = view.choices(setting.options, setting.chosen, setting.write, colors, cx);
    let pop_up = view.pop_up(
        id,
        label.clone(),
        title,
        setting.is_enabled,
        items,
        colors,
        cx,
    );
    let controls = std::iter::once(pop_up).chain(setting.beside).collect();
    labelled_row(id, label, Some(setting.info.into()), controls, colors)
}

/// A row with a switch at its right.
pub(super) struct SwitchSetting<W: Fn(bool, &mut App) + 'static> {
    pub(super) id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    pub(super) is_on: bool,
    /// Greys the switch alone.
    pub(super) is_enabled: bool,
    pub(super) write: W,
}

pub(super) fn switch_row(
    setting: SwitchSetting<impl Fn(bool, &mut App) + 'static>,
    colors: SettingsColors,
) -> FormRow {
    let SwitchSetting {
        id,
        label,
        info,
        is_on,
        is_enabled,
        write,
    } = setting;
    let control = switch(id, label.clone(), is_on, is_enabled, colors)
        .debug_selector(|| id.to_owned())
        .when(is_enabled, |switch| {
            switch.on_click(move |_, _, cx| write(!is_on, cx))
        })
        .into_any_element();
    labelled_row(id, label, Some(info.into()), vec![control], colors)
}

/// A pop-up of what was looked up on this machine, beside the button that
/// looks again.
pub(super) struct FoundChoices<'a> {
    pub(super) id: &'static str,
    pub(super) refresh_id: &'static str,
    pub(super) label: String,
    pub(super) info: String,
    pub(super) options: Vec<(String, Option<String>)>,
    pub(super) chosen: &'a Option<String>,
    pub(super) write: ChoiceWrite<Option<String>>,
}

impl FoundChoices<'_> {
    pub(super) fn row(
        self,
        view: &SettingsView,
        colors: SettingsColors,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        let help = t!("action-refresh");
        let refresh = glyph_button(self.refresh_id, Icon::Refresh, help, colors)
            .on_click(|_, _, cx| refresh_tools(None, cx))
            .into_any_element();
        pop_up_row(
            PopUpSetting {
                id: self.id,
                label: self.label,
                info: self.info,
                options: self.options,
                chosen: self.chosen,
                is_enabled: true,
                write: self.write,
                beside: Some(refresh),
            },
            view,
            colors,
            cx,
        )
    }
}

/// A whole number's setting: `write` brings one typed within its limits.
pub(super) struct NumberSetting {
    pub(super) read: fn(&SavedWorkspace) -> i64,
    pub(super) write: fn(&mut WorkspaceStore, i64),
}

impl NumberSetting {
    fn shown(&self, cx: &App) -> String {
        saved(cx, |it| (self.read)(it).to_string())
    }

    /// The saved number stays where `text` is none.
    fn commit(&self, text: &str, cx: &mut App) -> String {
        if let Ok(number) = text.trim().parse::<i64>()
            && number != saved(cx, self.read)
        {
            write_store(|store| (self.write)(store, number), cx);
        }
        self.shown(cx)
    }
}

#[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
pub(super) fn number_row(
    view: &mut SettingsView,
    id: &'static str,
    label: String,
    info: String,
    unit: Option<String>,
    number: NumberSetting,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> FormRow {
    let field = view.committed_field(
        id,
        label.clone(),
        number.shown(cx),
        String::new(),
        FieldShape::OneLineAtRight,
        Rc::new(move |text, cx| number.commit(text, cx)),
        window,
        cx,
    );
    labelled_row(
        id,
        label,
        Some(info.into()),
        vec![number_field(&field, unit.map(SharedString::from), colors)],
        colors,
    )
}

pub(super) fn reveal_button(id: &'static str, path: PathBuf, colors: SettingsColors) -> AnyElement {
    glyph_button(
        id,
        Icon::MagnifyingGlass,
        reveal_in_file_browser_label(),
        colors,
    )
    .on_click(move |_, _, cx| multishell_platform::reveal_in_file_browser(&path, cx))
    .into_any_element()
}

pub(super) fn saved<T: Default>(cx: &App, read: impl FnOnce(&SavedWorkspace) -> T) -> T {
    saved_workspace(cx).map(read).unwrap_or_default()
}
