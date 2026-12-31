//! What a page draws its rows with: text fields and pop-ups, each writing itself.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*};
use multishell_core::store::WorkspaceStore;
use multishell_ui::components::context_menu::{
    ContextMenuItem, MenuAction, MenuPlacement, context_menu, dismissing, scrolling_context_menu,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    disabled_field_box, field_box, pop_up_face,
};
use multishell_ui::components::settings_style::form::{FormRow, labelled_row};
use multishell_ui::components::text_field::TextField;

use super::light_or_dark::is_dark;
use super::page_field::PageField;
use super::window::{SettingsView, menu_of};
use crate::workspace_state::change;

const MENU_TEXT_SIZE: f32 = 13.0;
pub(super) const MARK_SIZE: f32 = 10.0;
/// Past this many items a pop-up's list scrolls, as every font would run off the window.
const SCROLLING_MENU_ITEMS: usize = 16;
const SCROLLING_MENU_HEIGHT: f32 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FieldShape {
    OneLine,
    /// A number's, its text ending at the field's right edge.
    OneLineAtRight,
    /// A script's, as tall as its box and scrolling past it.
    SeveralLines,
}

impl FieldShape {
    fn applied_to(self, field: TextField) -> TextField {
        match self {
            FieldShape::OneLine => field,
            FieldShape::OneLineAtRight => field.aligned_right(),
            FieldShape::SeveralLines => field.filling_an_editor_box(),
        }
    }
}

/// What a field writes as it is typed in.
pub(super) type FieldWrite = Rc<dyn Fn(&str, &mut App)>;

/// What a field committed on Return or on leaving writes, answering the text
/// it then shows: what was stored, or the stored text where it was refused.
pub(super) type FieldCommit = Rc<dyn Fn(&str, &mut App) -> String>;

/// What a pop-up item writes when it is chosen.
pub(super) type ChoiceWrite<T> = Rc<dyn Fn(T, &mut App)>;

/// A row's text field: what it starts with, says while empty and writes.
pub(super) struct FieldSpec {
    text: Box<dyn Fn(&App) -> String>,
    placeholder: Option<String>,
    write: FieldWrite,
    is_monospaced: bool,
    is_enabled: bool,
}

impl FieldSpec {
    pub(super) fn new(
        text: impl Fn(&App) -> String + 'static,
        write: impl Fn(&str, &mut App) + 'static,
    ) -> FieldSpec {
        FieldSpec {
            text: Box::new(text),
            placeholder: None,
            write: Rc::new(write),
            is_monospaced: false,
            is_enabled: true,
        }
    }

    pub(super) fn placeholder(mut self, placeholder: String) -> FieldSpec {
        self.placeholder = Some(placeholder);
        self
    }

    pub(super) fn monospaced(mut self) -> FieldSpec {
        self.is_monospaced = true;
        self
    }

    pub(super) fn enabled(mut self, is_enabled: bool) -> FieldSpec {
        self.is_enabled = is_enabled;
        self
    }
}

impl SettingsView {
    /// The field `id` names, spoken as `label` and following what `read` gives;
    /// each edit is written as typed.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the field")]
    pub(super) fn field(
        &mut self,
        id: &str,
        label: String,
        read: impl Fn(&App) -> String + 'static,
        placeholder: Option<String>,
        shape: FieldShape,
        write: FieldWrite,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        let stored = read(cx);
        self.kept_or_new_field(
            id,
            label,
            stored,
            placeholder.unwrap_or_default(),
            |field| shape.applied_to(field),
            |id, field, stored, cx| PageField::written_as_typed(id, field, stored, read, write, cx),
            window,
            cx,
        )
    }

    /// A field written on Return or on leaving it, never per keystroke, then
    /// showing what `commit` answers.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the field")]
    pub(super) fn committed_field(
        &mut self,
        id: &str,
        label: String,
        text: String,
        placeholder: String,
        shape: FieldShape,
        commit: FieldCommit,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        self.kept_or_new_field(
            id,
            label,
            text,
            placeholder,
            |field| shape.applied_to(field.commits_when_left()),
            |id, field, stored, cx| PageField::committed(id, field, stored, commit, cx),
            window,
            cx,
        )
    }

    /// The field the page has under `id`, now following `stored`, or a new one
    /// `shaped` finishes and `kept` writes.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the field")]
    fn kept_or_new_field(
        &mut self,
        id: &str,
        label: String,
        stored: String,
        placeholder: String,
        shaped: impl FnOnce(TextField) -> TextField,
        kept: impl FnOnce(
            SharedString,
            Entity<TextField>,
            String,
            &mut Context<SettingsView>,
        ) -> PageField,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        let id = SharedString::from(id.to_owned());
        let placeholder = SharedString::from(placeholder);
        if let Some(page_field) = self.fields.get_mut(&id) {
            page_field.follow(stored, cx);
            let field = page_field.field.clone();
            field.update(cx, |field, cx| field.set_placeholder(placeholder, cx));
            return field;
        }
        let colors = SettingsColors::of(is_dark(window));
        let field = cx.new(|cx| {
            let field = TextField::new(colors.field_text(), window, cx)
                .with_text(&stored)
                .with_placeholder(placeholder)
                .spoken_as(label);
            shaped(field)
        });
        let page_field = kept(id.clone(), field.clone(), stored, cx);
        self.fields.insert(id, page_field);
        field
    }

    /// A row with a text field filling its control column.
    pub(super) fn field_row(
        &mut self,
        id: impl Into<SharedString>,
        label: String,
        info: Option<String>,
        field: FieldSpec,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let colors = SettingsColors::of(is_dark(window));
        let id: SharedString = id.into();
        let box_id = format!("{id}-box");
        let drawn = if field.is_enabled {
            let entity = self.field(
                &id,
                label.clone(),
                field.text,
                field.placeholder,
                FieldShape::OneLine,
                field.write,
                window,
                cx,
            );
            field_box(&entity, field.is_monospaced, colors)
                .debug_selector(|| box_id)
                .into_any_element()
        } else {
            disabled_field_box(
                SharedString::from(box_id.clone()),
                label.clone(),
                (field.text)(cx),
                field.placeholder.unwrap_or_default(),
                field.is_monospaced,
                colors,
            )
            .debug_selector(|| box_id)
            .into_any_element()
        };
        labelled_row(id, label, info.map(SharedString::from), vec![drawn], colors)
    }

    /// A pop-up that lists `items` under it while open.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the pop-up")]
    pub(super) fn pop_up(
        &self,
        id: &'static str,
        label: String,
        title: String,
        is_enabled: bool,
        items: Vec<ContextMenuItem>,
        colors: SettingsColors,
        cx: &Context<SettingsView>,
    ) -> AnyElement {
        let id = SharedString::from(id);
        let list = (self.is_menu_open(&id) && is_enabled).then(|| {
            let dismiss = dismissing(id.clone(), menu_of, cx);
            let menu = pop_up_list(items, MENU_TEXT_SIZE, colors, dismiss);
            div().absolute().top_full().left_0().child(menu)
        });
        let toggled = id.clone();
        pop_up_face(id, label, title, is_enabled, colors)
            .when(is_enabled, |face| {
                face.on_menu_press_or_key(cx.listener(move |view, _, _, cx| {
                    view.toggle_menu(toggled.clone(), cx);
                }))
            })
            .children(list)
            .into_any_element()
    }

    /// One item per choice, the chosen one checked, each writing itself.
    pub(super) fn choices<T: Clone + PartialEq + 'static>(
        &self,
        options: Vec<(String, T)>,
        chosen: &T,
        write: ChoiceWrite<T>,
        colors: SettingsColors,
        cx: &Context<SettingsView>,
    ) -> Vec<ContextMenuItem> {
        options
            .into_iter()
            .map(|(label, value)| {
                let is_chosen = value == *chosen;
                let write = write.clone();
                MenuAction::new(
                    label,
                    cx.listener(move |view, _, _, cx| {
                        view.close_menu();
                        write(value.clone(), cx);
                        cx.notify();
                    }),
                )
                .with_check(is_chosen, MARK_SIZE, colors.text)
                .into()
            })
            .collect()
    }
}

/// Scrolls once a window could not hold every item.
pub(super) fn pop_up_list(
    items: Vec<ContextMenuItem>,
    font_size: f32,
    colors: SettingsColors,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let menu = colors.menu();
    if items.len() > SCROLLING_MENU_ITEMS {
        scrolling_context_menu(items, menu, font_size, SCROLLING_MENU_HEIGHT, dismiss)
    } else {
        context_menu(MenuPlacement::PopUp, items, menu, font_size, dismiss)
    }
}

/// Writes through the store and saves, giving nothing back, as a control's
/// write does.
pub(super) fn write_store(change_store: impl FnOnce(&mut WorkspaceStore), cx: &mut App) {
    change(cx, change_store);
}
