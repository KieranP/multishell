//! A program's clipboard requests, OSC 52 and kitty's OSC 5522, and the paste events kitty's asks
//! for. See docs/design/terminals/paste-and-drop.md.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use libghostty_vt::Terminal;
use libghostty_vt::effect::{
    self, ClipboardLocation, ClipboardMime, ClipboardRead, ClipboardReadError,
    ClipboardReplyContent, ClipboardWrite, ClipboardWriteError, OnPtyWrite, Replied,
};
use libghostty_vt::mode::Mode;
use libghostty_vt::paste::Options;

use super::Screen;
use super::effect_handler::EffectHandler;

const TEXT: &[u8] = b"text/plain";

/// The clipboard as the program may have it, read before the output that asks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardOffer {
    pub text: Option<String>,
    /// The selection clipboard's, `None` where the system has none.
    pub selection: Option<SelectionOffer>,
    pub may_read: bool,
    pub may_write: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionOffer {
    pub text: Option<String>,
}

/// Which of the system's two clipboards, where it has both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardKind {
    Clipboard,
    Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramCopy {
    /// Empty where the program clears the clipboard.
    pub text: String,
    pub destination: ClipboardKind,
}

/// What the output just read leaves the pane to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardAnswer {
    pub replies: Vec<u8>,
    pub copies: Vec<ProgramCopy>,
}

/// What a kitty program hears of a write this pane answered, which libghostty
/// sends once the call is over. Its other statuses are the daemon's to send.
const WRITE_STATUS: &[u8] = b"\x1b]5522;type=write:status=";
const ANSWERED_STATUSES: [&[u8]; 3] = [b"DONE", b"EPERM", b"ENOSYS"];

/// Shared with the terminal's handler. libghostty writes a read's reply from
/// inside the call that answers, so no borrow may be held across one.
#[derive(Debug, Default)]
pub(super) struct ClipboardExchange {
    offer: RefCell<Option<ClipboardOffer>>,
    answer: RefCell<ClipboardAnswer>,
    is_answering: Cell<bool>,
    has_sent_paste_event: Cell<bool>,
}

impl ClipboardExchange {
    fn while_answering<T>(&self, answer: impl FnOnce() -> T) -> T {
        self.is_answering.set(true);
        let answered = answer();
        self.is_answering.set(false);
        answered
    }

    fn is_own_reply(&self, data: &[u8]) -> bool {
        let is_write_answer = data.strip_prefix(WRITE_STATUS).is_some_and(|status| {
            ANSWERED_STATUSES
                .iter()
                .any(|answered| status.starts_with(answered))
        });
        self.is_answering.get() || (is_write_answer && self.offer.borrow().is_some())
    }
}

/// Every other reply is the daemon's to send, whose terminal reads the same output.
impl OnPtyWrite for EffectHandler {
    fn on_pty_write(&mut self, _terminal: &Terminal<'_>, data: &[u8]) {
        if self.clipboard.is_own_reply(data) {
            self.clipboard
                .answer
                .borrow_mut()
                .replies
                .extend_from_slice(data);
        }
    }
}

impl effect::OnClipboardRead for EffectHandler {
    fn on_clipboard_read<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        read: ClipboardRead<'t>,
    ) -> Replied {
        let exchange = Rc::clone(&self.clipboard);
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
                None if offer.may_read && may_be_osc_52(&read) => Ok(offer.text),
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

/// kitty's own requests are told apart by asking for more than text.
fn may_be_osc_52(read: &ClipboardRead<'_>) -> bool {
    !read.list() && read.mimes().eq([TEXT])
}

fn refused(read: ClipboardRead<'_>, error: ClipboardReadError) -> Replied {
    read.reply(Err(error)).finish()
}

impl effect::OnClipboardWrite for EffectHandler {
    fn on_clipboard_write<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        write: ClipboardWrite<'t>,
    ) -> Replied {
        let exchange = Rc::clone(&self.clipboard);
        let Some(offer) = exchange.offer.borrow().clone() else {
            return write.reply(Err(ClipboardWriteError::Denied)).finish();
        };
        let written = copy_asked_for(&write, &offer);
        let result = written.as_ref().map(|_| ()).map_err(|error| *error);
        if let Ok(copy) = written {
            exchange.answer.borrow_mut().copies.push(copy);
        }
        write.reply(result).finish()
    }
}

/// Text alone, as a pane's clipboard is text.
fn copy_asked_for(
    write: &ClipboardWrite<'_>,
    offer: &ClipboardOffer,
) -> Result<ProgramCopy, ClipboardWriteError> {
    let destination = match write.location() {
        ClipboardLocation::Standard => ClipboardKind::Clipboard,
        _ if offer.selection.is_some() => ClipboardKind::Selection,
        _ => return Err(ClipboardWriteError::Unsupported),
    };
    if !offer.may_write {
        return Err(ClipboardWriteError::Denied);
    }
    let mut contents = write.contents().peekable();
    let text = match contents.peek() {
        None => String::new(),
        Some(_) => contents
            .find(|content| content.mime == TEXT)
            .map(|content| String::from_utf8_lossy(content.data).into_owned())
            .ok_or(ClipboardWriteError::Unsupported)?,
    };
    Ok(ProgramCopy { text, destination })
}

impl Screen {
    /// For the next output alone, whose clipboard requests this pane answers.
    pub fn offer_clipboard(&mut self, offer: ClipboardOffer) {
        self.clipboard.offer.replace(Some(offer));
    }

    pub(super) fn withdraw_offer(&mut self) {
        self.clipboard.offer.replace(None);
    }

    pub fn take_clipboard_answer(&mut self) -> ClipboardAnswer {
        self.clipboard.answer.take()
    }

    /// The program was told of a paste, so a read may carry its password.
    pub fn has_sent_paste_event(&self) -> bool {
        self.clipboard.has_sent_paste_event.get()
    }

    /// A program that asked to hear of pastes (mode 5522) is told there is
    /// text and reads it itself; `None` where it did not ask.
    pub fn encode_paste_event(&mut self, origin: ClipboardKind) -> Option<Vec<u8>> {
        if !self.is_mode_on(Mode::PASTE_EVENTS) {
            return None;
        }
        let location = match origin {
            ClipboardKind::Clipboard => ClipboardLocation::Standard,
            ClipboardKind::Selection => ClipboardLocation::Primary,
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
    use multishell_ui::theme::default_theme;

    use super::*;
    use crate::config::TerminalSettings;
    use crate::screen::tests::screen_of;
    use crate::terminal_colors::TerminalColors;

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
    fn a_read_of_the_selection_where_there_is_none_is_handed_the_clipboards_text() {
        let ask = |offer: ClipboardOffer, kind: &str| {
            reply(offer, format!("\x1b]52;{kind};?\x07").as_bytes())
        };
        for kind in ["s", "p"] {
            let answer = |text: &str| format!("\x1b]52;{kind};{text}\x07");
            assert_eq!(ask(offer(Some("hello")), kind), answer("aGVsbG8="));
            let not_allowed = ClipboardOffer {
                may_read: false,
                ..offer(Some("hello"))
            };
            assert_eq!(ask(not_allowed, kind), answer(""));
            let with_selection = ClipboardOffer {
                selection: Some(SelectionOffer::default()),
                ..offer(Some("hello"))
            };
            assert_eq!(ask(with_selection, kind), answer(""));
        }
    }

    #[test]
    fn a_kitty_program_is_still_told_there_is_no_selection_where_the_user_allows_no_reads() {
        let reads = |types: &str| format!("\x1b]5522;type=read:loc=primary;{types}\x1b\\");
        let not_allowed = ClipboardOffer {
            may_read: false,
            ..offer(Some("hello"))
        };
        for types in ["Lg==", "dGV4dC9wbGFpbg=="] {
            let told = reply(not_allowed.clone(), reads(types).as_bytes());
            assert!(told.contains("status=ENOSYS"), "{told:?}");
        }
        let listed = reply(offer(Some("hello")), reads("Lg==").as_bytes());
        assert!(listed.contains("status=ENOSYS"), "{listed:?}");
    }

    fn copied(offer: ClipboardOffer, output: &[u8]) -> Vec<(String, ClipboardKind)> {
        let answer = answered(&mut screen(), offer, output);
        let copies = answer.copies.into_iter();
        copies.map(|copy| (copy.text, copy.destination)).collect()
    }

    #[test]
    fn a_write_of_nothing_clears_the_clipboard_and_one_of_no_text_leaves_it() {
        const KITTY_WRITES_NOTHING: &[u8] = b"\x1b]5522;type=write\x1b\\\x1b]5522;type=wdata\x1b\\";
        const KITTY_WRITES_HTML: &[u8] = b"\x1b]5522;type=write\x1b\\\
            \x1b]5522;type=wdata:mime=dGV4dC9odG1s;SGVsbG8=\x1b\\\
            \x1b]5522;type=wdata\x1b\\";
        let nothing = |destination| vec![(String::new(), destination)];
        for write in [b"\x1b]52;c;\x07", KITTY_WRITES_NOTHING] {
            assert_eq!(
                copied(offer(None), write),
                nothing(ClipboardKind::Clipboard)
            );
            let not_allowed = ClipboardOffer {
                may_write: false,
                ..offer(None)
            };
            assert!(copied(not_allowed, write).is_empty());
        }
        assert!(copied(offer(None), KITTY_WRITES_HTML).is_empty());

        let of_the_selection: &[u8] = b"\x1b]52;p;\x07";
        assert!(copied(offer(None), of_the_selection).is_empty());
        let with_selection = ClipboardOffer {
            selection: Some(SelectionOffer::default()),
            ..offer(None)
        };
        assert_eq!(
            copied(with_selection, of_the_selection),
            nothing(ClipboardKind::Selection)
        );
    }

    #[test]
    fn a_write_is_copied_where_allowed_and_dropped_where_not() {
        let write: &[u8] = b"\x1b]52;c;aGk=\x07";
        let hi = |destination| vec![("hi".to_owned(), destination)];
        assert_eq!(copied(offer(None), write), hi(ClipboardKind::Clipboard));
        let not_allowed = ClipboardOffer {
            may_write: false,
            ..offer(None)
        };
        assert!(copied(not_allowed, write).is_empty());

        let to_selection: &[u8] = b"\x1b]52;p;aGk=\x07";
        assert!(copied(offer(None), to_selection).is_empty());
        let with_selection = ClipboardOffer {
            selection: Some(SelectionOffer::default()),
            ..offer(None)
        };
        assert_eq!(
            copied(with_selection, to_selection),
            hi(ClipboardKind::Selection)
        );
    }

    const KITTY_WRITES_HELLO: &[u8] = b"\x1b]5522;type=write\x1b\\\
        \x1b]5522;type=wdata:mime=dGV4dC9wbGFpbg==;SGVsbG8=\x1b\\\
        \x1b]5522;type=wdata\x1b\\";

    #[test]
    fn a_kitty_program_hears_whether_its_write_was_made_from_the_app_asked_alone() {
        let heard = |offer: ClipboardOffer| {
            let answer = answered(&mut screen(), offer, KITTY_WRITES_HELLO);
            (
                answer.copies.len(),
                String::from_utf8(answer.replies).unwrap(),
            )
        };
        let not_allowed = ClipboardOffer {
            may_write: false,
            ..offer(None)
        };
        let status = |word: &str| format!("\x1b]5522;type=write:status={word}\x1b\\");
        assert_eq!(heard(offer(None)), (1, status("DONE")));
        assert_eq!(heard(not_allowed), (0, status("EPERM")));

        let mut unasked = screen();
        unasked.write(KITTY_WRITES_HELLO);
        assert_eq!(unasked.take_clipboard_answer(), ClipboardAnswer::default());
    }

    #[test]
    fn a_kitty_write_over_the_users_limit_copies_nothing_and_one_within_it_is_copied() {
        let limited = |clipboard_write_limit| TerminalSettings {
            clipboard_write_limit,
            ..TerminalSettings::default()
        };
        let colors = TerminalColors::new(default_theme(), &TerminalSettings::default());
        let mut screen = screen_of(20, 4, &limited(4));
        let copies = |screen: &mut Screen| answered(screen, offer(None), KITTY_WRITES_HELLO).copies;

        let over = answered(&mut screen, offer(None), KITTY_WRITES_HELLO);
        assert_eq!(over, ClipboardAnswer::default());
        screen.set_settings(&limited(5), &colors).unwrap();
        assert_eq!(copies(&mut screen)[0].text, "Hello");
        screen.set_settings(&limited(0), &colors).unwrap();
        assert_eq!(copies(&mut screen), []);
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
        assert_eq!(screen.encode_paste_event(ClipboardKind::Clipboard), None);
        assert!(!screen.has_sent_paste_event());
        screen.write(b"\x1b[?5522h");

        let event = screen.encode_paste_event(ClipboardKind::Clipboard).unwrap();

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
