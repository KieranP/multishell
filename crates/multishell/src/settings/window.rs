//! The Settings window's root: the sidebar beside the page for where it
//! points, and what the pages share, their fields, pop-ups and switches.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeystrokeEvent,
    ScrollHandle, SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{
    KeyCombination, ShortcutCommand, ShortcutModifiers, ShortcutOverrides,
};
use multishell_core::store::WorkspaceStore;
use multishell_daemon::agent_hooks::AgentHookFile;
use uuid::Uuid;

use super::action_drag::ActionDrag;
use super::action_keys::ActionKeysRecording;
use super::colors::{SettingsColors, is_dark};
use super::controls::{disabled_field_box, field_box, pop_up_face, switch};
use super::form::{FormRow, SMALL_TEXT_SIZE, labeled};
use super::icon_palette::IconPalette;
use super::labels::{page_title, part_title, section_title};
use super::location::{SettingsLocation, SettingsPage, SettingsScope, SettingsSection};
use super::shortcuts::{RecordedKeys, held_modifiers};
use super::sidebar::SIDEBAR_WIDTH;
use super::{action_keys, agent_hooks, app_pages, fonts, host_tools, project_pages, shortcuts};
use crate::appearance::Appearance;
use crate::clipboard;
use crate::components::context_menu::{
    ContextMenuItem, MenuButton, MenuPlacement, context_menu, dismissing, has_open_menu,
    scrolling_context_menu,
};
use crate::components::screen_reader::read_text;
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::components::title_bar::TitleBarElement;
use crate::menus::shortcuts_in_force;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::notifications::permission::read_permission_again;
use crate::words::t;
use crate::workspace::{abbreviated_path, settings_came_or_left};
use crate::workspace_state::{change, saved_workspace};

actions!(settings_window, [ShowPreviousSection, ShowNextSection]);

pub(crate) const KEY_CONTEXT: &str = "SettingsWindow";

pub(crate) const SIDEBAR_KEY_CONTEXT: &str = "SettingsSidebar";
/// SwiftUI's `Divider`, between the sidebar and the page.
const DIVIDER_THICKNESS: f32 = 1.0;
const HEADER_HEIGHT: f32 = 50.0;
const HEADER_SIDE_INSET: f32 = 18.0;
const HEADER_ACCESSORY_SELECTOR: &str = "settings-header-accessory";
const HEADER_TITLE_SIZE: f32 = 15.0;
const HEADER_GAP: f32 = 6.0;
const MENU_TEXT_SIZE: f32 = 13.0;
pub(super) const MARK_SIZE: f32 = 10.0;
const SCRIPT_FIELD_LINES: usize = 4;
/// Past this many items a pop-up's list scrolls, as every font would run off the window.
const SCROLLING_MENU_ITEMS: usize = 16;
const SCROLLING_MENU_HEIGHT: f32 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FieldShape {
    OneLine,
    /// A number's, its text ending at the field's right edge.
    OneLineAtRight,
    /// A script's, always as tall as `SCRIPT_FIELD_LINES` and scrolling past them.
    SeveralLines,
}

/// What a field writes as it is typed in.
pub(crate) type FieldWrite = Rc<dyn Fn(&str, &mut App)>;

/// What a field committed on Return or on leaving writes, answering the text
/// it then shows: what was stored, or the stored text where it was refused.
pub(crate) type FieldCommit = Rc<dyn Fn(&str, &mut App) -> String>;

/// What a pop-up item writes when it is chosen.
pub(crate) type ChoiceWrite<T> = Rc<dyn Fn(T, &mut App)>;

pub(crate) struct SettingsView {
    location: SettingsLocation,
    search: Entity<TextField>,
    search_text: String,
    /// The pop-up whose list is open, by its id.
    open_menu: Option<SharedString>,
    /// The page's fields by id, made as it first draws, gone when it changes.
    fields: HashMap<SharedString, Entity<TextField>>,
    field_subscriptions: HashMap<SharedString, Subscription>,
    /// The Shortcuts row taking keys, and what the last keys typed there met.
    pub(super) recording: Option<ShortcutCommand>,
    pub(super) recorded: Option<RecordedKeys>,
    pub(super) recording_action: Option<ActionKeysRecording>,
    /// As the window was last drawn.
    pub(super) held_modifiers: ShortcutModifiers,
    pub(super) icon_palette: Option<IconPalette>,
    /// Left behind by a drag let go off the rows; read only while one is under way.
    pub(super) action_drag: Option<ActionDrag>,
    pub(super) is_asking_to_restore: bool,
    /// As the window was last drawn.
    shortcuts: ShortcutOverrides,
    /// Each agent's hook file as the host last read it, empty until it answers.
    pub(super) agent_hook_files: Vec<AgentHookFile>,
    /// `None` until read off the main thread as the page opens.
    pub(super) is_command_line_tool_installed: Option<bool>,
    pub(super) is_installing_command_line_tool: bool,
    focus_handle: FocusHandle,
    sidebar_focus: FocusHandle,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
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
                field.update(cx, |field, cx| field.set_colors(colors.field_text(), cx));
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
            let took = view
                .update(cx, |view, cx| {
                    shortcuts::intercept(view, &event.keystroke, cx)
                        || action_keys::intercept(view, &event.keystroke, cx)
                })
                .unwrap_or(false);
            if took {
                cx.stop_propagation();
            }
        });
        section_opened(&location, cx);
        let focus_handle = cx.focus_handle();
        let sidebar_focus = cx.focus_handle();
        window.focus(&sidebar_focus, cx);
        SettingsView {
            location,
            search,
            search_text: String::new(),
            open_menu: None,
            fields: HashMap::new(),
            field_subscriptions: HashMap::new(),
            recording: None,
            recorded: None,
            recording_action: None,
            held_modifiers: ShortcutModifiers::NONE,
            icon_palette: None,
            action_drag: None,
            is_asking_to_restore: false,
            shortcuts: shortcuts_in_force(cx),
            agent_hook_files: Vec::new(),
            is_command_line_tool_installed: None,
            is_installing_command_line_tool: false,
            focus_handle,
            sidebar_focus,
            scroll: ScrollHandle::new(),
            _subscriptions: vec![typed, recolored, came_forward, recorder],
        }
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
        if !self.search_text.is_empty() {
            self.search.update(cx, |field, cx| field.clear(cx));
            self.search_text.clear();
        }
        self.show(location, cx);
        window.focus(&self.sidebar_focus, cx);
    }

    /// A row clicked or stepped to: the page starts at its top with fresh
    /// fields, and an edit under way on the last one ends.
    pub(super) fn show(&mut self, location: SettingsLocation, cx: &mut Context<SettingsView>) {
        if location != self.location {
            self.location = location;
            self.fields.clear();
            self.field_subscriptions.clear();
            self.end_shortcuts_edit();
            self.recording_action = None;
            self.icon_palette = None;
            self.open_menu = None;
            self.scroll.set_offset(gpui::Point::default());
            section_opened(&self.location, cx);
        }
        cx.notify();
    }

    /// Another scope clears the search, as it lists other pages.
    pub(super) fn set_scope(&mut self, scope: SettingsScope, cx: &mut Context<SettingsView>) {
        if !self.search_text.is_empty() {
            self.search.update(cx, |field, cx| field.clear(cx));
            self.search_text.clear();
        }
        let moved = self.location.moved_to(scope);
        self.show(moved, cx);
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
        self.recording = Some(command);
        self.recorded = None;
        self.recording_action = None;
        self.is_asking_to_restore = false;
        cx.notify();
    }

    pub(super) fn start_recording_action(
        &mut self,
        project: ProjectId,
        row: Uuid,
        cx: &mut Context<SettingsView>,
    ) {
        self.end_shortcuts_edit();
        self.recording_action = Some(ActionKeysRecording {
            project,
            row,
            refusal: None,
        });
        cx.notify();
    }

    /// A question about taken keys waits for its answer, so a click or a key
    /// elsewhere passes it by.
    fn is_taking_keys(&self) -> bool {
        let is_asking = matches!(self.recorded, Some(RecordedKeys::Taken { .. }));
        self.recording_action.is_some() || (self.recording.is_some() && !is_asking)
    }

    fn end_taking_keys(&mut self, cx: &mut Context<SettingsView>) {
        if self.is_taking_keys() {
            self.end_recording(cx);
        }
    }

    /// A row's recording or question, or Restore Defaults asking.
    pub(super) fn end_shortcuts_edit(&mut self) {
        self.recording = None;
        self.recorded = None;
        self.is_asking_to_restore = false;
    }

    /// The command line changes keys too, under whatever the page is asking.
    fn end_an_edit_of_changed_shortcuts(&mut self, cx: &App) {
        let in_force = shortcuts_in_force(cx);
        if self.shortcuts != in_force {
            self.shortcuts = in_force;
            self.end_shortcuts_edit();
        }
    }

    /// A project removed here or in the sidebar leaves no page to show.
    fn leave_a_removed_project(&mut self, cx: &mut Context<SettingsView>) {
        let SettingsScope::Project(project) = &self.location.scope else {
            return;
        };
        if saved_workspace(cx).is_some_and(|it| it.project(project).is_none()) {
            self.set_scope(SettingsScope::AllProjects, cx);
        }
    }

    pub(super) fn end_recording(&mut self, cx: &mut Context<SettingsView>) {
        self.end_shortcuts_edit();
        self.recording_action = None;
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
        self.field_subscriptions.remove(id);
    }

    /// The field `id` names, made with `text` the first time and spoken as
    /// `label`; each edit is written as typed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn field(
        &mut self,
        id: &str,
        label: String,
        text: impl FnOnce(&App) -> String,
        placeholder: Option<String>,
        shape: FieldShape,
        write: FieldWrite,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        let id = SharedString::from(id.to_owned());
        let placeholder = SharedString::from(placeholder.unwrap_or_default());
        if let Some(field) = self.fields.get(&id) {
            field.update(cx, |field, cx| field.set_placeholder(placeholder, cx));
            return field.clone();
        }
        let colors = SettingsColors::of(is_dark(window));
        let initial = text(cx);
        let field = cx.new(|cx| {
            let field = TextField::new(colors.field_text(), window, cx)
                .with_text(&initial)
                .with_placeholder(placeholder)
                .spoken_as(label);
            match shape {
                FieldShape::OneLine => field,
                FieldShape::OneLineAtRight => field.aligned_right(),
                FieldShape::SeveralLines => {
                    field.multi_line(SCRIPT_FIELD_LINES..=SCRIPT_FIELD_LINES)
                }
            }
        });
        let subscription = cx.subscribe(&field, move |_, _, event: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(text) = event {
                write(text, cx);
            }
        });
        self.field_subscriptions.insert(id.clone(), subscription);
        self.fields.insert(id, field.clone());
        field
    }

    /// A one-line field written on Return or on leaving it, never per
    /// keystroke, then showing what `commit` answers.
    pub(super) fn committed_field(
        &mut self,
        id: &str,
        text: String,
        placeholder: String,
        commit: FieldCommit,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        let id = SharedString::from(id.to_owned());
        if let Some(field) = self.fields.get(&id) {
            return field.clone();
        }
        let colors = SettingsColors::of(is_dark(window));
        let field = cx.new(|cx| {
            TextField::new(colors.field_text(), window, cx)
                .with_text(&text)
                .with_placeholder(placeholder.into())
                .commits_when_left()
        });
        let subscription = cx.subscribe(&field, move |_, field, event: &TextFieldEvent, cx| {
            if let TextFieldEvent::Commit(text) = event {
                let shown = commit(text, cx);
                if shown != *text {
                    field.update(cx, |field, cx| field.set_text(&shown, cx));
                }
            }
        });
        self.field_subscriptions.insert(id.clone(), subscription);
        self.fields.insert(id, field.clone());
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
        labeled(id, label, info.map(SharedString::from), vec![drawn], colors)
    }

    /// A pop-up that lists `items` under it while open.
    #[allow(clippy::too_many_arguments)]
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
            let menu = if items.len() > SCROLLING_MENU_ITEMS {
                scrolling_context_menu(
                    items,
                    colors.menu(),
                    MENU_TEXT_SIZE,
                    SCROLLING_MENU_HEIGHT,
                    dismiss,
                )
            } else {
                context_menu(
                    MenuPlacement::PopUp,
                    items,
                    colors.menu(),
                    MENU_TEXT_SIZE,
                    dismiss,
                )
            };
            div().absolute().top_full().left_0().child(menu)
        });
        let toggled = id.clone();
        pop_up_face(id, label, title, is_enabled, colors)
            .when(is_enabled, |face| {
                face.cursor_pointer()
                    .on_menu_press(cx.listener(move |view, _, _, cx| {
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
                ContextMenuItem::new(
                    label,
                    cx.listener(move |view, _, _, cx| {
                        view.close_menu();
                        write(value.clone(), cx);
                        cx.notify();
                    }),
                )
                .with_check(is_chosen, MARK_SIZE, colors.text)
            })
            .collect()
    }

    /// A row's switch at its right; `is_enabled` greys the switch alone.
    #[allow(clippy::too_many_arguments)]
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
        labeled(
            id,
            label,
            info.map(SharedString::from),
            vec![control],
            colors,
        )
    }

    fn header(&self, colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
        let section = self.location.section;
        let accessory = (section.page() == SettingsPage::Shortcuts)
            .then(|| shortcuts::restore_button(self.is_asking_to_restore, colors, cx));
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
            .border_b(px(HAIRLINE_THICKNESS))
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
            .child(div().flex_1().min_w(px(12.0)))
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
    pub(super) text: Box<dyn FnOnce(&App) -> String>,
    pub(super) placeholder: Option<String>,
    pub(super) write: FieldWrite,
    pub(super) is_monospaced: bool,
    pub(super) is_enabled: bool,
}

impl FieldSpec {
    pub(super) fn new(
        text: impl FnOnce(&App) -> String + 'static,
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
fn section_opened(location: &SettingsLocation, cx: &mut Context<SettingsView>) {
    agent_hooks::page_opened(location.section, cx);
    host_tools::page_opened(location, cx);
    if location.section == SettingsSection::Appearance && fonts::known_fonts(cx).is_none() {
        fonts::find_fonts(cx);
    }
    read_permission_for(location.section, cx);
}

fn read_permission_for(section: SettingsSection, cx: &mut Context<SettingsView>) {
    if section == SettingsSection::Notifications {
        read_permission_again(cx);
    }
}

pub(super) fn menu_of(view: &mut SettingsView) -> &mut Option<SharedString> {
    &mut view.open_menu
}

/// Writes through the store and saves, as every page's controls do.
pub(super) fn write_store(change_store: impl FnOnce(&mut WorkspaceStore), cx: &mut App) {
    change(cx, change_store);
}

/// "Applies to every project", or the project's folder, home as `~`.
fn header_caption(scope: &SettingsScope, cx: &App) -> String {
    match scope {
        SettingsScope::AllProjects => t!("settings-applies-to-all"),
        SettingsScope::Project(id) => {
            let project = saved_workspace(cx).and_then(|it| it.project(id));
            let home = std::env::home_dir().filter(|_| project.is_none_or(|it| it.host.is_none()));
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
        let font = cx.global::<Appearance>().ui_font_family.clone();
        let groups = self.page(colors, window, cx);
        let sidebar = super::sidebar::sidebar(self, colors, cx);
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
            .font_family(font)
            .text_color(colors.text)
            .bg(colors.page)
            .on_action(cx.listener(|view, _: &ShowPreviousSection, _, cx| view.step(-1, cx)))
            .on_action(cx.listener(|view, _: &ShowNextSection, _, cx| view.step(1, cx)))
            .child(
                div()
                    .flex_none()
                    .w(px(SIDEBAR_WIDTH + DIVIDER_THICKNESS))
                    .h_full()
                    .border_r(px(DIVIDER_THICKNESS))
                    .border_color(colors.rule)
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
                    .child(
                        div()
                            .id("settings-page")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(super::form::form(groups)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{Modifiers, TestAppContext};
    use multishell_core::model::settings::{
        NotificationPreference, ProjectAction, ShortcutPlatform,
    };
    use multishell_core::store::StateFile;
    use multishell_daemon::agent_hooks::InstallState;
    use tempfile::TempDir;

    use super::*;
    use crate::appearance::ui_font_family;
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::notifications::NotificationPermission;
    use crate::notifications::permission::fake::FakeDesk;
    use crate::notifications::permission::known_permission;
    use crate::platform::count_title_bar_double_clicks_for_test;
    use crate::theme::default_theme;
    use crate::workspace::tests::double_click;

    fn set_up(store: WorkspaceStore, cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            });
        });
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

    #[test]
    fn show_opens_an_agents_file_as_written_and_copy_puts_it_on_the_clipboard() {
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
        let snippet = "{\n  \"hooks\" : {}\n}";
        view.update(cx, |view, cx| {
            view.agent_hook_files = vec![AgentHookFile {
                agent: "claude".to_owned(),
                file: "/home/me/.claude/settings.json".into(),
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
        cx.simulate_click(copy.center(), Modifiers::none());
        cx.run_until_parked();

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(snippet));
        assert!(cx.debug_bounds("popover-bubble").is_some());
    }

    #[test]
    fn the_notifications_page_reads_the_permission_as_it_opens_and_a_toggle_asks_for_it() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let mut none = store.workspace().notification_preference;
        for state in NotificationPreference::NOTIFIABLE_STATES {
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

    fn click(selector: &'static str, cx: &mut gpui::VisualTestContext) {
        let target = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(target.center(), Modifiers::none());
        cx.run_until_parked();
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
    fn removing_the_project_shown_turns_the_window_to_all_projects() {
        let (_folder, mut cx, location) = project_page(SettingsSection::General, |_, _| {});
        let project = match &location.scope {
            SettingsScope::Project(project) => project.clone(),
            SettingsScope::AllProjects => panic!("a project's page is on a project"),
        };
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.run_until_parked();

        cx.update(|window, cx| {
            change(cx, |store| store.remove_project(&project));
            window.refresh();
        });
        cx.run_until_parked();

        let shown = view.read_with(cx, |view, _| view.location().clone());
        assert_eq!(shown, SettingsLocation::START);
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
            view.read_with(cx, |view, _| view.recording),
            Some(ShortcutCommand::SplitRight)
        );

        cx.simulate_modifiers_change(Modifiers::command_shift());
        cx.run_until_parked();
        let held = view.read_with(cx, |view, _| view.held_modifiers);
        assert_eq!(shortcuts::recorder_text(held, ShortcutPlatform::Mac), "⇧⌘");
        cx.simulate_modifiers_change(Modifiers::none());

        click(ShortcutCommand::SplitDown.word(), cx);
        assert_eq!(
            view.read_with(cx, |view, _| view.recording),
            Some(ShortcutCommand::SplitDown)
        );

        cx.simulate_click(gpui::point(px(400.0), px(20.0)), Modifiers::none());
        assert_eq!(view.read_with(cx, |view, _| view.recording), None);
    }

    fn icon_page(saved: Option<&str>) -> (TempDir, TestAppContext, SettingsLocation) {
        project_page(SettingsSection::General, |store, project| {
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.icon_glyph = saved.map(str::to_owned);
            store.set_project_settings(project, settings);
        })
    }

    fn open_icon_palette(
        cx: &mut TestAppContext,
        location: SettingsLocation,
    ) -> (Entity<SettingsView>, &mut gpui::VisualTestContext) {
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(location, window, cx));
        cx.simulate_resize(gpui::size(px(860.0), px(900.0)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("icon-palette-grid").is_none());
        click("project-icon-field", cx);
        assert!(cx.debug_bounds("icon-palette-grid").is_some());
        (view, cx)
    }

    fn saved_glyph(cx: &mut gpui::VisualTestContext) -> Option<String> {
        cx.update(|_, cx| {
            let project = &saved_workspace(cx).unwrap().projects[0];
            project.settings.icon_glyph.clone()
        })
    }

    #[test]
    fn the_icon_palette_opens_on_the_icon_drawn_and_the_arrows_and_return_pick_from_there() {
        let (_folder, mut cx, location) = icon_page(Some("hammer"));
        let (_view, cx) = open_icon_palette(&mut cx, location);
        let grid = cx.debug_bounds("icon-palette-grid").unwrap();
        let hammer = cx.debug_bounds("icon-palette-hammer").unwrap();
        assert!((hammer.center().y - grid.center().y).abs() < px(1.0));

        cx.simulate_keystrokes("right down");
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
        cx.simulate_keystrokes("enter");

        assert_eq!(saved_glyph(cx).as_deref(), Some("paintbrush.pointed"));
        assert!(cx.debug_bounds("icon-palette-grid").is_none());
    }

    #[test]
    fn escape_a_press_outside_and_one_on_the_field_close_the_icon_palette_with_nothing_picked() {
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
            let (_view, cx) = open_icon_palette(&mut cx, location);
            cx.simulate_keystrokes("right");

            close(cx);
            cx.run_until_parked();

            assert!(cx.debug_bounds("icon-palette-grid").is_none(), "{index}");
            assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"), "{index}");
        }
    }

    #[test]
    fn the_keyboard_goes_back_to_the_settings_sidebar_once_the_icon_palette_closes() {
        let (_folder, mut cx, location) = icon_page(None);
        let (view, cx) = open_icon_palette(&mut cx, location);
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
        let (_view, cx) = open_icon_palette(&mut cx, location);
        assert!(cx.debug_bounds("icon-palette-hammer").is_none());

        click("icon-palette-group-5", cx);

        let grid = cx.debug_bounds("icon-palette-grid").unwrap();
        let header = cx.debug_bounds("icon-palette-header-5").unwrap();
        assert_eq!(header.top(), grid.top());
        click("icon-palette-hammer", cx);
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
    }

    #[test]
    fn the_folder_picked_for_a_project_saves_no_glyph() {
        let (_folder, mut cx, location) = icon_page(Some("folder.fill"));
        let (_view, cx) = open_icon_palette(&mut cx, location);

        click("icon-palette-folder", cx);

        assert_eq!(saved_glyph(cx), None);
    }

    #[test]
    fn a_saved_name_no_build_offers_is_kept_until_another_is_picked() {
        let (_folder, mut cx, location) = icon_page(Some("sparkle.magnifyingglass"));
        let (_view, cx) = open_icon_palette(&mut cx, location);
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
