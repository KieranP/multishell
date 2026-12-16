//! A program's clipboard requests (OSC 52 and kitty's OSC 5522), answered as
//! this terminal reads them, and the paste events kitty's protocol asks for.
//! See Docs/design/terminals/paste-and-drop.md.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use libghostty_vt::Terminal;
use libghostty_vt::effect::{
    self, ClipboardLocation, ClipboardMime, ClipboardRead, ClipboardReadError,
    ClipboardReplyContent, ClipboardWrite, ClipboardWriteError, OnPtyWrite, Replied,
};
use libghostty_vt::error::Error;
use libghostty_vt::mode::Mode;
use libghostty_vt::paste::Options;

use super::Screen;

const TEXT: &[u8] = b"text/plain";

/// The clipboard as the program may have it, read before the output that asks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClipboardOffer {
    pub(crate) text: Option<String>,
    /// The selection clipboard's, `None` where the system has none.
    pub(crate) selection: Option<SelectionOffer>,
    pub(crate) may_read: bool,
    pub(crate) may_write: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionOffer {
    pub(crate) text: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PasteOrigin {
    Clipboard,
    Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProgramCopy {
    pub(crate) text: String,
    pub(crate) destination: PasteOrigin,
}

/// What the output just read leaves the pane to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClipboardAnswer {
    pub(crate) replies: Vec<u8>,
    pub(crate) copies: Vec<ProgramCopy>,
}

/// Shared with the terminal's handler. libghostty writes a reply from inside
/// the call that answers, so no borrow may be held across one.
#[derive(Debug, Default)]
pub(super) struct ClipboardExchange {
    offer: RefCell<Option<ClipboardOffer>>,
    answer: RefCell<ClipboardAnswer>,
    is_answering: Cell<bool>,
    has_sent_paste_event: Cell<bool>,
}

struct Handler(Rc<ClipboardExchange>);

pub(super) fn register(terminal: &mut Terminal<'static>) -> Result<Rc<ClipboardExchange>, Error> {
    let exchange = Rc::<ClipboardExchange>::default();
    terminal
        .register_effects(Handler(Rc::clone(&exchange)))?
        .with_on_pty_write()?
        .with_on_clipboard_read()?
        .with_on_clipboard_write()?;
    Ok(exchange)
}

impl ClipboardExchange {
    fn while_answering<T>(&self, answer: impl FnOnce() -> T) -> T {
        self.is_answering.set(true);
        let answered = answer();
        self.is_answering.set(false);
        answered
    }
}

/// Every other reply is the daemon's to send, whose terminal reads the same output.
impl OnPtyWrite for Handler {
    fn on_pty_write(&mut self, _terminal: &Terminal<'_>, data: &[u8]) {
        if self.0.is_answering.get() {
            self.0.answer.borrow_mut().replies.extend_from_slice(data);
        }
    }
}

impl effect::OnClipboardRead for Handler {
    fn on_clipboard_read<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        read: ClipboardRead<'t>,
    ) -> Replied {
        let exchange = Rc::clone(&self.0);
        let Some(offer) = exchange.offer.borrow().clone() else {
            return read.reply(Err(ClipboardReadError::Denied)).finish();
        };
        let wants_text = read.mimes().any(|mime| mime == TEXT);
        let is_listing_only = read.mimes().len() == 0;
        let is_allowed = offer.may_read || read.granted() || is_listing_only;
        let on_offer = match read.location() {
            ClipboardLocation::Standard => Ok(offer.text),
            _ => match offer.selection {
                Some(selection) => Ok(selection.text),
                None => Err(ClipboardReadError::Unsupported),
            },
        };
        exchange.while_answering(|| {
            let text = match on_offer {
                Ok(_) if !is_allowed => return refused(read, ClipboardReadError::Denied),
                Ok(text) => text,
                Err(error) => return refused(read, error),
            };
            // With none to hand over this still succeeds: a refusal would say otherwise.
            let handed_over = text.as_ref().filter(|_| wants_text);
            let contents =
                handed_over.map(|text| ClipboardReplyContent::new(TEXT, text.as_bytes()));
            let types = text.as_ref().map(|_| ClipboardMime::new(TEXT));
            read.reply(Ok(contents.as_slice()))
                .with_available_mimes(types.as_slice())
                .finish()
        })
    }
}

fn refused(read: ClipboardRead<'_>, error: ClipboardReadError) -> Replied {
    read.reply(Err(error)).finish()
}

impl effect::OnClipboardWrite for Handler {
    fn on_clipboard_write<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        write: ClipboardWrite<'t>,
    ) -> Replied {
        let exchange = Rc::clone(&self.0);
        let Some(offer) = exchange.offer.borrow().clone() else {
            return write.reply(Err(ClipboardWriteError::Denied)).finish();
        };
        let written = copy_asked_for(&write, &offer);
        let result = written.as_ref().map(|_| ()).map_err(|error| *error);
        if let Ok(copy) = written {
            exchange.answer.borrow_mut().copies.push(copy);
        }
        exchange.while_answering(|| write.reply(result).finish())
    }
}

/// Text alone, as a pane's clipboard is text.
fn copy_asked_for(
    write: &ClipboardWrite<'_>,
    offer: &ClipboardOffer,
) -> Result<ProgramCopy, ClipboardWriteError> {
    let destination = match write.location() {
        ClipboardLocation::Standard => PasteOrigin::Clipboard,
        _ if offer.selection.is_some() => PasteOrigin::Selection,
        _ => return Err(ClipboardWriteError::Unsupported),
    };
    if !offer.may_write {
        return Err(ClipboardWriteError::Denied);
    }
    let text = write
        .contents()
        .find(|content| content.mime == TEXT)
        .ok_or(ClipboardWriteError::Unsupported)?;
    Ok(ProgramCopy {
        text: String::from_utf8_lossy(text.data).into_owned(),
        destination,
    })
}

impl Screen {
    /// For the next output alone, whose clipboard requests this pane answers.
    pub(crate) fn offer_clipboard(&mut self, offer: ClipboardOffer) {
        self.clipboard.offer.replace(Some(offer));
    }

    pub(super) fn withdraw_offer(&mut self) {
        self.clipboard.offer.replace(None);
    }

    pub(crate) fn take_clipboard_answer(&mut self) -> ClipboardAnswer {
        self.clipboard.answer.take()
    }

    /// The program was told of a paste, so a read may carry its password.
    pub(crate) fn has_sent_paste_event(&self) -> bool {
        self.clipboard.has_sent_paste_event.get()
    }

    /// A program that asked to hear of pastes (mode 5522) is told there is
    /// text and reads it itself; `None` where it did not ask.
    pub(crate) fn encode_paste_event(&mut self, origin: PasteOrigin) -> Option<Vec<u8>> {
        if !self.mode(Mode::PASTE_EVENTS) {
            return None;
        }
        let location = match origin {
            PasteOrigin::Clipboard => ClipboardLocation::Standard,
            PasteOrigin::Selection => ClipboardLocation::Primary,
        };
        let exchange = Rc::clone(&self.clipboard);
        let options = Options::new().with_location(location);
        let types = [ClipboardMime::new(TEXT)];
        let told = exchange.while_answering(|| {
            self.terminal
                .paste(options, &types, |_, _| Ok(()))
                .unwrap_or(false)
        });
        exchange.has_sent_paste_event.set(told);
        told.then(|| exchange.answer.take().replies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;

    fn screen() -> Screen {
        screen_of(20, 4, &TerminalSettings::default())
    }

    fn offer(text: Option<&str>) -> ClipboardOffer {
        ClipboardOffer {
            text: text.map(str::to_owned),
            selection: None,
            may_read: true,
            may_write: true,
        }
    }

    fn answered(screen: &mut Screen, offer: ClipboardOffer, output: &[u8]) -> ClipboardAnswer {
        screen.offer_clipboard(offer);
        screen.write(output);
        screen.take_clipboard_answer()
    }

    fn reply(offer: ClipboardOffer, output: &[u8]) -> String {
        let answer = answered(&mut screen(), offer, output);
        assert!(answer.copies.is_empty());
        String::from_utf8(answer.replies).unwrap()
    }

    const READ: &[u8] = b"\x1b]52;c;?\x07";
    const REFUSED: &str = "\x1b]52;c;\x07";

    #[test]
    fn a_read_is_handed_the_text_only_where_the_user_allows_it() {
        assert_eq!(reply(offer(Some("hello")), READ), "\x1b]52;c;aGVsbG8=\x07");
        let not_allowed = ClipboardOffer {
            may_read: false,
            ..offer(Some("hello"))
        };
        assert_eq!(reply(not_allowed, READ), REFUSED);
        assert_eq!(reply(offer(None), READ), REFUSED);
    }

    #[test]
    fn output_this_pane_was_not_asked_about_is_answered_by_no_one_here() {
        let mut screen = screen();
        answered(&mut screen, offer(Some("hello")), b"first");
        screen.write(READ);
        screen.write(b"\x1b]52;c;aGk=\x07\x1b[6n");
        assert_eq!(screen.take_clipboard_answer(), ClipboardAnswer::default());
    }

    #[test]
    fn the_daemons_replies_are_not_sent_a_second_time_beside_the_clipboards() {
        let mut output = b"\x1b[6n".to_vec();
        output.extend_from_slice(READ);
        output.extend_from_slice(b"\x1b[5n");
        assert_eq!(
            reply(offer(Some("hello")), &output),
            "\x1b]52;c;aGVsbG8=\x07"
        );
    }

    #[test]
    fn a_write_is_copied_where_allowed_and_dropped_where_not_or_where_it_holds_no_text() {
        let copied = |offer: ClipboardOffer, output: &[u8]| {
            let answer = answered(&mut screen(), offer, output);
            let copies = answer.copies.into_iter();
            copies
                .map(|copy| (copy.text, copy.destination))
                .collect::<Vec<_>>()
        };
        let write: &[u8] = b"\x1b]52;c;aGk=\x07";
        let hi = |destination| vec![("hi".to_owned(), destination)];
        assert_eq!(copied(offer(None), write), hi(PasteOrigin::Clipboard));
        let not_allowed = ClipboardOffer {
            may_write: false,
            ..offer(None)
        };
        assert!(copied(not_allowed, write).is_empty());
        assert!(copied(offer(None), b"\x1b]52;c;\x07").is_empty());

        let to_selection: &[u8] = b"\x1b]52;p;aGk=\x07";
        assert!(copied(offer(None), to_selection).is_empty());
        let with_selection = ClipboardOffer {
            selection: Some(SelectionOffer::default()),
            ..offer(None)
        };
        assert_eq!(
            copied(with_selection, to_selection),
            hi(PasteOrigin::Selection)
        );
    }

    #[test]
    fn a_kitty_program_may_list_the_types_unasked_and_is_named_text_only_where_there_is_some() {
        let listed = |text| {
            let unasked = ClipboardOffer {
                may_read: false,
                ..offer(text)
            };
            reply(unasked, b"\x1b]5522;type=read;Lg==\x1b\\")
        };
        let text_plain = "dGV4dC9wbGFpbg";
        assert!(listed(Some("hello")).contains(text_plain));
        assert!(listed(Some("hello")).contains("status=DONE"));
        assert!(!listed(None).contains(text_plain));
        assert!(listed(None).contains("status=DONE"));
    }

    #[test]
    fn an_empty_clipboard_is_not_told_to_a_kitty_program_as_a_refusal() {
        let read = b"\x1b]5522;type=read;dGV4dC9wbGFpbg==\x1b\\";
        let empty = reply(offer(None), read);
        assert!(empty.contains("status=DONE"), "{empty:?}");
        let refused = ClipboardOffer {
            may_read: false,
            ..offer(Some("hello"))
        };
        assert!(reply(refused, read).contains("status=EPERM"));
    }

    #[test]
    fn a_program_that_asked_to_hear_of_pastes_reads_one_with_its_password_and_no_leave() {
        let mut screen = screen();
        assert_eq!(screen.encode_paste_event(PasteOrigin::Clipboard), None);
        assert!(!screen.has_sent_paste_event());
        screen.write(b"\x1b[?5522h");

        let event = screen.encode_paste_event(PasteOrigin::Clipboard).unwrap();

        assert!(screen.has_sent_paste_event());
        let event = String::from_utf8(event).unwrap();
        let after = event.split_once("pw=").unwrap().1;
        let password = after.split([':', ';', '\x1b']).next().unwrap();
        let read =
            format!("\x1b]5522;type=read:pw={password}:name=VGVzdA==;dGV4dC9wbGFpbg==\x1b\\");
        let not_allowed = ClipboardOffer {
            may_read: false,
            ..offer(Some("hello"))
        };
        let answer = answered(&mut screen, not_allowed.clone(), read.as_bytes());
        let replies = String::from_utf8(answer.replies).unwrap();
        assert!(replies.contains("aGVsbG8"), "{event:?} {replies:?}");
        let again = answered(&mut screen, not_allowed, read.as_bytes());
        let replies = String::from_utf8(again.replies).unwrap();
        assert!(replies.contains("status=EPERM"), "{replies:?}");
    }
}
