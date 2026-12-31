//! What the helper prints. Rust ignores SIGPIPE, so a write nobody reads fails
//! where it ends any other program, quietly: `multishell help | head -1`.

use std::io::{self, Write};

use multishell_core::shared::system_words::system_words;
use signal_hook::consts::SIGPIPE;
use signal_hook::low_level::emulate_default_handler;

use crate::outcome::{Failure, Outcome};

pub(crate) fn print_text(text: &str) -> Outcome {
    write_or_end(io::stdout().lock(), text)
        .map_err(|error| Failure::Said(format!("writing the output: {}", system_words(&error))))
}

pub(crate) fn print_line(line: &str) -> Outcome {
    print_text(&format!("{line}\n"))
}

pub(crate) fn print_to_standard_error(text: &str) {
    let _nowhere_to_say_why = write_or_end(io::stderr().lock(), text);
}

fn write_or_end(mut output: impl Write, text: &str) -> io::Result<()> {
    let written = output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush());
    match written {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => end_unread(),
        written => written,
    }
}

/// As the signal ends a program, which a shell reports as 141.
#[expect(clippy::exit, reason = "nothing reads what is left to print")]
pub(crate) fn end_unread() -> ! {
    let _ended = emulate_default_handler(SIGPIPE);
    std::process::exit(128 + SIGPIPE)
}
