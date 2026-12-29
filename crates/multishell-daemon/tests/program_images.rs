//! PNGs a program sends, in a process of their own: libghostty takes a decoder
//! only before its first use.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use libghostty_vt::Terminal;
use multishell_daemon::accept_program_pngs;

/// A red pixel beside a clear one.
const TWO_PIXELS: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAD0lEQVR4nGP4\
                          z8AARAwMAAz8Af9c/RSVAAAAAElFTkSuQmCC";

#[test]
fn a_png_a_program_sends_is_decoded() {
    accept_program_pngs();
    let mut terminal = Terminal::new(20, 4).unwrap();
    terminal.resize(20, 4, 8, 16).unwrap();

    terminal.vt_write(format!("\x1b_Ga=T,f=100,i=1;{TWO_PIXELS}\x1b\\").as_bytes());

    let graphics = terminal.kitty_graphics().unwrap();
    let image = graphics.image(1).unwrap();
    let pixels = image.data().unwrap().unwrap();
    assert_eq!((image.width().unwrap(), image.height().unwrap()), (2, 1));
    assert_eq!(pixels, [0xff, 0, 0, 0xff, 0, 0, 0, 0]);
}
