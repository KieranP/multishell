//! Mouse buttons past forward, which a Mac's event monitor hears, to the pane under the pointer.

use gpui::App;
use multishell_platform::hear_unheard_input;
use multishell_terminal::pointer_routing::extra_program_button;

use crate::workspace::workspace_window;

pub(crate) fn follow_extra_mouse_buttons(cx: &mut App) {
    let Some(mut buttons) = hear_unheard_input(cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        while let Some(heard) = buttons.recv().await {
            let Some(button) = extra_program_button(heard.number) else {
                continue;
            };
            let Some(workspace) = cx.update(|cx| workspace_window(cx)) else {
                continue;
            };
            let _closed = workspace.update(cx, |workspace, window, cx| {
                let panes = workspace.panes().clone();
                panes.update(cx, |panes, cx| {
                    panes.extra_mouse_button(button, heard.is_down, window, cx);
                });
            });
        }
    })
    .detach();
}
