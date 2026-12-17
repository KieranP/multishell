use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::handshake::Hello;
use super::messages::{Event, ReplyMessage, RequestMessage, SessionId};

/// A body's length, then its kind, then the body.
const HEADER_LENGTH: usize = 5;
const SESSION_TAG_LENGTH: usize = 8;
/// Far past any one read of a pty or a control message; a length beyond it is
/// a stream gone out of step, not a frame. A longer body goes in parts.
const MAX_BODY_LENGTH: usize = 16 * 1024 * 1024;
/// A body joined from parts, such as a large window's screenshot, past this
/// is refused rather than held.
const MAX_JOINED_LENGTH: usize = 256 * 1024 * 1024;

/// The kind byte on the wire. Numbers are never reused, so an old peer reads a
/// kind it does not know as an error rather than as something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum FrameKind {
    Hello = 1,
    Request = 2,
    Reply = 3,
    Event = 4,
    Input = 5,
    Output = 6,
    Snapshot = 7,
    /// A leading piece of a body past `MAX_BODY_LENGTH`; the pieces join the
    /// next frame of another kind, which carries the rest.
    Part = 8,
}

impl FrameKind {
    fn from_byte(byte: u8) -> Option<FrameKind> {
        [
            FrameKind::Hello,
            FrameKind::Request,
            FrameKind::Reply,
            FrameKind::Event,
            FrameKind::Input,
            FrameKind::Output,
            FrameKind::Snapshot,
            FrameKind::Part,
        ]
        .into_iter()
        .find(|kind| *kind as u8 == byte)
    }
}

/// One message. Control bodies are JSON; a session's bytes travel raw behind
/// the session's id, so a pty's output is never re-encoded.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Frame {
    Hello(Hello),
    Request(RequestMessage),
    Reply(ReplyMessage),
    Event(Event),
    /// Keys and pastes for a session, from the app.
    Input {
        session: SessionId,
        bytes: Vec<u8>,
    },
    /// What a session's program wrote, as it wrote it.
    Output {
        session: SessionId,
        bytes: Vec<u8>,
    },
    /// A session's whole terminal, as `terminal_snapshot` has it, sent once on
    /// attach. Empty where it could not be taken or sent.
    Snapshot {
        session: SessionId,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("reading or writing the stream: {0}")]
    Io(#[from] io::Error),
    #[error("the stream ended inside a frame")]
    Truncated,
    #[error("a frame of {length} bytes is past the limit for one frame or its joined parts")]
    TooLong { length: usize },
    #[error("frame kind {0} is not one this build knows")]
    UnknownKind(u8),
    #[error("a {kind:?} frame's JSON would not read: {source}")]
    BadJson {
        kind: &'static str,
        source: serde_json::Error,
    },
    #[error("a session's frame is shorter than its session id")]
    MissingSessionTag,
    #[error("a message would not encode as JSON: {0}")]
    Unencodable(serde_json::Error),
}

impl Frame {
    fn kind(&self) -> FrameKind {
        match self {
            Frame::Hello(_) => FrameKind::Hello,
            Frame::Request(_) => FrameKind::Request,
            Frame::Reply(_) => FrameKind::Reply,
            Frame::Event(_) => FrameKind::Event,
            Frame::Input { .. } => FrameKind::Input,
            Frame::Output { .. } => FrameKind::Output,
            Frame::Snapshot { .. } => FrameKind::Snapshot,
        }
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let body = match self {
            Frame::Hello(hello) => json(hello)?,
            Frame::Request(request) => json(request)?,
            Frame::Reply(reply) => json(reply)?,
            Frame::Event(event) => json(event)?,
            Frame::Input { session, bytes }
            | Frame::Output { session, bytes }
            | Frame::Snapshot { session, bytes } => {
                let mut body = Vec::with_capacity(SESSION_TAG_LENGTH + bytes.len());
                body.extend_from_slice(&session.0.to_be_bytes());
                body.extend_from_slice(bytes);
                body
            }
        };
        // As a value JSON refuses, so the frame fails alone and the connection stays.
        if body.len() > MAX_JOINED_LENGTH {
            return Err(FrameError::Unencodable(serde::ser::Error::custom(format!(
                "a body of {} bytes is past the {MAX_JOINED_LENGTH} byte limit",
                body.len()
            ))));
        }
        let pieces = body.len().div_ceil(MAX_BODY_LENGTH).max(1);
        let mut frame = Vec::with_capacity(pieces * HEADER_LENGTH + body.len());
        let mut rest = body.as_slice();
        while rest.len() > MAX_BODY_LENGTH {
            let (piece, after) = rest.split_at(MAX_BODY_LENGTH);
            push_frame(&mut frame, FrameKind::Part, piece);
            rest = after;
        }
        push_frame(&mut frame, self.kind(), rest);
        Ok(frame)
    }

    fn decode(kind: u8, body: Vec<u8>) -> Result<Frame, FrameError> {
        let kind = FrameKind::from_byte(kind).ok_or(FrameError::UnknownKind(kind))?;
        let frame = match kind {
            FrameKind::Hello => Frame::Hello(from_json("hello", &body)?),
            FrameKind::Request => Frame::Request(from_json("request", &body)?),
            FrameKind::Reply => Frame::Reply(from_json("reply", &body)?),
            FrameKind::Event => Frame::Event(from_json("event", &body)?),
            FrameKind::Input => {
                let (session, bytes) = session_tagged(body)?;
                Frame::Input { session, bytes }
            }
            FrameKind::Output => {
                let (session, bytes) = session_tagged(body)?;
                Frame::Output { session, bytes }
            }
            FrameKind::Snapshot => {
                let (session, bytes) = session_tagged(body)?;
                Frame::Snapshot { session, bytes }
            }
            FrameKind::Part => return Err(FrameError::UnknownKind(kind as u8)),
        };
        Ok(frame)
    }
}

/// A body no longer than `MAX_BODY_LENGTH`, behind its length and kind.
fn push_frame(frame: &mut Vec<u8>, kind: FrameKind, body: &[u8]) {
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.push(kind as u8);
    frame.extend_from_slice(body);
}

fn json(value: &impl serde::Serialize) -> Result<Vec<u8>, FrameError> {
    serde_json::to_vec(value).map_err(FrameError::Unencodable)
}

fn from_json<T: serde::de::DeserializeOwned>(
    kind: &'static str,
    body: &[u8],
) -> Result<T, FrameError> {
    serde_json::from_slice(body).map_err(|source| FrameError::BadJson { kind, source })
}

fn session_tagged(mut body: Vec<u8>) -> Result<(SessionId, Vec<u8>), FrameError> {
    let tag: [u8; SESSION_TAG_LENGTH] = body
        .get(..SESSION_TAG_LENGTH)
        .and_then(|tag| tag.try_into().ok())
        .ok_or(FrameError::MissingSessionTag)?;
    body.drain(..SESSION_TAG_LENGTH);
    Ok((SessionId(u64::from_be_bytes(tag)), body))
}

/// The next frame, its parts joined, or `None` where the stream ended
/// cleanly between frames.
pub(crate) async fn read_frame(
    reader: &mut (impl AsyncRead + Unpin),
) -> Result<Option<Frame>, FrameError> {
    let mut joined = Vec::new();
    loop {
        let Some((kind, body)) = read_piece(reader).await? else {
            return if joined.is_empty() {
                Ok(None)
            } else {
                Err(FrameError::Truncated)
            };
        };
        if joined.len() + body.len() > MAX_JOINED_LENGTH {
            return Err(FrameError::TooLong {
                length: joined.len() + body.len(),
            });
        }
        if kind != FrameKind::Part as u8 {
            if joined.is_empty() {
                return Frame::decode(kind, body).map(Some);
            }
            joined.extend_from_slice(&body);
            return Frame::decode(kind, joined).map(Some);
        }
        joined.extend_from_slice(&body);
    }
}

/// One frame on the wire, its kind byte and body; `None` at a clean end.
async fn read_piece(
    reader: &mut (impl AsyncRead + Unpin),
) -> Result<Option<(u8, Vec<u8>)>, FrameError> {
    let mut header = [0; HEADER_LENGTH];
    let mut filled = 0;
    while filled < HEADER_LENGTH {
        match reader.read(&mut header[filled..]).await? {
            0 if filled == 0 => return Ok(None),
            0 => return Err(FrameError::Truncated),
            read => filled += read,
        }
    }
    let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if length > MAX_BODY_LENGTH {
        return Err(FrameError::TooLong { length });
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            FrameError::Truncated
        } else {
            FrameError::Io(error)
        }
    })?;
    Ok(Some((header[4], body)))
}

pub(crate) async fn write_frame(
    writer: &mut (impl AsyncWrite + Unpin),
    frame: &Frame,
) -> Result<(), FrameError> {
    writer.write_all(&frame.encode()?).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{ControlRefusal, ControlReply, ControlRequest};
    use crate::editor_launch::{EditorRun, EditorRunFailure};
    use crate::protocol::messages::{
        ActionRun, ClipboardRequest, ColorReports, LaunchCommand, ReplyBody, RequestBody,
        RequestId, SessionColors, SessionExit, SessionLaunch, SessionState, SessionSummary,
        StateDetail, StateNews, TerminalRules, TerminalSize, WindowAsk, WorkerSummary,
    };
    use multishell_core::shared::editors::FilePlace;
    use std::time::Duration;

    async fn round_trip(frame: Frame) -> Frame {
        let bytes = frame.encode().unwrap();
        read_frame(&mut bytes.as_slice()).await.unwrap().unwrap()
    }

    fn size() -> TerminalSize {
        TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 17,
        }
    }

    fn colors() -> SessionColors {
        SessionColors {
            is_dark: true,
            foreground: [255, 255, 255],
            background: [1, 2, 3],
            cursor: [4, 5, 6],
            palette: vec![[7, 8, 9]],
        }
    }

    #[tokio::test]
    async fn every_kind_of_frame_reads_back_as_it_was_written() {
        let frames = [
            Frame::Hello(Hello::ours()),
            Frame::Request(RequestMessage {
                id: RequestId(7),
                body: RequestBody::OpenSession(SessionLaunch {
                    pane: uuid::Uuid::from_u128(9),
                    command: Some(LaunchCommand {
                        program: "/bin/sh".into(),
                        arguments: vec!["-c".into(), "printf hi".into()],
                    }),
                    tab_command: Some(vec!["npm".into(), "test".into()]),
                    action_script: Some("npm run dev".to_owned()),
                    shell: None,
                    directory: "/tmp".into(),
                    size: size(),
                    environment: vec![("HISTFILE".into(), String::new())],
                    agent: Some("claude".to_owned()),
                    colors: Some(colors()),
                    rules: TerminalRules {
                        image_storage_limit: 5,
                        reads_named_images: true,
                        joins_graphemes: false,
                        color_reports: ColorReports::EightBit,
                        scrollback_bytes: usize::MAX,
                        scrollback_lines: Some(9),
                        reports_title: true,
                        enquiry_answer: "here".to_owned(),
                    },
                }),
            }),
            Frame::Reply(ReplyMessage {
                id: RequestId(7),
                result: Ok(ReplyBody::Attached { size: size() }),
            }),
            Frame::Event(Event::SessionExited {
                session: SessionId(3),
                exit: SessionExit::Signal(1),
            }),
            Frame::Event(Event::SessionChanged {
                session: SessionId(3),
                summary: SessionSummary {
                    title: Some("~/src".to_owned()),
                    directory: Some("/Users/me/src".into()),
                    state: Some(SessionState::Failed),
                    detail: StateDetail {
                        age: Some(Duration::from_millis(1500)),
                        message: Some("Tests failed".to_owned()),
                        asks_question: false,
                        workers: vec![WorkerSummary {
                            id: "a1".to_owned(),
                            kind: Some("Explore".to_owned()),
                            name: None,
                            description: Some("Read the parser".to_owned()),
                            parent: None,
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
                },
            }),
            Frame::Event(Event::AgentDirectoryMoved {
                session: SessionId(3),
                directory: Some("/Users/me/src/app".into()),
            }),
            Frame::Event(Event::AgentDirectoryMoved {
                session: SessionId(3),
                directory: None,
            }),
            Frame::Event(Event::ClipboardRequested {
                session: SessionId(3),
                request: ClipboardRequest {
                    reads_contents: true,
                    lists_types: false,
                },
            }),
            Frame::Event(Event::PasswordPrompt {
                session: SessionId(3),
                is_up: true,
            }),
            Frame::Request(RequestMessage {
                id: RequestId(9),
                body: RequestBody::SetColors {
                    session: SessionId(3),
                    colors: colors(),
                },
            }),
            Frame::Request(RequestMessage {
                id: RequestId(10),
                body: RequestBody::SetRules {
                    session: SessionId(3),
                    rules: TerminalRules::default(),
                },
            }),
            Frame::Event(Event::SessionNews {
                session: SessionId(3),
                news: StateNews {
                    state: SessionState::Waiting,
                    message: None,
                    duration: Some(12.5),
                    is_silent: false,
                    asks_question: true,
                },
            }),
            Frame::Request(RequestMessage {
                id: RequestId(8),
                body: RequestBody::SetSeen {
                    session: SessionId(3),
                    is_seen: true,
                },
            }),
            Frame::Event(Event::WindowRequest {
                ask: WindowAsk(4),
                request: ControlRequest::ResizeWindow {
                    width: 1280.0,
                    height: 800.5,
                },
            }),
            Frame::Request(RequestMessage {
                id: RequestId(9),
                body: RequestBody::WindowReply {
                    ask: WindowAsk(4),
                    reply: ControlReply::refused(ControlRefusal::NoWindow {}),
                },
            }),
            Frame::Request(RequestMessage {
                id: RequestId(10),
                body: RequestBody::ShutDown,
            }),
            Frame::Request(RequestMessage {
                id: RequestId(11),
                body: RequestBody::RunEditor(EditorRun {
                    editor: "vscode".to_owned(),
                    target: "/repos/demo/a b.rs".into(),
                    place: Some(FilePlace {
                        line: 12,
                        column: Some(5),
                    }),
                    directory: "/repos/demo".into(),
                    shell: Some("/bin/zsh".into()),
                }),
            }),
            Frame::Reply(ReplyMessage {
                id: RequestId(11),
                result: Ok(ReplyBody::EditorRan(Ok(()))),
            }),
            Frame::Reply(ReplyMessage {
                id: RequestId(12),
                result: Ok(ReplyBody::EditorRan(Err(EditorRunFailure::Ended(
                    SessionExit::Code(127),
                )))),
            }),
            Frame::Input {
                session: SessionId(3),
                bytes: b"ls\r".to_vec(),
            },
            Frame::Output {
                session: SessionId(u64::MAX),
                bytes: vec![0, 0x1b, 0xff],
            },
            Frame::Snapshot {
                session: SessionId(1),
                bytes: Vec::new(),
            },
        ];
        for frame in frames {
            assert_eq!(round_trip(frame.clone()).await, frame);
        }
    }

    #[tokio::test]
    async fn a_path_that_is_not_utf8_crosses_the_wire_byte_for_byte() {
        use std::os::unix::ffi::OsStrExt;
        let odd = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(b"/srv/caf\xe9"));
        let frame = Frame::Request(RequestMessage {
            id: RequestId(1),
            body: RequestBody::ListWorktrees {
                project: odd.clone(),
            },
        });
        let read = round_trip(frame.clone()).await;
        assert_eq!(read, frame);
        let Frame::Request(RequestMessage {
            body: RequestBody::ListWorktrees { project },
            ..
        }) = read
        else {
            panic!("{read:?}");
        };
        assert_eq!(project.as_os_str().as_bytes(), b"/srv/caf\xe9");
    }

    #[tokio::test]
    async fn clearing_a_worktree_whose_path_is_not_utf8_crosses_the_wire() {
        use std::os::unix::ffi::OsStrExt;
        let odd = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(b"/srv/caf\xe9"));
        let frame = Frame::Request(RequestMessage {
            id: RequestId(1),
            body: RequestBody::ClearWorktreeState { worktree: odd },
        });
        assert_eq!(round_trip(frame.clone()).await, frame);
    }

    #[test]
    fn a_value_json_refuses_fails_its_frame_rather_than_the_process() {
        struct Refused;
        impl serde::Serialize for Refused {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("no"))
            }
        }
        assert!(matches!(json(&Refused), Err(FrameError::Unencodable(_))));
    }

    #[tokio::test]
    async fn frames_written_back_to_back_read_one_at_a_time() {
        let first = Frame::Output {
            session: SessionId(1),
            bytes: b"one".to_vec(),
        };
        let second = Frame::Output {
            session: SessionId(2),
            bytes: b"two".to_vec(),
        };
        let bytes = [first.encode().unwrap(), second.encode().unwrap()].concat();
        let mut reader = bytes.as_slice();
        assert_eq!(read_frame(&mut reader).await.unwrap(), Some(first));
        assert_eq!(read_frame(&mut reader).await.unwrap(), Some(second));
        assert_eq!(read_frame(&mut reader).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_frame_of_an_unknown_kind_is_refused() {
        let mut bytes = Frame::Hello(Hello::ours()).encode().unwrap();
        bytes[4] = 99;
        assert!(matches!(
            read_frame(&mut bytes.as_slice()).await,
            Err(FrameError::UnknownKind(99))
        ));
    }

    #[tokio::test]
    async fn a_length_past_the_limit_is_refused_before_its_body_is_read() {
        let mut bytes = ((MAX_BODY_LENGTH + 1) as u32).to_be_bytes().to_vec();
        bytes.push(FrameKind::Output as u8);
        assert!(matches!(
            read_frame(&mut bytes.as_slice()).await,
            Err(FrameError::TooLong { .. })
        ));
    }

    #[tokio::test]
    async fn a_body_past_the_frame_limit_goes_in_parts_and_reads_back_whole() {
        let long = Frame::Output {
            session: SessionId(7),
            bytes: vec![b'x'; 2 * MAX_BODY_LENGTH + 3],
        };
        let after = Frame::Output {
            session: SessionId(8),
            bytes: b"next".to_vec(),
        };
        let bytes = [long.encode().unwrap(), after.encode().unwrap()].concat();
        assert_eq!(bytes[HEADER_LENGTH - 1], FrameKind::Part as u8);
        let mut reader = bytes.as_slice();
        assert_eq!(read_frame(&mut reader).await.unwrap(), Some(long));
        assert_eq!(read_frame(&mut reader).await.unwrap(), Some(after));
    }

    #[tokio::test]
    async fn a_stream_ending_after_a_part_is_cut_off_not_ended() {
        let long = Frame::Output {
            session: SessionId(7),
            bytes: vec![b'x'; MAX_BODY_LENGTH + 1],
        };
        let bytes = long.encode().unwrap();
        let first_part = &bytes[..HEADER_LENGTH + MAX_BODY_LENGTH];
        assert!(matches!(
            read_frame(&mut &first_part[..]).await,
            Err(FrameError::Truncated)
        ));
    }

    #[test]
    fn a_body_past_the_joined_limit_fails_alone_as_unencodable() {
        let huge = Frame::Output {
            session: SessionId(7),
            bytes: vec![0; MAX_JOINED_LENGTH + 1],
        };
        assert!(matches!(huge.encode(), Err(FrameError::Unencodable(_))));
    }

    #[tokio::test]
    async fn a_control_frame_whose_json_will_not_read_is_refused() {
        let mut bytes = 5_u32.to_be_bytes().to_vec();
        bytes.push(FrameKind::Request as u8);
        bytes.extend_from_slice(b"{nope");
        assert!(matches!(
            read_frame(&mut bytes.as_slice()).await,
            Err(FrameError::BadJson {
                kind: "request",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_session_frame_too_short_for_its_id_is_refused() {
        let mut bytes = 3_u32.to_be_bytes().to_vec();
        bytes.push(FrameKind::Input as u8);
        bytes.extend_from_slice(b"abc");
        assert!(matches!(
            read_frame(&mut bytes.as_slice()).await,
            Err(FrameError::MissingSessionTag)
        ));
    }

    #[tokio::test]
    async fn a_stream_cut_off_inside_a_frame_is_an_error_not_an_end() {
        let bytes = Frame::Output {
            session: SessionId(1),
            bytes: b"hello".to_vec(),
        }
        .encode()
        .unwrap();
        for cut in [2, HEADER_LENGTH + 3] {
            assert!(matches!(
                read_frame(&mut &bytes[..cut]).await,
                Err(FrameError::Truncated)
            ));
        }
    }
}
