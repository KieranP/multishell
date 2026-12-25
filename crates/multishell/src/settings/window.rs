//! The Settings window's root: the sidebar beside the page for where it
//! points, and what the pages share, their fields, pop-ups and switches.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Context, Entity, FocusHandle, Focusable, FontWeight, KeystrokeEvent,
    ScrollHandle, SharedString, Subscription, Task, Window, actions, div, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{
    KeyCombination, ShortcutCommand, ShortcutModifiers, ShortcutOverrides,
};
use multishell_core::store::WorkspaceStore;
use multishell_daemon::agent_hooks::AgentHookFile;
use multishell_platform::command_line_tool::ToolLinkState;
use multishell_ui::appearance::platform_ui_font_family;
use multishell_ui::clipboard;
use multishell_ui::components::activating_click::keeps_activating_clicks;
use multishell_ui::components::context_menu::{
    ContextMenuItem, MenuAction, MenuPlacement, context_menu, dismissing, has_open_menu,
    scrolling_context_menu,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::revealing_rows::revealing_the_focused;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::scroll_bar::{scroll_bar, under_scroll_bar};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    disabled_field_box, field_box, pop_up_face, switch,
};
use multishell_ui::components::settings_style::form::{
    FormRow, RULE_THICKNESS, SMALL_TEXT_SIZE, form, labelled_row,
};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::tab_stepping;
use multishell_ui::components::text_field::{
    FocusNextField, FocusPreviousField, TextField, TextFieldEvent, focus_next_field,
    focus_previous_field,
};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::keyboard_layout::pressed_key;
use uuid::Uuid;

use super::action_drag::{ActionDrag, ActionRowSlides};
use super::action_keys::ActionKeysRecording;
use super::labels::{page_title, part_title, section_title};
use super::light_or_dark::is_dark;
use super::location::{SettingsLocation, SettingsPage, SettingsScope, SettingsSection};
use super::page_field::PageField;
use super::project_icon::OpenIconPicker;
use super::shortcuts::{RecordedKeys, held_modifiers};
use super::sidebar::SIDEBAR_WIDTH;
use super::{
    action_keys, agent_hooks, app_pages, fonts, host_tools, project_pages, shortcuts,
    shortcuts_page,
};
use crate::abbreviated_path::abbreviated_path;
use crate::app::home_directory;
use crate::menus::shortcuts_in_force;
use crate::notifications::permission::read_permission_again;
use crate::words::t;
use crate::workspace::settings_came_or_left;
use crate::workspace_state::{change, saved_workspace};

actions!(settings_window, [ShowPreviousSection, ShowNextSection]);

pub(crate) const KEY_CONTEXT: &str = "SettingsWindow";

pub(super) const SIDEBAR_KEY_CONTEXT: &str = "SettingsSidebar";
/// Between the sidebar and the page.
const DIVIDER_THICKNESS: f32 = 1.0;
const HEADER_HEIGHT: f32 = 50.0;
const HEADER_SIDE_INSET: f32 = 18.0;
const HEADER_ACCESSORY_SELECTOR: &str = "settings-header-accessory";
const HEADER_TITLE_SIZE: f32 = 15.0;
const HEADER_GAP: f32 = 6.0;
const HEADER_CAPTION_CLEARANCE: f32 = 12.0;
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
            FieldShape::SeveralLines => field
                .multi_line(1..=usize::MAX)
                .filling_height()
                .with_scroll_bar()
                .breaking_lines_on_return(),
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

/// The one edit of keys under way: starting another ends it.
pub(super) enum KeysEdit {
    /// A Shortcuts row records, or asks about what `met` says its keys ran into.
    Recording {
        command: ShortcutCommand,
        met: Option<RecordedKeys>,
    },
    RecordingAction(ActionKeysRecording),
    AskingToRestore,
}

pub(super) struct SettingsView {
    location: SettingsLocation,
    search: Entity<TextField>,
    search_text: String,
    /// The pop-up whose list is open, by its id.
    font_family: SharedString,
    open_menu: Option<SharedString>,
    /// The page's fields by id, made as it first draws, gone when it changes.
    fields: HashMap<SharedString, PageField>,
    /// The Shortcuts row taking keys, and what the last keys typed there met.
    pub(super) keys_edit: Option<KeysEdit>,
    /// As the window was last drawn.
    pub(super) held_modifiers: ShortcutModifiers,
    pub(super) icon_picker: Option<OpenIconPicker>,
    /// Left behind by a drag let go off the rows; read only while one is under way.
    pub(super) action_drag: Option<ActionDrag>,
    pub(super) action_row_slides: ActionRowSlides,
    /// As the window was last drawn.
    shortcuts: ShortcutOverrides,
    /// Each agent's hook file as the host last read it, empty until it answers.
    pub(super) agent_hook_files: Vec<AgentHookFile>,
    /// The last read of them; dropping it drops the answer.
    pub(super) agent_hooks_read: Option<Task<()>>,
    /// `None` until read off the main thread as the page opens.
    pub(super) command_line_tool: Option<ToolLinkState>,
    pub(super) is_installing_command_line_tool: bool,
    focus_handle: FocusHandle,
    sidebar_focus: FocusHandle,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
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

impl SettingsView {
    pub(super) fn new(
        location: SettingsLocation,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> SettingsView {
        let colors = SettingsColors::of(is_dark(window));
        let search = cx.new(|cx| {
            TextField::new(colors.search_text(), window, cx)
                .with_placeholder(t!("settings-search").into())
        });
        let typed = cx.subscribe(&search, |view, _, event: &TextFieldEvent, cx| {
            match event {
                TextFieldEvent::Changed(text) => view.search_text.clone_from(text),
                TextFieldEvent::Cancel => {
                    view.search.update(cx, |field, cx| field.clear(cx));
                }
                TextFieldEvent::Commit(_) => {}
            }
            cx.notify();
        });
        let recolored = cx.observe_window_appearance(window, |view, window, cx| {
            let colors = SettingsColors::of(is_dark(window));
            view.search
                .update(cx, |field, cx| field.set_colors(colors.search_text(), cx));
            for field in view.fields.values() {
                field
                    .field
                    .update(cx, |field, cx| field.set_colors(colors.field_text(), cx));
            }
            cx.notify();
        });
        let came_forward = cx.observe_window_activation(window, |view, window, cx| {
            settings_came_or_left(cx);
            if window.is_window_active() {
                clipboard::look(cx);
                read_permission_for(view.location.section, cx);
            }
        });
        let this_window = window.window_handle().window_id();
        let view = cx.entity().downgrade();
        let recorder = cx.intercept_keystrokes(move |event: &KeystrokeEvent, window, cx| {
            if window.window_handle().window_id() != this_window {
                let _ = view.update(cx, SettingsView::end_taking_keys);
                return;
            }
            if has_open_menu(window, cx) {
                return;
            }
            let pressed = pressed_key(&event.keystroke, window.modifiers(), cx);
            let took = view
                .update(cx, |view, cx| {
                    shortcuts_page::intercept(view, &pressed, cx)
                        || action_keys::intercept(view, &pressed, cx)
                })
                .unwrap_or(false);
            if took {
                cx.stop_propagation();
            }
        });
        // A control pressed may leave the page, and Tab is heard only in the window.
        let control_gone = cx.on_focus_lost(window, |view, window, cx| {
            tab_stepping::rest_keyboard_on(&view.focus_handle, window, cx);
        });
        let closed = cx.on_release(|view, cx| view.save_unsaved_fields(cx));
        let focus_handle = cx.focus_handle();
        let sidebar_focus = cx.focus_handle();
        window.focus(&sidebar_focus, cx);
        let mut opened = SettingsView {
            location,
            search,
            search_text: String::new(),
            font_family: platform_ui_font_family(cx),
            open_menu: None,
            fields: HashMap::new(),
            keys_edit: None,
            held_modifiers: ShortcutModifiers::NONE,
            icon_picker: None,
            action_drag: None,
            action_row_slides: ActionRowSlides::default(),
            shortcuts: shortcuts_in_force(cx),
            agent_hook_files: Vec::new(),
            agent_hooks_read: None,
            command_line_tool: None,
            is_installing_command_line_tool: false,
            focus_handle,
            sidebar_focus,
            scroll: ScrollHandle::new(),
            _subscriptions: vec![
                typed,
                recolored,
                came_forward,
                recorder,
                control_gone,
                closed,
            ],
        };
        section_opened(&mut opened, cx);
        opened
    }

    pub(crate) fn location(&self) -> &SettingsLocation {
        &self.location
    }

    pub(super) fn search_text(&self) -> &str {
        &self.search_text
    }

    pub(super) fn search_field(&self) -> &Entity<TextField> {
        &self.search
    }

    pub(super) fn sidebar_focus(&self) -> &FocusHandle {
        &self.sidebar_focus
    }

    /// Shown from outside: a menu item or the command line, the search cleared.
    pub(super) fn show_unfiltered(
        &mut self,
        location: SettingsLocation,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        self.clear_search(cx);
        self.show(location, cx);
        window.focus(&self.sidebar_focus, cx);
    }

    /// A row clicked or stepped to: the page starts at its top with fresh
    /// fields, and an edit under way on the last one ends.
    pub(super) fn show(&mut self, location: SettingsLocation, cx: &mut Context<SettingsView>) {
        if location != self.location {
            self.save_unsaved_fields(cx);
            self.location = location;
            self.fields.clear();
            self.keys_edit = None;
            self.icon_picker = None;
            self.open_menu = None;
            self.scroll.set_offset(gpui::Point::default());
            section_opened(self, cx);
        }
        cx.notify();
    }

    /// Another scope clears the search, as it lists other pages.
    pub(super) fn set_scope(&mut self, scope: SettingsScope, cx: &mut Context<SettingsView>) {
        self.clear_search(cx);
        let moved = self.location.moved_to(scope);
        self.show(moved, cx);
    }

    fn clear_search(&mut self, cx: &mut Context<SettingsView>) {
        if !self.search_text.is_empty() {
            self.search.update(cx, |field, cx| field.clear(cx));
            self.search_text.clear();
        }
    }

    fn step(&mut self, offset: isize, cx: &mut Context<SettingsView>) {
        let pages = super::sidebar::shown_pages(self);
        let stepped = self.location.stepped(offset, &pages);
        self.show(stepped, cx);
    }

    pub(super) fn toggle_menu(&mut self, id: SharedString, cx: &mut Context<SettingsView>) {
        self.open_menu = match &self.open_menu {
            Some(open) if *open == id => None,
            _ => Some(id),
        };
        cx.notify();
    }

    pub(super) fn is_menu_open(&self, id: &str) -> bool {
        self.open_menu.as_deref() == Some(id)
    }

    pub(super) fn close_menu(&mut self) {
        self.open_menu = None;
    }

    pub(super) fn start_recording(
        &mut self,
        command: ShortcutCommand,
        cx: &mut Context<SettingsView>,
    ) {
        self.keys_edit = Some(KeysEdit::Recording { command, met: None });
        cx.notify();
    }

    pub(super) fn start_recording_action(
        &mut self,
        project: ProjectId,
        row: Uuid,
        cx: &mut Context<SettingsView>,
    ) {
        self.keys_edit = Some(KeysEdit::RecordingAction(ActionKeysRecording {
            project,
            row,
            refusal: None,
        }));
        cx.notify();
    }

    /// A question about taken keys waits for its answer, so a click or a key
    /// elsewhere passes it by.
    fn is_taking_keys(&self) -> bool {
        match &self.keys_edit {
            Some(KeysEdit::Recording { met, .. }) => {
                !matches!(met, Some(RecordedKeys::Taken { .. }))
            }
            Some(KeysEdit::RecordingAction(_)) => true,
            Some(KeysEdit::AskingToRestore) | None => false,
        }
    }

    fn end_taking_keys(&mut self, cx: &mut Context<SettingsView>) {
        if self.is_taking_keys() {
            self.end_recording(cx);
        }
    }

    pub(super) fn recording_action(&self) -> Option<&ActionKeysRecording> {
        match &self.keys_edit {
            Some(KeysEdit::RecordingAction(recording)) => Some(recording),
            _ => None,
        }
    }

    /// The command line changes keys too, under whatever the Shortcuts page is asking.
    fn end_an_edit_of_changed_shortcuts(&mut self, cx: &App) {
        let in_force = shortcuts_in_force(cx);
        if self.shortcuts != in_force {
            self.shortcuts = in_force;
            if self.recording_action().is_none() {
                self.keys_edit = None;
            }
        }
    }

    /// A project removed here or in the sidebar leaves no page to show.
    fn leave_a_removed_project(&mut self, cx: &mut Context<SettingsView>) {
        let SettingsScope::Project(project) = &self.location.scope else {
            return;
        };
        if saved_workspace(cx).is_some_and(|it| it.project(project).is_none()) {
            self.clear_search(cx);
            self.show(SettingsLocation::START, cx);
        }
    }

    pub(super) fn end_recording(&mut self, cx: &mut Context<SettingsView>) {
        self.keys_edit = None;
        cx.notify();
    }

    pub(super) fn replace_keys(
        &mut self,
        command: ShortcutCommand,
        keys: KeyCombination,
        cx: &mut Context<SettingsView>,
    ) {
        shortcuts::replace_keys(command, keys, cx);
        self.end_recording(cx);
    }

    /// A field whose override was dropped starts afresh from the value in force next time.
    pub(super) fn forget_field(&mut self, id: &str) {
        self.fields.remove(id);
    }

    pub(super) fn page_field(&mut self, id: &str) -> Option<&mut PageField> {
        self.fields.get_mut(id)
    }

    pub(super) fn save_unsaved_fields(&self, cx: &mut App) {
        for field in self.fields.values() {
            field.save_unsaved(cx);
        }
    }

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
        let id = SharedString::from(id.to_owned());
        let placeholder = SharedString::from(placeholder.unwrap_or_default());
        let stored = read(cx);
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
            shape.applied_to(field)
        });
        let page_field =
            PageField::written_as_typed(id.clone(), field.clone(), stored, read, write, cx);
        self.fields.insert(id, page_field);
        field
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
        let id = SharedString::from(id.to_owned());
        if let Some(page_field) = self.fields.get_mut(&id) {
            page_field.follow(text, cx);
            return page_field.field.clone();
        }
        let colors = SettingsColors::of(is_dark(window));
        let field = cx.new(|cx| {
            let field = TextField::new(colors.field_text(), window, cx)
                .with_text(&text)
                .with_placeholder(placeholder.into())
                .spoken_as(label)
                .commits_when_left();
            shape.applied_to(field)
        });
        let page_field = PageField::committed(id.clone(), field.clone(), text, commit, cx);
        self.fields.insert(id, page_field);
        field
    }

    /// A row with a text field filling its control column.
    pub(super) fn field_row(
        &mut self,
        id: &'static str,
        label: String,
        info: Option<String>,
        field: FieldSpec,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let colors = SettingsColors::of(is_dark(window));
        let box_id = format!("{id}-box");
        let drawn = if field.is_enabled {
            let entity = self.field(
                id,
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

    /// A row's switch at its right; `is_enabled` greys the switch alone.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
    pub(super) fn switch_row(
        &self,
        id: &'static str,
        label: String,
        info: Option<String>,
        is_on: bool,
        is_enabled: bool,
        write: impl Fn(bool, &mut App) + 'static,
        colors: SettingsColors,
    ) -> FormRow {
        let control = switch(id, label.clone(), is_on, is_enabled, colors)
            .debug_selector(|| id.to_owned())
            .when(is_enabled, |switch| {
                switch.on_click(move |_, _, cx| write(!is_on, cx))
            })
            .into_any_element();
        labelled_row(
            id,
            label,
            info.map(SharedString::from),
            vec![control],
            colors,
        )
    }

    fn header(&self, colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
        let section = self.location.section;
        let accessory = (section.page() == SettingsPage::Shortcuts).then(|| {
            shortcuts_page::restore_button(
                matches!(self.keys_edit, Some(KeysEdit::AskingToRestore)),
                colors,
                cx,
            )
        });
        div()
            .id("settings-page-header")
            .acts_as_title_bar()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .px(px(HEADER_SIDE_INSET))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(HEADER_GAP))
            .bg(colors.bar)
            .border_b(px(RULE_THICKNESS))
            .border_color(colors.rule)
            .child(
                read_text("page-title", page_title(section.page()))
                    .flex_none()
                    .text_size(px(HEADER_TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text),
            )
            .children(part_title(section).map(|part| {
                read_text("page-part", t!("settings-part-crumb", part = part))
                    .flex_none()
                    .text_size(px(HEADER_TITLE_SIZE))
                    .text_color(colors.secondary_text)
            }))
            .child(spacer(HEADER_CAPTION_CLEARANCE))
            .child(
                read_text("page-caption", header_caption(&self.location.scope, cx))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .text_right()
                    .text_size(px(SMALL_TEXT_SIZE))
                    .text_color(colors.secondary_text),
            )
            .children(accessory.map(|accessory| {
                div()
                    .id(HEADER_ACCESSORY_SELECTOR)
                    .keeps_clicks_from_title_bar()
                    .debug_selector(|| HEADER_ACCESSORY_SELECTOR.to_owned())
                    .flex_none()
                    .child(accessory)
            }))
            .into_any_element()
    }

    fn page(
        &mut self,
        colors: SettingsColors,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let section = self.location.section;
        match self.location.scope.clone() {
            SettingsScope::AllProjects => app_pages::groups(self, section, colors, window, cx),
            SettingsScope::Project(project) => {
                project_pages::groups(self, &project, section, colors, window, cx)
            }
        }
    }
}

/// A row's text field: what it starts with, says while empty and writes.
pub(super) struct FieldSpec {
    pub(super) text: Box<dyn Fn(&App) -> String>,
    pub(super) placeholder: Option<String>,
    pub(super) write: FieldWrite,
    pub(super) is_monospaced: bool,
    pub(super) is_enabled: bool,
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

/// Reads again what a page shows and something outside the app changes.
fn section_opened(view: &mut SettingsView, cx: &mut Context<SettingsView>) {
    let section = view.location.section;
    agent_hooks::page_opened(view, section, cx);
    host_tools::page_opened(&view.location, cx);
    if section == SettingsSection::Appearance && fonts::known_fonts(cx).is_none() {
        fonts::find_fonts(cx);
    }
    read_permission_for(section, cx);
}

fn read_permission_for(section: SettingsSection, cx: &mut Context<SettingsView>) {
    if section == SettingsSection::Notifications {
        read_permission_again(cx);
    }
}

pub(super) fn menu_of(view: &mut SettingsView) -> &mut Option<SharedString> {
    &mut view.open_menu
}

/// Writes through the store and saves, giving nothing back, as a control's
/// write does.
pub(super) fn write_store(change_store: impl FnOnce(&mut WorkspaceStore), cx: &mut App) {
    change(cx, change_store);
}

/// "Applies to every project", or the project's folder, home as `~`.
fn header_caption(scope: &SettingsScope, cx: &App) -> String {
    match scope {
        SettingsScope::AllProjects => t!("settings-applies-to-all"),
        SettingsScope::Project(id) => {
            let project = saved_workspace(cx).and_then(|it| it.project(id));
            let home = home_directory().filter(|_| project.is_none_or(|it| it.host.is_none()));
            abbreviated_path(id, home.as_deref())
        }
    }
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.leave_a_removed_project(cx);
        self.end_an_edit_of_changed_shortcuts(cx);
        self.held_modifiers = held_modifiers(window.modifiers());
        let colors = SettingsColors::of(is_dark(window));
        window.set_window_title(&section_title(self.location.section));
        let groups = self.page(colors, window, cx);
        let sidebar = super::sidebar::sidebar(self, colors, cx);
        let page = div()
            .id("settings-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(revealing_the_focused(form(groups), &self.scroll));
        let page_bar = scroll_bar(
            "settings-page-scroll-bar",
            Axis::Vertical,
            self.scroll.clone(),
            colors.secondary_text,
            window,
            cx,
        );
        div()
            .id("settings-window")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            // As the button comes up, not down: the row's hint going away moves
            // the rows below, and the click that ends it would miss its target.
            .capture_any_mouse_up(cx.listener(|view, _, _, cx| view.end_taking_keys(cx)))
            .on_modifiers_changed(cx.listener(|view, _, _, cx| {
                if view.is_taking_keys() {
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_row()
            .font_family(self.font_family.clone())
            .text_color(colors.text)
            .bg(colors.page)
            .on_action(cx.listener(|view, _: &ShowPreviousSection, _, cx| view.step(-1, cx)))
            .on_action(cx.listener(|view, _: &ShowNextSection, _, cx| view.step(1, cx)))
            .on_action(|_: &FocusNextField, window, cx| focus_next_field(window, cx))
            .on_action(|_: &FocusPreviousField, window, cx| focus_previous_field(window, cx))
            .child(keeps_activating_clicks(|_, _| {}))
            .child(
                div()
                    .flex_none()
                    .w(px(SIDEBAR_WIDTH + DIVIDER_THICKNESS))
                    .h_full()
                    .border_r(px(DIVIDER_THICKNESS))
                    .border_color(colors.rule)
                    // Its search field asks to be shown, which is not the page's to do.
                    .on_children_prepainted(|_, window, _| {
                        window.take_autoscroll();
                    })
                    .child(sidebar),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.header(colors, cx))
                    .child(under_scroll_bar(page, Some(page_bar))),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gpui::{Modifiers, TestAppContext, TestDispatcher};
    use multishell_core::model::settings::{NotifiableState, ProjectAction, ShortcutPlatform};
    use multishell_core::store::StateFile;
    use multishell_daemon::agent_hooks::InstallState;
    use multishell_platform::{NotificationPermission, count_title_bar_double_clicks_for_test};
    use multishell_ui::appearance::{Appearance, set_default_appearance_for_test};
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
    use tempfile::TempDir;

    use super::*;
    use crate::clicks_for_test::click;
    use crate::notifications::permission::fake::FakeDesk;
    use crate::notifications::permission::known_permission;
    use crate::two_families_for_test::{TwoFamilies, WIDE_FAMILY, WIDE_FONT};
    use crate::window_requests::write_global_setting;
    use crate::workspace::tests::double_click;

    const PAGE_BAR: &str = "settings-page-scroll-bar";
    const SNIPPET_BAR: &str = "agent-hooks-snippet-scroll-bar";
    const FIELD_BAR: &str = "text-field-scroll-bar";

    fn set_up(store: WorkspaceStore, cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            cx.set_global(crate::app::control_words());
            set_default_appearance_for_test(cx);
        });
    }

    #[test]
    fn the_window_keeps_the_systems_font_whatever_the_ui_font_chosen() {
        let folder = tempfile::tempdir().unwrap();
        let state_file = StateFile::new(folder.path().join("state.json"));
        let (store, _) = WorkspaceStore::restored_from(state_file);
        let text_system = Arc::new(TwoFamilies::new());
        let dispatcher = TestDispatcher::new(0);
        let mut cx = TestAppContext::build_with_text_system(dispatcher, None, text_system.clone());
        set_up(store, &mut cx);
        cx.update(|cx| cx.global_mut::<Appearance>().ui_font_family = WIDE_FAMILY.into());

        cx.add_window(|window, cx| SettingsView::new(SettingsLocation::START, window, cx));
        cx.run_until_parked();

        let shaped = text_system.shaped.lock().unwrap();
        let in_chosen_font: Vec<_> = shaped.iter().filter(|it| it.1 == WIDE_FONT).collect();
        assert!(!shaped.is_empty());
        assert!(in_chosen_font.is_empty(), "{in_chosen_font:?}");
    }

    #[test]
    fn every_page_of_both_scopes_draws() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(Path::new("/repos/demo"), None);
        let project = store.workspace().projects[0].id().clone();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let window =
            cx.add_window(|window, cx| SettingsView::new(SettingsLocation::START, window, cx));
        for scope in [SettingsScope::AllProjects, SettingsScope::Project(project)] {
            for page in SettingsPage::pages(&scope) {
                for section in page.sections(&scope) {
                    let location = SettingsLocation {
                        scope: scope.clone(),
                        section: *section,
                    };
                    window
                        .update(&mut cx, |view, _, cx| view.show(location, cx))
                        .unwrap();
                    cx.run_until_parked();
                    let drawn = window.update(&mut cx, |view, _, _| view.location.section);
                    assert_eq!(drawn.unwrap(), *section);
                }
            }
        }
    }

    fn hook_file(state: InstallState) -> AgentHookFile {
        AgentHookFile {
            agent: "claude".to_owned(),
            file: "/home/me/.claude/settings.json".into(),
            state,
            snippet: String::new(),
        }
    }

    #[test]
    fn hook_files_read_before_a_later_read_or_a_change_are_never_shown_after_it() {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let (view, cx) =
            cx.add_window_view(|window, cx| SettingsView::new(SettingsLocation::START, window, cx));
        let begin_read = |cx: &mut gpui::VisualTestContext| {
            let (answer, answered) = tokio::sync::oneshot::channel();
            view.update(cx, |view, cx| {
                agent_hooks::show_hook_files(view, async move { answered.await.unwrap() }, cx);
            });
            answer
        };
        let shown = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| {
                let files = view.agent_hook_files.iter();
                files.map(|file| file.state).collect::<Vec<_>>()
            })
        };

        let older = begin_read(cx);
        let newer = begin_read(cx);
        newer
            .send(Ok(vec![hook_file(InstallState::Current)]))
            .unwrap();
        cx.run_until_parked();
        let _dropped = older.send(Ok(vec![hook_file(InstallState::Stale)]));
        cx.run_until_parked();
        assert_eq!(shown(cx), [InstallState::Current]);

        let before_the_change = begin_read(cx);
        view.update_in(cx, |_, window, cx| {
            let changed = vec![hook_file(InstallState::Absent)];
            agent_hooks::follow_change(async move { Ok(changed) }, window, cx);
        });
        cx.run_until_parked();
        let _dropped = before_the_change.send(Ok(vec![hook_file(InstallState::Stale)]));
        cx.run_until_parked();
        assert_ne!(shown(cx), [InstallState::Stale]);
    }

    #[test]
    fn show_opens_an_agents_file_as_written_and_copy_puts_it_on_the_clipboard() {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        cx.update(|cx| {
            use multishell_ui::components::text_field;
            multishell_ui::key_binding::bind_keys_in(
                text_field::KEY_CONTEXT,
                text_field::shortcuts(),
                cx,
            );
        });
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::AgentHooks,
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        let snippet = "{\n  \"hooks\" : {}\n}";
        view.update(cx, |view, cx| {
            view.agent_hook_files = vec![AgentHookFile {
                agent: "claude".to_owned(),
                file: format!("/home/me/{}settings.json", "folder/".repeat(30)).into(),
                state: InstallState::Current,
                snippet: snippet.to_owned(),
            }];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("popover-bubble").is_none());

        let Some(show) = cx.debug_bounds("agent-hooks-show-claude") else {
            panic!("no Show button on the claude row");
        };
        cx.simulate_click(show.center(), Modifiers::none());
        cx.run_until_parked();
        let Some(copy) = cx.debug_bounds("agent-hooks-copy-claude") else {
            panic!("Show opened no popover with Copy");
        };
        let path = cx.debug_bounds("agent-hooks-path").unwrap();
        assert!(copy.left() - path.right() >= px(24.0), "{path:?} {copy:?}");
        cx.simulate_click(copy.center(), Modifiers::none());
        cx.run_until_parked();

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(snippet));
        assert!(cx.debug_bounds("popover-bubble").is_some());

        let text = cx.debug_bounds("agent-hooks-snippet-claude").unwrap();
        let second_line = text.origin + gpui::point(px(24.0), px(24.0));
        double_click(second_line, cx);
        cx.simulate_keystrokes("secondary-c");

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("hooks"));
    }

    #[test]
    fn an_agents_file_longer_than_its_popover_has_a_scroll_bar_that_starts_afresh_with_it() {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::AgentHooks,
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.agent_hook_files = vec![AgentHookFile {
                agent: "claude".to_owned(),
                file: "/home/me/.claude/settings.json".into(),
                state: InstallState::Current,
                snippet: "a line\n".repeat(200),
            }];
            cx.notify();
        });
        cx.run_until_parked();
        click("agent-hooks-show-claude", cx);
        assert!(is_thumb_drawn_for_test(SNIPPET_BAR, cx));
        let thumb_top = |cx: &mut gpui::VisualTestContext| {
            let bar = cx.debug_bounds(SNIPPET_BAR).unwrap();
            cx.update(|window, _| {
                let bar = bar.scale(window.scale_factor());
                let quads = window.painted_quads();
                let thumb = quads.iter().rfind(|quad| {
                    bar.contains(&quad.bounds.center()) && quad.bounds.size.width < bar.size.width
                });
                thumb.unwrap().bounds.top()
            })
        };
        let at_the_start = thumb_top(cx);

        drag_thumb_for_test(SNIPPET_BAR, 60.0, cx);
        assert!(thumb_top(cx) > at_the_start);
        click("agent-hooks-show-claude", cx);
        assert!(cx.debug_bounds(SNIPPET_BAR).is_none());
        click("agent-hooks-show-claude", cx);

        assert_eq!(thumb_top(cx), at_the_start);
    }

    #[test]
    fn a_settings_page_taller_than_its_window_has_a_scroll_bar_that_scrolls_it() {
        let names: Vec<String> = (0..60).map(|number| format!("Action {number}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_folder, mut cx, location) = actions_page_over(&names);
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        assert!(is_thumb_drawn_for_test(PAGE_BAR, cx));

        drag_thumb_for_test(PAGE_BAR, 2000.0, cx);

        view.read_with(cx, |view, _| {
            assert!(view.scroll.max_offset().y > px(0.0));
            assert_eq!(view.scroll.offset().y, -view.scroll.max_offset().y);
        });
    }

    #[test]
    fn a_script_longer_than_its_field_has_a_scroll_bar() {
        let (_folder, mut cx, location) = project_page(SettingsSection::HooksCreate, |_, _| {});
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        assert!(!is_thumb_drawn_for_test(FIELD_BAR, cx));

        view.update(cx, |view, cx| {
            for field in view.fields.values() {
                field
                    .field
                    .update(cx, |field, cx| field.set_text(&"true\n".repeat(40), cx));
            }
        });
        cx.run_until_parked();

        assert!(is_thumb_drawn_for_test(FIELD_BAR, cx));
    }

    #[test]
    fn the_scope_menu_of_many_projects_scrolls_inside_the_window() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        for number in 0..60 {
            store.add_project(Path::new(&format!("/repos/demo-{number}")), None);
        }
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let (_view, cx) =
            cx.add_window_view(|window, cx| SettingsView::new(SettingsLocation::START, window, cx));
        cx.run_until_parked();

        let scope = cx.debug_bounds("settings-scope").unwrap();
        cx.simulate_click(scope.center(), Modifiers::none());
        cx.run_until_parked();

        let menu = cx.debug_bounds("context-menu").unwrap();
        let window = cx.update(|window, _| window.viewport_size());
        assert!(menu.bottom() < window.height, "{menu:?} {window:?}");
    }

    #[test]
    fn the_notifications_page_reads_the_permission_as_it_opens_and_a_toggle_asks_for_it() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut none = store.workspace().notification_preference;
        for &state in NotifiableState::ALL {
            none.set(state, false);
        }
        store.set_notification_preference(none);
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let desk = cx.update(|cx| {
            FakeDesk::install(
                NotificationPermission::NotAsked,
                NotificationPermission::Refused,
                cx,
            )
        });
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::Notifications,
        };
        let (_view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        assert!(!desk.calls.borrow().contains(&"request"));
        assert_eq!(
            cx.update(|_, cx| known_permission(cx)),
            Some(NotificationPermission::NotAsked)
        );

        let toggle = cx.debug_bounds("notifications-attention").unwrap();
        cx.simulate_click(toggle.center(), Modifiers::none());
        cx.run_until_parked();

        assert_eq!(desk.calls.borrow().last(), Some(&"request"));
        assert_eq!(
            cx.update(|_, cx| known_permission(cx)),
            Some(NotificationPermission::Refused)
        );
    }

    fn project_page(
        section: SettingsSection,
        change: impl FnOnce(&mut WorkspaceStore, &ProjectId),
    ) -> (TempDir, TestAppContext, SettingsLocation) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(Path::new("/repos/demo"), None);
        let project = store.workspace().projects[0].id().clone();
        change(&mut store, &project);
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let scope = SettingsScope::Project(project);
        (folder, cx, SettingsLocation { scope, section })
    }

    fn actions_page_over(names: &[&str]) -> (TempDir, TestAppContext, SettingsLocation) {
        project_page(SettingsSection::Actions, |store, project| {
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.actions = names
                .iter()
                .map(|name| ProjectAction::new(*name, "true"))
                .collect();
            store.set_project_settings(project, settings);
        })
    }

    const PORT_START: &str = "worktrees-port-block-start";
    const HOOK_TIMEOUT: &str = "worktrees-hook-timeout";

    fn new_worktrees_page(
        cx: &mut TestAppContext,
    ) -> (TempDir, Entity<SettingsView>, &mut gpui::VisualTestContext) {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        set_up(store, cx);
        cx.update(|cx| {
            use multishell_ui::components::text_field;
            multishell_ui::key_binding::bind_keys_in(
                text_field::KEY_CONTEXT,
                text_field::shortcuts(),
                cx,
            );
        });
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::WorktreesNew,
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        (folder, view, cx)
    }

    fn type_over(
        id: &str,
        text: &str,
        view: &Entity<SettingsView>,
        cx: &mut gpui::VisualTestContext,
    ) {
        let field = view.read_with(cx, |view, _| view.fields[id].field.clone());
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(text);
        cx.run_until_parked();
    }

    fn shown_in(id: &str, view: &Entity<SettingsView>, cx: &mut gpui::VisualTestContext) -> String {
        view.read_with(cx, |view, cx| {
            view.fields[id].field.read(cx).text().to_owned()
        })
    }

    fn saved_port_start(cx: &mut gpui::VisualTestContext) -> i64 {
        cx.update(|_, cx| saved_workspace(cx).unwrap().port_block_start)
    }

    #[test]
    fn a_number_is_saved_on_return_within_its_limits_and_shown_as_saved() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        let before = saved_port_start(cx);

        type_over(PORT_START, "70000", &view, cx);
        assert_eq!(saved_port_start(cx), before);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        assert_eq!(saved_port_start(cx), 65535);
        assert_eq!(shown_in(PORT_START, &view, cx), "65535");
    }

    #[test]
    fn a_number_is_saved_on_leaving_its_field_and_text_that_is_none_goes_back() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);

        type_over(HOOK_TIMEOUT, "-5", &view, cx);
        type_over(PORT_START, "soon", &view, cx);
        assert_eq!(shown_in(HOOK_TIMEOUT, &view, cx), "0");
        type_over(HOOK_TIMEOUT, "90", &view, cx);

        let saved = saved_port_start(cx).to_string();
        assert_eq!(shown_in(PORT_START, &view, cx), saved);
    }

    #[test]
    fn a_field_follows_a_value_set_elsewhere_and_the_next_key_adds_to_it() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        type_over("worktrees-branch-prefix", "kp/", &view, cx);

        cx.update(|_, cx| {
            for (key, value) in [
                ("worktreeDefaults.branchPrefix", "team/"),
                ("portBlockStart", "4100"),
            ] {
                write_global_setting(key, value, cx).unwrap();
            }
        });
        cx.run_until_parked();
        assert_eq!(shown_in("worktrees-branch-prefix", &view, cx), "team/");
        assert_eq!(shown_in(PORT_START, &view, cx), "4100");

        cx.simulate_input("x");
        cx.run_until_parked();
        let saved = cx.update(|_, cx| saved_workspace(cx).unwrap().worktree_defaults.clone());
        assert_eq!(saved.branch_prefix, "team/x");
    }

    #[test]
    fn a_number_being_typed_is_kept_when_another_is_set_elsewhere() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        type_over(PORT_START, "40", &view, cx);

        cx.update(|_, cx| write_global_setting("portBlockStart", "4100", cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(shown_in(PORT_START, &view, cx), "40");

        cx.simulate_input("00");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(saved_port_start(cx), 4000);
    }

    #[test]
    fn a_list_field_keeps_the_new_line_typed_though_the_store_drops_it() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let scope = location.scope.clone();
        let location = SettingsLocation {
            scope,
            section: SettingsSection::HooksCreate,
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        let id = "hooks-linked-paths";
        let field = view.read_with(cx, |view, _| view.fields[id].field.clone());

        field.update(cx, |field, cx| field.set_text(".env\n", cx));
        cx.run_until_parked();

        assert_eq!(shown_in(id, &view, cx), ".env\n");
    }

    #[test]
    fn a_number_still_being_typed_is_saved_as_its_page_or_window_goes() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);

        type_over(PORT_START, "4000", &view, cx);
        view.update(cx, |view, cx| view.show(SettingsLocation::START, cx));
        cx.run_until_parked();
        assert_eq!(saved_port_start(cx), 4000);

        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::WorktreesNew,
        };
        view.update(cx, |view, cx| view.show(location, cx));
        cx.run_until_parked();
        type_over(PORT_START, "5000", &view, cx);
        drop(view);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(
            cx.cx
                .update(|cx| saved_workspace(cx).unwrap().port_block_start),
            5000
        );
    }

    #[test]
    fn a_global_value_opens_the_all_projects_page_that_sets_it() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();

        click("project-send-conflicts-open-global", cx);

        let shown = view.read_with(cx, |view, _| view.location().clone());
        assert_eq!(
            shown,
            SettingsLocation {
                scope: SettingsScope::AllProjects,
                section: SettingsSection::WorktreesExisting,
            }
        );
    }

    #[test]
    fn a_default_branch_no_page_sets_is_no_link() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let (_view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("project-default-branch-open-global")
                .is_none()
        );
    }

    #[test]
    fn removing_the_project_shown_turns_the_window_to_its_first_page_with_no_search() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Terminal, |_, _| {});
        let project = match &location.scope {
            SettingsScope::Project(project) => project.clone(),
            SettingsScope::AllProjects => panic!("a project's page is on a project"),
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.update(|window, cx| {
            let search = view.read(cx).search_field().focus_handle(cx);
            window.focus(&search, cx);
        });
        cx.simulate_input("terminal");
        assert_eq!(view.read_with(cx, |view, _| view.search_text().len()), 8);

        cx.update(|window, cx| {
            change(cx, |store| store.remove_project(&project));
            window.refresh();
        });
        cx.run_until_parked();

        let shown = view.read_with(cx, |view, _| view.location().clone());
        assert_eq!(shown, SettingsLocation::START);
        assert_eq!(view.read_with(cx, |view, _| view.search_text().len()), 0);
    }

    #[test]
    fn a_custom_agents_flags_are_not_offered_as_its_command_holds_them() {
        for (agent, has_flags) in [("claude", true), ("custom", false)] {
            let (_folder, mut cx, location) = project_page(SettingsSection::Agents, |store, _| {
                store.set_preferred_agent(Some(agent));
            });
            let (_view, cx) =
                cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
            cx.run_until_parked();
            assert_eq!(
                cx.debug_bounds("project-flags").is_some(),
                has_flags,
                "{agent}"
            );
        }
    }

    #[test]
    fn a_recording_row_shows_the_modifiers_held_and_a_click_on_another_moves_to_it() {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::ShortcutsTerminal,
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        click(ShortcutCommand::SplitRight.word(), cx);
        assert_eq!(
            recorded_command(&view, cx),
            Some(ShortcutCommand::SplitRight)
        );

        cx.simulate_modifiers_change(Modifiers::command_shift());
        cx.run_until_parked();
        let held = view.read_with(cx, |view, _| view.held_modifiers);
        assert_eq!(shortcuts::recorder_text(held, ShortcutPlatform::Mac), "⇧⌘");
        cx.simulate_modifiers_change(Modifiers::none());

        click(ShortcutCommand::SplitDown.word(), cx);
        assert_eq!(
            recorded_command(&view, cx),
            Some(ShortcutCommand::SplitDown)
        );

        cx.simulate_click(gpui::point(px(400.0), px(20.0)), Modifiers::none());
        assert_eq!(recorded_command(&view, cx), None);
    }

    fn recorded_command(
        view: &Entity<SettingsView>,
        cx: &gpui::VisualTestContext,
    ) -> Option<ShortcutCommand> {
        view.read_with(cx, |view, _| match view.keys_edit {
            Some(KeysEdit::Recording { command, .. }) => Some(command),
            _ => None,
        })
    }

    fn icon_page(saved: Option<&str>) -> (TempDir, TestAppContext, SettingsLocation) {
        project_page(SettingsSection::General, |store, project| {
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.icon_glyph = saved.map(str::to_owned);
            store.set_project_settings(project, settings);
        })
    }

    fn open_icon_picker(
        cx: &mut TestAppContext,
        location: SettingsLocation,
    ) -> (Entity<SettingsView>, &mut gpui::VisualTestContext) {
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.simulate_resize(gpui::size(px(860.0), px(900.0)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("icon-picker-grid").is_none());
        click("project-icon-field", cx);
        assert!(cx.debug_bounds("icon-picker-grid").is_some());
        (view, cx)
    }

    fn saved_glyph(cx: &mut gpui::VisualTestContext) -> Option<String> {
        cx.update(|_, cx| {
            let project = &saved_workspace(cx).unwrap().projects[0];
            project.settings.icon_glyph.clone()
        })
    }

    #[test]
    fn the_icon_picker_opens_on_the_icon_drawn_and_the_arrows_and_return_pick_from_there() {
        let (_folder, mut cx, location) = icon_page(Some("hammer"));
        let (_view, cx) = open_icon_picker(&mut cx, location);
        let grid = cx.debug_bounds("icon-picker-grid").unwrap();
        let hammer = cx.debug_bounds("icon-picker-hammer").unwrap();
        assert!((hammer.center().y - grid.center().y).abs() < px(1.0));

        cx.simulate_keystrokes("right down");
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
        cx.simulate_keystrokes("enter");

        assert_eq!(saved_glyph(cx).as_deref(), Some("paintbrush.pointed"));
        assert!(cx.debug_bounds("icon-picker-grid").is_none());
    }

    #[test]
    fn escape_a_press_outside_and_one_on_the_field_close_the_icon_picker_with_nothing_picked() {
        let closings: [fn(&mut gpui::VisualTestContext); 3] = [
            |cx| cx.simulate_keystrokes("escape"),
            |cx| cx.simulate_click(gpui::point(px(400.0), px(890.0)), Modifiers::none()),
            |cx| {
                let field = cx.debug_bounds("project-icon-field").unwrap();
                cx.simulate_click(field.center(), Modifiers::none());
            },
        ];
        for (index, close) in closings.into_iter().enumerate() {
            let (_folder, mut cx, location) = icon_page(Some("hammer"));
            let (_view, cx) = open_icon_picker(&mut cx, location);
            cx.simulate_keystrokes("right");

            close(cx);
            cx.run_until_parked();

            assert!(cx.debug_bounds("icon-picker-grid").is_none(), "{index}");
            assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"), "{index}");
        }
    }

    #[test]
    fn the_keyboard_goes_back_to_the_settings_sidebar_once_the_icon_picker_closes() {
        let (_folder, mut cx, location) = icon_page(None);
        let (view, cx) = open_icon_picker(&mut cx, location);
        let has_sidebar_keyboard = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| view.read(cx).sidebar_focus.is_focused(window))
        };
        assert!(!has_sidebar_keyboard(cx));

        cx.simulate_keystrokes("escape");

        assert!(has_sidebar_keyboard(cx));
    }

    #[test]
    fn a_group_button_brings_its_header_to_the_top_and_a_click_picks_from_it() {
        let (_folder, mut cx, location) = icon_page(None);
        let (_view, cx) = open_icon_picker(&mut cx, location);
        assert!(cx.debug_bounds("icon-picker-hammer").is_none());

        click("icon-picker-group-5", cx);

        let grid = cx.debug_bounds("icon-picker-grid").unwrap();
        let header = cx.debug_bounds("icon-picker-header-5").unwrap();
        assert_eq!(header.top(), grid.top());
        click("icon-picker-hammer", cx);
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
    }

    #[test]
    fn the_folder_picked_for_a_project_saves_no_glyph() {
        let (_folder, mut cx, location) = icon_page(Some("folder.fill"));
        let (_view, cx) = open_icon_picker(&mut cx, location);

        click("icon-picker-folder", cx);

        assert_eq!(saved_glyph(cx), None);
    }

    #[test]
    fn a_saved_name_no_build_offers_is_kept_until_another_is_picked() {
        let (_folder, mut cx, location) = icon_page(Some("sparkle.magnifyingglass"));
        let (_view, cx) = open_icon_picker(&mut cx, location);
        cx.simulate_keystrokes("escape");
        assert_eq!(saved_glyph(cx).as_deref(), Some("sparkle.magnifyingglass"));
    }

    fn action_names(cx: &mut gpui::VisualTestContext) -> Vec<String> {
        cx.update(|_, cx| {
            saved_workspace(cx).unwrap().projects[0]
                .settings
                .actions
                .iter()
                .map(|it| it.name.clone())
                .collect()
        })
    }

    #[test]
    fn a_row_dragged_by_its_handle_onto_the_lower_half_of_the_last_lands_last() {
        let (_folder, mut cx, location) = actions_page_over(&["Serve", "Migrate", "Seed"]);
        let (_view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        let handle = cx.debug_bounds("action-drag-0").unwrap();
        let last = cx.debug_bounds("action-row-2").unwrap();
        let lower_half = last.bottom_left() + gpui::point(last.size.width / 2.0, px(-4.0));
        let left = gpui::MouseButton::Left;

        cx.simulate_mouse_down(handle.center(), left, Modifiers::none());
        cx.simulate_mouse_move(
            handle.center() + gpui::point(px(0.0), px(10.0)),
            left,
            Modifiers::none(),
        );
        cx.simulate_mouse_move(lower_half, left, Modifiers::none());
        cx.simulate_mouse_up(lower_half, left, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(action_names(cx), ["Migrate", "Seed", "Serve"]);
    }

    #[test]
    fn a_dropped_row_and_those_it_passed_slide_to_their_places_unless_motion_is_reduced() {
        for reduces_motion in [false, true] {
            let (_folder, mut cx, location) = actions_page_over(&["Serve", "Migrate", "Seed"]);
            cx.update(|cx| cx.set_reduce_motion(reduces_motion));
            let (_view, cx) =
                cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
            cx.run_until_parked();
            let top_of = |row: &'static str, cx: &mut gpui::VisualTestContext| {
                cx.run_until_parked();
                cx.debug_bounds(row).unwrap().top()
            };
            let let_pass = |milliseconds, cx: &mut gpui::VisualTestContext| {
                let time = std::time::Duration::from_millis(milliseconds);
                cx.executor().advance_clock(time);
                cx.update(|window, cx| window.simulate_next_frame(cx));
            };
            let places = ["action-row-0", "action-row-1", "action-row-2"];
            let [first, second, third] = places.map(|row| top_of(row, cx));
            let handle = cx.debug_bounds("action-drag-0").unwrap().center();
            let last = cx.debug_bounds("action-row-2").unwrap();
            let lower_half = last.bottom_left() + gpui::point(last.size.width / 2.0, px(-4.0));
            let left = gpui::MouseButton::Left;

            cx.simulate_mouse_down(handle, left, Modifiers::none());
            for place in [handle + gpui::point(px(0.0), px(10.0)), lower_half] {
                cx.simulate_mouse_move(place, left, Modifiers::none());
            }
            cx.simulate_mouse_up(lower_half, left, Modifiers::none());

            assert_eq!(action_names(cx), ["Migrate", "Seed", "Serve"]);
            if !reduces_motion {
                assert_eq!(places.map(|row| top_of(row, cx)), [second, third, first]);
                let_pass(70, cx);
                let [migrate, _, serve] = places.map(|row| top_of(row, cx));
                assert!(first < migrate && migrate < second, "{migrate:?}");
                assert!(first < serve && serve < third, "{serve:?}");
                let_pass(200, cx);
            }
            assert_eq!(places.map(|row| top_of(row, cx)), [first, second, third]);
        }
    }

    #[test]
    fn the_pointer_entering_a_same_button_draws_override_in_its_place() {
        let (_folder, mut cx, location) = actions_page_over(&["Serve"]);
        let (_view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();
        let row =
            cx.update(|_, cx| saved_workspace(cx).unwrap().projects[0].settings.actions[0].row);
        let selector: &'static str = format!("action-keys-{row}").leak();
        let same = cx.debug_bounds(selector).unwrap();

        cx.simulate_mouse_move(same.center(), None, Modifiers::none());
        cx.run_until_parked();

        let hovered = cx.debug_bounds(selector).unwrap();
        assert!(hovered.size.width > same.size.width);
    }

    #[test]
    fn a_double_click_on_the_page_header_acts_as_one_on_a_title_bar_and_on_its_button_does_not() {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsPage::Shortcuts.sections(&SettingsScope::AllProjects)[0],
        };
        let (_view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.simulate_resize(gpui::size(px(860.0), px(640.0)));
        cx.run_until_parked();
        let count = cx.update(|_, cx| count_title_bar_double_clicks_for_test(cx));
        let restore = cx.debug_bounds(HEADER_ACCESSORY_SELECTOR).unwrap();

        double_click(restore.center(), cx);
        assert_eq!(count.take(), 0);
        double_click(
            gpui::point(px(SIDEBAR_WIDTH + 250.0), px(HEADER_HEIGHT / 2.0)),
            cx,
        );
        assert_eq!(count.take(), 1);
    }
}
