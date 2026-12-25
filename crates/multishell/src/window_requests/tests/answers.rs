use std::time::Duration;

use gpui::AnyWindowHandle;
use multishell_daemon::helper_socket::request;
use multishell_daemon::{DaemonSetup, connect_in_process};
use multishell_test_support::scratch::ScratchSocket;

use super::*;
use crate::settings;

const HELPER_PATIENCE: Duration = Duration::from_secs(5);

/// What the helper reads where `closing` goes in the turn its request is taken up in, before
/// that window has drawn; `None` where nobody answered it.
fn answer_as_a_window_closes(
    asked: &ControlRequest,
    closing: impl FnOnce(&mut App) -> AnyWindowHandle,
    cx: &gpui::TestAppContext,
) -> Option<ControlReply> {
    cx.executor().allow_parking();
    let socket = ScratchSocket::new("closing");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        ..DaemonSetup::default()
    };
    let (client, mut requests) = runtime.block_on(async {
        let client = connect_in_process(setup).await.unwrap();
        let requests = client.answer_window_requests().await.unwrap();
        (client, requests)
    });
    let line = asked.encoded_line().unwrap();
    let path = socket.path().to_owned();
    let helper = std::thread::spawn(move || request(&line, &path, Some(HELPER_PATIENCE)));
    let forwarded = runtime.block_on(requests.recv()).unwrap();

    cx.update(|cx| {
        let closing = closing(cx);
        answer(forwarded, client.clone(), None, cx);
        closing
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
    });
    cx.run_until_parked();

    ControlReply::parse(&helper.join().unwrap().ok()?)
}

#[test]
fn a_screenshot_whose_window_closes_before_it_draws_is_refused_and_not_left_unanswered() {
    let opened = a_pane_in_each_worktree();
    let asked = ControlRequest::Screenshot { pane: None };

    let answered = answer_as_a_window_closes(&asked, |_| opened.window.into(), &opened.cx);

    assert_eq!(answered, Some(no_window()));
}

#[test]
fn a_settings_screenshot_whose_window_closes_first_is_refused_as_one_with_none_open_is() {
    let opened = a_pane_in_each_worktree();
    opened.cx.update(|cx| settings::show(None, cx));
    opened.cx.run_until_parked();
    let asked = ControlRequest::SettingsScreenshot {};

    let answered = answer_as_a_window_closes(
        &asked,
        |cx| settings::window_handle(cx).unwrap(),
        &opened.cx,
    );

    let refused = ControlReply::refused(ControlRefusal::ScreenshotFailed {});
    assert_eq!(answered, Some(refused));
}
