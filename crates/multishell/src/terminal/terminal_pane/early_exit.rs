//! A program that fails as it starts: its pane stays, saying why under what the
//! program printed, until a key closes it. See docs/design/terminals/sessions.md.

use std::time::Duration;

use gpui::Context;
use multishell_subprocess::program_exit::ProgramExit;

use super::{TerminalPane, TerminalPaneEvent};
use crate::words::t;

const NEW_LINE: &str = "\r\n";
const PLAIN: &str = "\x1b[0m";
const BOLD_BRIGHT_RED: &str = "\x1b[0;1;91m";
const RED: &str = "\x1b[0;31m";
/// The keyboard unlocked and Kitty's protocol off, or a key could encode to
/// nothing and close nothing; and the cursor hidden.
const TAKES_A_KEY: &str = "\x1b[2l\x1b[=0u\x1b[?25l";

fn is_early_failure(
    exit: Option<ProgramExit>,
    runtime: Duration,
    abnormal_runtime: Duration,
) -> bool {
    exit != Some(ProgramExit::Code(0)) && runtime <= abnormal_runtime
}

/// Laid out as Ghostty's own notice, under a rule across `columns` where the
/// program `has_printed` something.
fn notice(exit: Option<ProgramExit>, runtime: Duration, columns: u16, has_printed: bool) -> String {
    let rule = match has_printed {
        true => format!(
            "{NEW_LINE}{}{NEW_LINE}{NEW_LINE}",
            "\u{2501}".repeat(usize::from(columns))
        ),
        false => String::new(),
    };
    let ending = |label: String, value: i32| format!("{NEW_LINE}{label} {RED}{value}{PLAIN}");
    let ending = match exit {
        Some(ProgramExit::Code(code)) => ending(t!("terminal-failed-at-start-status"), code),
        Some(ProgramExit::Signal(it)) => ending(t!("terminal-failed-at-start-signal"), it),
        None => String::new(),
    };
    [
        format!("\r{PLAIN}{rule}"),
        format!("{BOLD_BRIGHT_RED}{}{PLAIN}", t!("terminal-failed-at-start")),
        NEW_LINE.repeat(2),
        format!(
            "{} {RED}{} ms{PLAIN}",
            t!("terminal-failed-at-start-runtime"),
            runtime.as_millis()
        ),
        ending,
        NEW_LINE.repeat(2),
        t!("terminal-failed-at-start-close"),
        TAKES_A_KEY.to_owned(),
    ]
    .concat()
}

impl TerminalPane {
    pub(super) fn program_ended(&mut self, exit: Option<ProgramExit>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let runtime = self.connection.opened().map(|it| now - it.opened_at);
        let early = runtime.filter(|runtime| {
            is_early_failure(exit, *runtime, self.settings.abnormal_exit_runtime)
        });
        let (Some(runtime), Some(screen)) = (early, &mut self.screen) else {
            return cx.emit(TerminalPaneEvent::Exited);
        };
        let has_printed = screen.text(false).is_ok_and(|text| !text.trim().is_empty());
        let notice = notice(exit, runtime, screen.size().columns, has_printed);
        screen.write(notice.as_bytes());
        self.connection.fail_at_start();
        cx.emit(TerminalPaneEvent::ShellCameOrWent);
    }
}
