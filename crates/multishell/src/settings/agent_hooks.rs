//! All Projects > Agents > Agent hooks: a row per agent this machine has or
//! whose hooks are still installed, read from and changed by its daemon.

use gpui::{
    AnyElement, App, Axis, Context, ElementId, Entity, Hsla, ScrollHandle, SharedString, Window,
    div, prelude::*, px,
};
use multishell_daemon::ClientError;
use multishell_daemon::agent_hooks::AgentHookFile;
use multishell_ui::clipboard::copy_text;
use multishell_ui::components::popover::Popover;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::scroll_bar::{scroll_bar, under_scroll_bar};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{glyph_button, glyph_slot, path_text};
use multishell_ui::components::settings_style::form::{
    CONTROL_SPACING, FormRow, ROW_SPACING, ROW_TEXT_SIZE, label_with_info,
};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::system_button::{
    SystemButtonSize, SystemButtonStyle, system_button,
};
use multishell_ui::components::text_field::{TextField, kept_selectable_text};
use multishell_ui::fonts::code_font;
use multishell_ui::icons::Icon;
use multishell_ui::theme::base_theme;

use super::agent_hook_rows::{self, AgentHooksRow, HookAction, failure_alert};
use super::command_line_tool::{command_line_tool, read_command_line_tool};
use super::location::SettingsSection;
use super::page_rows::titled;
use super::window::SettingsView;
use crate::account_folders::home_directory;
use crate::agent_launch::known_agents;
use crate::app::log_error;
use crate::dialogs::alerts::{alert_where_asked, show_alert};
use crate::hosts::Hosts;
use crate::settings::light_or_dark::is_dark;
use crate::words::t;

/// The popover is 420 pt wide with its padding.
const SNIPPET_WIDTH: f32 = 396.0;
const SNIPPET_PADDING: f32 = 12.0;
const SNIPPET_SPACING: f32 = 8.0;
const SNIPPET_HEIGHT: f32 = 240.0;
const SNIPPET_TEXT_SIZE: f32 = 10.0;
const SNIPPET_LINE_HEIGHT: f32 = 13.0;

/// Reads the files afresh as the page opens, as an agent may have been
/// installed or a file edited since.
pub(super) fn page_opened(
    view: &mut SettingsView,
    section: SettingsSection,
    cx: &mut Context<SettingsView>,
) {
    if section != SettingsSection::AgentHooks {
        return;
    }
    read_command_line_tool(cx);
    read_hook_files(view, cx);
}

fn read_hook_files(view: &mut SettingsView, cx: &mut Context<SettingsView>) {
    match Hosts::client(None, cx) {
        Some(client) => show_hook_files(view, client.read_agent_hooks(), cx),
        None => view.agent_hooks_read = None,
    }
}

fn show_hook_files(
    view: &mut SettingsView,
    reading: impl Future<Output = Result<Vec<AgentHookFile>, ClientError>> + 'static,
    cx: &mut Context<SettingsView>,
) {
    view.agent_hooks_read = Some(cx.spawn(async move |view, cx| {
        let files = match reading.await {
            Ok(files) => files,
            Err(error) => {
                log_error("reading the agents' hook files", &error);
                return;
            }
        };
        let _closed = view.update(cx, |view, cx| {
            view.agent_hook_files = files;
            cx.notify();
        });
    }));
}

fn change(
    agent: &'static str,
    action: HookAction,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) {
    let Some(client) = Hosts::client(None, cx) else {
        let words = failure_alert(&ClientError::Disconnected, None);
        drop(show_alert(&words, window, cx));
        return;
    };
    let changing = client.change_agent_hooks(agent.to_owned(), action.change());
    follow_change(changing, window, cx);
}

/// The files are read again rather than taken from the answer, which two changes
/// at once may give in either order, each without the other.
fn follow_change(
    changing: impl Future<Output = Result<Vec<AgentHookFile>, ClientError>> + 'static,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) {
    cx.spawn_in(window, async move |view, cx| {
        if let Err(error) = changing.await {
            log_error("changing an agent's hooks", &error);
            let words = failure_alert(&error, home_directory().as_deref());
            alert_where_asked(cx.window_handle(), &words, cx);
        }
        let _closed = view.update(cx, read_hook_files);
    })
    .detach();
}

pub(super) fn groups(
    view: &SettingsView,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let agents_on_path = known_agents(None, cx)
        .map(|it| it.installed.clone())
        .unwrap_or_default();
    let rows = agent_hook_rows::rows(
        &agents_on_path,
        &view.agent_hook_files,
        home_directory().as_deref(),
    );
    let mut groups = Vec::new();
    if !rows.is_empty() {
        let hook_rows = rows
            .iter()
            .map(|row| hook_row(row, colors, window, cx))
            .collect();
        groups.push(titled(t!("agents-hooks-section"), hook_rows, colors));
    }
    groups.push(command_line_tool(view.command_line_tool, colors, cx));
    groups
}

/// Not a `labelled_row`, whose controls stop at a field's width: the status
/// takes all the room the buttons leave.
fn hook_row(
    row: &AgentHooksRow,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> FormRow {
    let show = show_button(row, colors, window, cx);
    let slots = row.action_slots().into_iter().map(|slot| match slot {
        Some(action) => action_button(row, action, colors, cx),
        None => glyph_slot(),
    });
    FormRow::Row(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ROW_SPACING))
            .child(label_with_info(
                row.id,
                row.name.clone().into(),
                Some(row.info.clone().into()),
                colors,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(CONTROL_SPACING))
                    .child(
                        read_text("status", row.status_label())
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .text_right()
                            .text_size(px(ROW_TEXT_SIZE))
                            .text_color(colors.secondary_text),
                    )
                    .children(slots)
                    .child(show),
            )
            .into_any_element(),
    )
}

/// A popover, not the page, where the file shown inline adds 166 pt a row.
fn show_button(
    row: &AgentHooksRow,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let agent = row.id;
    let trigger = glyph_button(
        SharedString::from(format!("agent-hooks-show-{agent}")),
        Icon::DocumentMagnifyingGlass,
        t!("agents-show-help", contents = row.contents_label.as_str()),
        colors,
    )
    .debug_selector(move || format!("agent-hooks-show-{agent}"));
    Popover::new(
        format!("agent-hooks-show-{agent}-popover"),
        trigger,
        snippet_card(row, colors, window, cx),
        colors.popover(),
    )
    .sized(SNIPPET_WIDTH, SNIPPET_PADDING)
    .into_any_element()
}

/// Where the file goes, Copy, and the lines themselves, scrolled.
fn snippet_card(
    row: &AgentHooksRow,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = SharedString::from(format!("agent-hooks-text-{} {}", row.id, row.snippet));
    let lines = kept_selectable_text(key, &row.snippet, colors.field_text(), window, cx);
    let (agent, snippet) = (row.id, row.snippet.clone());
    let theme = base_theme(is_dark(window));
    let copy = system_button(
        format!("agent-hooks-copy-{agent}"),
        t!("action-copy"),
        None,
        SystemButtonSize::Small,
        SystemButtonStyle::Plain,
        theme,
        window,
    )
    .on_click(move |_, _, cx| copy_text(snippet.clone(), cx));
    div()
        .flex()
        .flex_col()
        .gap(px(SNIPPET_SPACING))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(SNIPPET_SPACING))
                .child(
                    div()
                        .debug_selector(|| "agent-hooks-path".to_owned())
                        .flex()
                        .min_w_0()
                        .child(path_text(row.display_path.clone().into(), colors)),
                )
                .child(spacer(SNIPPET_SPACING))
                .child(copy),
        )
        .child(SnippetLines {
            agent,
            lines,
            bar_color: colors.secondary_text,
        })
        .into_any_element()
}

/// Drawn only while its popover is open, so each opening starts at the top.
#[derive(IntoElement)]
struct SnippetLines {
    agent: &'static str,
    lines: Entity<TextField>,
    bar_color: Hsla,
}

impl RenderOnce for SnippetLines {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let agent = self.agent;
        let id = SharedString::from(format!("agent-hooks-snippet-{agent}"));
        let scroll = window.use_keyed_state((ElementId::from(id.clone()), "scroll"), cx, |_, _| {
            ScrollHandle::new()
        });
        let scroll = scroll.read(cx).clone();
        let bar = scroll_bar(
            "agent-hooks-snippet-scroll-bar",
            Axis::Vertical,
            scroll.clone(),
            self.bar_color,
            window,
            cx,
        );
        let text = div()
            .id(id)
            .debug_selector(move || format!("agent-hooks-snippet-{agent}"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .font(code_font())
            .text_size(px(SNIPPET_TEXT_SIZE))
            .line_height(px(SNIPPET_LINE_HEIGHT))
            .child(self.lines);
        div()
            .h(px(SNIPPET_HEIGHT))
            .flex()
            .flex_col()
            .child(under_scroll_bar(text, Some(bar)))
    }
}

fn action_button(
    row: &AgentHooksRow,
    action: HookAction,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let path = row.display_path.as_str();
    let (word, icon, help) = match action {
        HookAction::Update => (
            "update",
            Icon::ArrowUpCircle,
            t!("agents-update-help", path = path),
        ),
        HookAction::Remove => (
            "remove",
            Icon::MinusCircle,
            t!("agents-remove-help", path = path),
        ),
        HookAction::Add => ("add", Icon::PlusCircle, t!("agents-add-help", path = path)),
    };
    let agent = row.id;
    glyph_button(
        SharedString::from(format!("agent-hooks-{word}-{agent}")),
        icon,
        help,
        colors,
    )
    .on_click(cx.listener(move |_, _, window, cx| change(agent, action, window, cx)))
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use multishell_daemon::agent_hooks::InstallState;
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};

    use super::*;
    use crate::settings::location::SettingsLocation;
    use crate::settings::test_support::{open, set_up};
    use crate::test_support::drawn_elements::click;
    use crate::workspace::tests::double_click;
    use crate::workspace_state::empty_store_for_test;

    const SNIPPET_BAR: &str = "agent-hooks-snippet-scroll-bar";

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
        let (_folder, store) = empty_store_for_test();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let (view, cx) = open(&mut cx, SettingsLocation::START);
        let begin_read = |cx: &mut VisualTestContext| {
            let (answer, answered) = tokio::sync::oneshot::channel();
            view.update(cx, |view, cx| {
                show_hook_files(view, async move { answered.await.unwrap() }, cx);
            });
            answer
        };
        let shown = |cx: &mut VisualTestContext| {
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
            follow_change(async move { Ok(changed) }, window, cx);
        });
        cx.run_until_parked();
        let _dropped = before_the_change.send(Ok(vec![hook_file(InstallState::Stale)]));
        cx.run_until_parked();
        assert_ne!(shown(cx), [InstallState::Stale]);
    }

    #[test]
    fn show_opens_an_agents_file_as_written_and_copy_puts_it_on_the_clipboard() {
        let (_folder, store) = empty_store_for_test();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        cx.update(|cx| {
            crate::key_bindings::bind_text_field_for_test(cx);
        });
        let location = SettingsLocation::all_projects(SettingsSection::AgentHooks);
        let (view, cx) = open(&mut cx, location);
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
        let (_folder, store) = empty_store_for_test();
        let mut cx = TestAppContext::single();
        set_up(store, &mut cx);
        let location = SettingsLocation::all_projects(SettingsSection::AgentHooks);
        let (view, cx) = open(&mut cx, location);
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
        let thumb_top = |cx: &mut VisualTestContext| {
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

    fn prompts_over_a_failed_hook_change(closes_settings_first: bool) -> bool {
        let (_folder, store) = empty_store_for_test();
        let (mut cx, _workspace) = crate::workspace::tests::window_over(store);
        let settings =
            cx.add_window(|window, cx| SettingsView::new(SettingsLocation::START, window, cx));
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        let (answer, answered) = tokio::sync::oneshot::channel::<()>();
        settings
            .update(&mut cx, |_, window, cx| {
                let failing = async move {
                    let _ = answered.await;
                    Err(ClientError::Disconnected)
                };
                follow_change(failing, window, cx);
            })
            .unwrap();
        if closes_settings_first {
            settings
                .update(&mut cx, |_, window, _| window.remove_window())
                .unwrap();
        }
        cx.run_until_parked();
        answer.send(()).unwrap();
        cx.run_until_parked();
        cx.has_pending_prompt()
    }

    #[test]
    fn a_hook_change_failing_with_settings_open_is_told() {
        assert!(prompts_over_a_failed_hook_change(false));
    }

    #[test]
    fn a_hook_change_failing_once_settings_has_closed_is_told_in_the_main_window() {
        assert!(prompts_over_a_failed_hook_change(true));
    }
}
