//! What the window's terminal and the daemon's copy of it must agree on: the grid's size, and the
//! settings and colours a program is answered by.

use serde::{Deserialize, Serialize};

/// A grid's cells and their size in pixels, which programs read in size
/// reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u32,
    pub cell_height: u32,
}

/// Ghostty's own default, for the images of one of a terminal's two screens.
pub const DEFAULT_IMAGE_STORAGE_LIMIT: u32 = 320_000_000;

/// Ghostty's own default.
pub const DEFAULT_SCROLLBACK_BYTES: usize = 50_000_000;

/// Ghostty's own default, the least a program using kitty's protocol may count on.
pub const DEFAULT_CLIPBOARD_WRITE_LIMIT: usize = 64 * 1024 * 1024;

/// What of the user's Ghostty settings the daemon's terminal answers programs
/// by, sent by the app as the daemon reads no settings of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalRules {
    /// In bytes of decoded pixels; 0 turns images off.
    pub image_storage_limit: u32,
    /// Whether an image may be named by a file or shared memory: only where
    /// the app's machine is this one, as the names are its user's to give.
    #[serde(default)]
    pub reads_named_images: bool,
    /// A joined emoji takes the cells Unicode gives it, not those of its parts.
    /// The app's copy of the screen goes by the same, or the two would differ.
    pub joins_graphemes: bool,
    pub color_reports: ColorReports,
    /// What a reattach can bring back; `usize::MAX` is no limit, 0 no scrollback.
    pub scrollback_bytes: usize,
    /// `None` is no limit.
    pub scrollback_lines: Option<usize>,
    pub compresses_scrollback: bool,
    /// Off by default, as a program could have its own title typed as a command.
    pub reports_title: bool,
    /// What a program sending ENQ is told; nothing where empty.
    pub enquiry_answer: String,
    /// The most bytes one kitty clipboard write (OSC 5522) may hold;
    /// `usize::MAX` is no limit.
    pub clipboard_write_limit: usize,
    /// Whether a program is told that this terminal takes clipboard writes.
    pub takes_clipboard_writes: bool,
}

/// How a program asking for the terminal's colours (OSC 4, 10, 11 and 12) is
/// told each part of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorReports {
    /// It gets no answer.
    None,
    EightBit,
    #[default]
    SixteenBit,
}

impl Default for TerminalRules {
    fn default() -> TerminalRules {
        TerminalRules {
            image_storage_limit: DEFAULT_IMAGE_STORAGE_LIMIT,
            reads_named_images: false,
            joins_graphemes: true,
            color_reports: ColorReports::default(),
            scrollback_bytes: DEFAULT_SCROLLBACK_BYTES,
            scrollback_lines: None,
            compresses_scrollback: true,
            reports_title: false,
            enquiry_answer: String::new(),
            clipboard_write_limit: DEFAULT_CLIPBOARD_WRITE_LIMIT,
            takes_clipboard_writes: true,
        }
    }
}

/// What a program that asks for the terminal's colours is told: those the
/// app draws its pane in, the daemon drawing nothing itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionColors {
    pub is_dark: bool,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    /// By slot from 0; a slot past its end keeps the standard colour.
    pub palette: Vec<[u8; 3]>,
}

/// DEC mode 40, which lets mode 3 set a screen 80 or 132 columns wide. At each change Ghostty's
/// app puts the pane's own width back, which its library leaves to whoever uses it.
pub const WIDTH_SWITCH_MODE: u16 = 40;

/// An empty prompt written before any output, so that a resize erases the shell's for it to redraw,
/// as in Ghostty: the library waits for a shell to ask, and parts of a wrapped prompt stay without.
pub const ERASE_PROMPTS_ON_RESIZE: &[u8] = b"\x1b]133;A;redraw=1\x07\x1b]133;C\x07";
