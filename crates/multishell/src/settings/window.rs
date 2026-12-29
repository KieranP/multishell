//! The Settings window's root: the sidebar beside the page for where it points.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Axis, Context, Entity, FocusHandle, Focusable, FontWeight, KeystrokeEvent,
    ScrollHandle, SharedString, Subscription, Task, Window, actions, div, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{
    KeyCombination, ShortcutCommand, ShortcutModifiers, ShortcutOverrides, UnavailableKeys,
};
use multishell_daemon::agent_hooks::AgentHookFile;
use multishell_platform::command_line_tool::ToolLinkState;
use multishell_ui::clipboard;
use multishell_ui::components::activating_click::keeps_activating_clicks;
use multishell_ui::components::context_menu::has_open_menu;
use multishell_ui::components::revealing_rows::revealing_the_focused;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::scroll_bar::{scroll_bar, under_scroll_bar};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::form::{RULE_THICKNESS, SMALL_TEXT_SIZE, form};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::tab_stepping;
use multishell_ui::components::text_field::{TextField, TextFieldEvent};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::fonts::platform_ui_font_family;
use multishell_ui::key_binding::is_escape_alone;
use multishell_ui::keyboard_layout::pressed_key;
use uuid::Uuid;

use super::action_drag::{ActionDrag, ActionRowSlides};
use super::action_keys::ActionKeysRecording;
use super::labels::{page_title, part_title, section_title};
use super::light_or_dark::is_dark;
use super::location::{SettingsLocation, SettingsPage, SettingsScope, SettingsSection};
use super::page_field::PageField;
use super::project_icon::OpenIconPicker;
use super::sidebar::SIDEBAR_WIDTH;
use super::{
    action_keys, agent_hooks, app_pages, fonts, host_tools, project_pages, shortcuts,
    shortcuts_page,
};
use crate::abbreviated_path::{abbreviated_path, local_home_for};
use crate::account_folders::home_directory;
use crate::menus::{held_modifiers, shortcuts_in_force};
use crate::notifications::permission::read_permission_again;
use crate::spare_buffers::SpareBuffers;
use crate::words::t;
use crate::workspace::settings_came_or_left;
use crate::workspace_state::{listed_project, saved_workspace};

actions!(settings_window, [ShowPreviousSection, ShowNextSection]);

pub(super) const KEY_CONTEXT: &str = "SettingsWindow";

pub(super) const SIDEBAR_KEY_CONTEXT: &str = "SettingsSidebar";
/// Between the sidebar and the page.
const DIVIDER_THICKNESS: f32 = 1.0;
const HEADER_HEIGHT: f32 = 50.0;
const HEADER_SIDE_INSET: f32 = 18.0;
const HEADER_ACCESSORY_SELECTOR: &str = "settings-header-accessory";
const HEADER_TITLE_SIZE: f32 = 15.0;
const HEADER_GAP: f32 = 6.0;
const HEADER_CAPTION_CLEARANCE: f32 = 12.0;

/// The one edit of keys under way: starting another ends it.
pub(super) enum KeysEdit {
    /// A Shortcuts row records, or asks about what `met` says its keys ran into.
    Recording {
        command: ShortcutCommand,
        met: Option<UnavailableKeys>,
    },
    RecordingAction(ActionKeysRecording),
    AskingToRestore,
}

impl KeysEdit {
    /// A question about taken keys waits for its answer, so a click or a key
    /// elsewhere passes it by.
    pub(super) fn is_taking_keys(&self) -> bool {
        match self {
            KeysEdit::Recording { met, .. } => !matches!(met, Some(UnavailableKeys::HeldBy { .. })),
            KeysEdit::RecordingAction(_) => true,
            KeysEdit::AskingToRestore => false,
        }
    }
}

pub(super) struct SettingsView {
    spare_buffers: SpareBuffers,
    location: SettingsLocation,
    search: Entity<TextField>,
    font_family: SharedString,
    /// The pop-up whose list is open, by its id.
    open_menu: Option<SharedString>,
    /// The page's fields by id, made as it first draws, gone when it changes.
    pub(super) fields: HashMap<SharedString, PageField>,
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
            if *event == TextFieldEvent::Cancel {
                view.search.update(cx, |field, cx| field.clear(cx));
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
                let _closed = view.update(cx, SettingsView::end_taking_keys);
                return;
            }
            if is_escape_alone(&event.keystroke) && cx.stop_active_drag(window) {
                cx.stop_propagation();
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
            spare_buffers: SpareBuffers::default(),
            location,
            search,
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

    pub(super) fn location(&self) -> &SettingsLocation {
        &self.location
    }

    pub(super) fn search_text<'a>(&self, cx: &'a App) -> &'a str {
        self.search.read(cx).text()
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
        self.search.update(cx, |field, cx| field.clear(cx));
    }

    fn step(&mut self, offset: isize, cx: &mut Context<SettingsView>) {
        let pages = super::sidebar::shown_pages(self, cx);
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

    fn is_taking_keys(&self) -> bool {
        self.keys_edit
            .as_ref()
            .is_some_and(KeysEdit::is_taking_keys)
    }

    fn end_taking_keys(&mut self, cx: &mut Context<SettingsView>) {
        if self.is_taking_keys() {
            self.end_keys_edit(cx);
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

    pub(super) fn end_keys_edit(&mut self, cx: &mut Context<SettingsView>) {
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
        self.end_keys_edit(cx);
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

/// "Applies to every project", or the project's folder, home as `~`.
fn header_caption(scope: &SettingsScope, cx: &App) -> String {
    match scope {
        SettingsScope::AllProjects => t!("settings-applies-to-all"),
        SettingsScope::Project(id) => {
            let project = listed_project(id, cx);
            let home = home_directory();
            let home = home.as_deref();
            abbreviated_path(id, project.map_or(home, |it| local_home_for(it, home)))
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
        self.spare_buffers.note_draw(window, cx);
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
            .map(tab_stepping::stepping_on_tab)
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
    use multishell_core::model::settings::{NotifiableState, ShortcutPlatform};

    use multishell_platform::{NotificationPermission, count_title_bar_double_clicks_for_test};
    use multishell_ui::appearance::Appearance;
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
    use multishell_ui::components::text_field::TEXT_FIELD_SCROLL_BAR;

    use super::*;
    use crate::notifications::permission::fake::FakeDesk;
    use crate::notifications::permission::known_permission;
    use crate::settings::test_support::{actions_page_over, open, project_page, set_up};
    use crate::test_support::drawn_elements::{bounds_of, click};
    use crate::test_support::two_families::{TwoFamilies, WIDE_FAMILY, WIDE_FONT};

    use crate::workspace::tests::double_click;
    use crate::workspace_state::change;

    const PAGE_BAR: &str = "settings-page-scroll-bar";

    #[test]
    fn the_window_keeps_the_systems_font_whatever_the_ui_font_chosen() {
        let (_folder, store) = crate::workspace_state::empty_store_for_test();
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
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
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
    fn a_settings_page_taller_than_its_window_has_a_scroll_bar_that_scrolls_it() {
        let names: Vec<String> = (0..60).map(|number| format!("Action {number}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_folder, mut cx, location) = actions_page_over(&names);
        let (view, cx) = open(&mut cx, location);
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
        let (view, cx) = open(&mut cx, location);
        assert!(!is_thumb_drawn_for_test(TEXT_FIELD_SCROLL_BAR, cx));

        view.update(cx, |view, cx| {
            for field in view.fields.values() {
                field
                    .field
                    .update(cx, |field, cx| field.set_text(&"true\n".repeat(40), cx));
            }
        });
        cx.run_until_parked();

        assert!(is_thumb_drawn_for_test(TEXT_FIELD_SCROLL_BAR, cx));
    }

    #[test]
    fn the_scope_menu_of_many_projects_scrolls_inside_the_window() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        for number in 0..60 {
            store.add_project(Path::new(&format!("/repos/demo-{number}")), None);
        }
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let (_view, cx) = open(&mut cx, SettingsLocation::START);

        let scope = cx.debug_bounds("settings-scope").unwrap();
        cx.simulate_click(scope.center(), Modifiers::none());
        cx.run_until_parked();

        let menu = cx.debug_bounds("context-menu").unwrap();
        let window = cx.update(|window, _| window.viewport_size());
        assert!(menu.bottom() < window.height, "{menu:?} {window:?}");
    }

    #[test]
    fn the_notifications_page_reads_the_permission_as_it_opens_and_a_toggle_asks_for_it() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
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
        let location = SettingsLocation::all_projects(SettingsSection::Notifications);
        let (_view, cx) = open(&mut cx, location);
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

    #[test]
    fn a_global_value_opens_the_all_projects_page_that_sets_it() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let (view, cx) = open(&mut cx, location);

        click("project-send-conflicts-open-global", cx);

        let shown = view.read_with(cx, |view, _| view.location().clone());
        assert_eq!(
            shown,
            SettingsLocation::all_projects(SettingsSection::WorktreesExisting)
        );
    }

    #[test]
    fn a_default_branch_no_page_sets_is_no_link() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let (_view, cx) = open(&mut cx, location);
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
        let (view, cx) = open(&mut cx, location);
        cx.update(|window, cx| {
            let search = view.read(cx).search_field().focus_handle(cx);
            window.focus(&search, cx);
        });
        cx.simulate_input("terminal");
        assert_eq!(view.read_with(cx, |view, cx| view.search_text(cx).len()), 8);

        cx.update(|window, cx| {
            change(cx, |store| store.remove_project(&project));
            window.refresh();
        });
        cx.run_until_parked();

        let shown = view.read_with(cx, |view, _| view.location().clone());
        assert_eq!(shown, SettingsLocation::START);
        assert_eq!(view.read_with(cx, |view, cx| view.search_text(cx).len()), 0);
    }

    #[test]
    fn a_custom_agents_flags_are_not_offered_as_its_command_holds_them() {
        for (agent, has_flags) in [("claude", true), ("custom", false)] {
            let (_folder, mut cx, location) = project_page(SettingsSection::Agents, |store, _| {
                store.set_preferred_agent(Some(agent));
            });
            let (_view, cx) = open(&mut cx, location);
            assert_eq!(
                cx.debug_bounds("project-flags").is_some(),
                has_flags,
                "{agent}"
            );
        }
    }

    #[test]
    fn a_recording_row_shows_the_modifiers_held_and_a_click_on_another_moves_to_it() {
        let (_folder, store) = crate::workspace_state::empty_store_for_test();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation::all_projects(SettingsSection::ShortcutsTerminal);
        let (view, cx) = open(&mut cx, location);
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

    #[test]
    fn the_pointer_entering_a_same_button_draws_override_in_its_place() {
        let (_folder, mut cx, location) = actions_page_over(&["Serve"]);
        let (_view, cx) = open(&mut cx, location);
        let row =
            cx.update(|_, cx| saved_workspace(cx).unwrap().projects[0].settings.actions[0].row);
        let selector = format!("action-keys-{row}");
        let same = bounds_of(&selector, cx).unwrap();

        cx.simulate_mouse_move(same.center(), None, Modifiers::none());
        cx.run_until_parked();

        let hovered = bounds_of(&selector, cx).unwrap();
        assert!(hovered.size.width > same.size.width);
    }

    #[test]
    fn a_double_click_on_the_page_header_acts_as_one_on_a_title_bar_and_on_its_button_does_not() {
        let (_folder, store) = crate::workspace_state::empty_store_for_test();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation::all_projects(
            SettingsPage::Shortcuts.sections(&SettingsScope::AllProjects)[0],
        );
        let (_view, cx) = open(&mut cx, location);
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
