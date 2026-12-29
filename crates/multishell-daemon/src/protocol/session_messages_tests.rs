use std::time::Duration;

use multishell_core::shared::terminal::{ColorReports, SessionColors, TerminalRules, TerminalSize};
use multishell_subprocess::program_exit::ProgramExit;
use uuid::Uuid;

use super::messages::{
    ClipboardRequest, Event, FoundSession, ReplyBody, RequestFailure, RequestId, SessionId,
};
use super::requests::{Attach, FindSession, Instruction, RequestBody, RequestMessage};
use super::session_summary::{
    ActionRun, SessionState, SessionSummary, StateDetail, StateNews, WorkerSummary,
};
use super::{Frame, Hello};

/// What version 1 of the session protocol puts on the wire, a frame a line.
const AS_VERSION_1_WRITES_THEM: &str = include_str!("session_messages_v1.txt");

const SESSION: SessionId = SessionId(3);

fn asked(body: impl Into<RequestBody>) -> Frame {
    Frame::Request(RequestMessage {
        id: RequestId(7),
        body: body.into(),
    })
}

fn answered(result: Result<ReplyBody, RequestFailure>) -> Frame {
    Frame::reply(RequestId(7), result)
}

fn size() -> TerminalSize {
    TerminalSize {
        columns: 80,
        rows: 24,
        cell_width: 8,
        cell_height: 17,
    }
}

fn summary() -> SessionSummary {
    SessionSummary {
        title: Some("~/src".to_owned()),
        directory: Some("/home/me/src".into()),
        state: Some(SessionState::Failed),
        detail: StateDetail {
            age: Some(Duration::from_millis(1500)),
            message: Some("Tests failed".to_owned()),
            asks_question: false,
            workers: vec![WorkerSummary {
                id: "a1".to_owned(),
                kind: Some("Explore".to_owned()),
                name: Some("reader".to_owned()),
                description: Some("Read the parser".to_owned()),
                parent: Some("a0".to_owned()),
                age: Some(Duration::from_secs(3)),
                occurrences: 1,
                is_shell: false,
                has_failed: false,
            }],
        },
        agent: Some("claude".to_owned()),
        is_agent_working: false,
        conversation: Some("c-1".to_owned()),
        action_run: Some(ActionRun::Running {
            age: Duration::from_secs(90),
        }),
    }
}

fn state(state: SessionState) -> Frame {
    Frame::Event(Event::SessionNews {
        session: SESSION,
        news: StateNews {
            state,
            message: Some("Done".to_owned()),
            duration: Some(Duration::from_secs(4)),
            is_silent: false,
            asks_question: true,
        },
    })
}

fn session_messages() -> Vec<Frame> {
    let pane = Uuid::from_u128(9);
    vec![
        Frame::Hello(Hello {
            protocol: 1,
            session_protocol: 1,
            is_from_a_daemon: true,
            version: "0.0.0".to_owned(),
            home: None,
        }),
        asked(FindSession::RunningIn(pane)),
        asked(FindSession::Named(SESSION)),
        answered(Ok(ReplyBody::SessionFound(Some(FoundSession {
            session: SESSION,
            pane,
        })))),
        answered(Ok(ReplyBody::SessionFound(None))),
        asked(Attach { session: SESSION }),
        answered(Ok(ReplyBody::Attached(size()))),
        answered(Ok(ReplyBody::Done)),
        answered(Err(RequestFailure::NoSuchSession(SESSION))),
        answered(Err(RequestFailure::ShuttingDown)),
        asked(Instruction::ClosePane { pane }),
        asked(Instruction::CloseSession { session: SESSION }),
        asked(Instruction::Resize {
            session: SESSION,
            size: size(),
        }),
        asked(Instruction::SetSeen {
            session: SESSION,
            is_seen: true,
        }),
        asked(Instruction::SetVisible {
            session: SESSION,
            is_visible: true,
        }),
        asked(Instruction::SetColors {
            session: SESSION,
            colors: SessionColors {
                is_dark: true,
                foreground: [255, 255, 255],
                background: [1, 2, 3],
                cursor: [4, 5, 6],
                palette: vec![[7, 8, 9]],
            },
        }),
        asked(Instruction::SetRules {
            session: SESSION,
            rules: TerminalRules {
                image_storage_limit: 5,
                reads_named_images: true,
                joins_graphemes: false,
                color_reports: ColorReports::EightBit,
                scrollback_bytes: 1000,
                scrollback_lines: Some(9),
                compresses_scrollback: false,
                reports_title: true,
                enquiry_answer: "here".to_owned(),
                clipboard_write_limit: 4,
                takes_clipboard_writes: false,
            },
        }),
        asked(Instruction::ClearState { session: SESSION }),
        asked(Instruction::ClearScreen { session: SESSION }),
        asked(Instruction::ResetScreen { session: SESSION }),
        Frame::Input {
            session: SESSION,
            bytes: b"typed".to_vec(),
        },
        Frame::Output {
            session: SESSION,
            bytes: b"printed".to_vec(),
        },
        Frame::Snapshot {
            session: SESSION,
            bytes: b"screen".to_vec(),
        },
        Frame::Event(Event::SessionChanged {
            session: SESSION,
            summary: summary(),
        }),
        state(SessionState::Running),
        state(SessionState::Waiting),
        state(SessionState::Done),
        Frame::Event(Event::SessionExited {
            session: SESSION,
            exit: Some(ProgramExit::Signal(1)),
        }),
        Frame::Event(Event::SessionExited {
            session: SESSION,
            exit: Some(ProgramExit::Code(2)),
        }),
        Frame::Event(Event::AgentDirectoryMoved {
            session: SESSION,
            directory: Some("/home/me/src/app".into()),
        }),
        Frame::Event(Event::ClipboardRequested {
            session: SESSION,
            request: ClipboardRequest {
                reads_contents: true,
                lists_types: false,
            },
        }),
        Frame::Event(Event::PasswordPrompt {
            session: SESSION,
            is_up: true,
        }),
        Frame::Ping,
        Frame::Pong,
    ]
}

/// Its kind, then its body with the raw bytes of a session's own escaped.
fn as_a_line(frame: &Frame) -> String {
    let frame = frame.encode().unwrap();
    let (header, body) = frame.split_at(5);
    let body = body.escape_ascii().to_string().replace("\\\"", "\"");
    format!("{} {body}\n", header[4])
}

#[test]
fn a_change_to_what_builds_say_of_a_session_comes_with_a_new_session_protocol() {
    let written: String = session_messages().iter().map(as_a_line).collect();

    assert_eq!(Hello::ours().session_protocol, 1, "pin the new version's");
    if let Some((now, before)) = written
        .lines()
        .zip(AS_VERSION_1_WRITES_THEM.lines())
        .find(|(now, before)| now != before)
    {
        panic!("written now as\n{now}\nand by version 1 as\n{before}");
    }
    assert_eq!(written, AS_VERSION_1_WRITES_THEM);
}
