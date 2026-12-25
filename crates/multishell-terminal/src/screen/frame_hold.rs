//! The frame a pane shows, and when it stays as it is: while a program holds
//! its output (mode 2026) and while a shell draws an erased prompt again.

use std::time::{Duration, Instant};

use libghostty_vt::Terminal;
use libghostty_vt::effect::OnRenderHold;
use libghostty_vt::error::Error;
use libghostty_vt::mode::Mode;

use super::Screen;
use super::effect_handler::EffectHandler;
use super::frame_builder::FrameBuilder;
use super::prompt_redraw::PromptWait;

/// Ghostty's `sync_reset_ms`, for a program that died or forgot.
const PROGRAM_HOLD_LIMIT: Duration = Duration::from_secs(1);

/// One at 120 Hz. A frame this fresh that nothing has drawn yet is kept for the
/// next hold too, as a flood of holds starts thousands between two draws.
const REFRESH: Duration = Duration::from_millis(8);

/// Its clock starts as the pane first asks, the terminal having none.
#[derive(Clone, Copy, Debug, Default)]
struct ProgramHold {
    since: Option<Instant>,
}

impl ProgramHold {
    fn time_left(&mut self, now: Instant) -> Option<Duration> {
        let since = *self.since.get_or_insert(now);
        time_left(since, PROGRAM_HOLD_LIMIT, now)
    }
}

/// `None` once `limit` is up.
pub(super) fn time_left(since: Instant, limit: Duration, now: Instant) -> Option<Duration> {
    let left = limit.saturating_sub(now.saturating_duration_since(since));
    (!left.is_zero()).then_some(left)
}

pub(super) struct ShownFrame {
    pub(super) builder: FrameBuilder,
    program_hold: Option<ProgramHold>,
    pub(super) prompt_wait: Option<PromptWait>,
    /// When a hold last had a frame built, until that is drawn.
    undrawn_since: Option<Instant>,
}

impl ShownFrame {
    pub(super) fn new(builder: FrameBuilder) -> Self {
        ShownFrame {
            builder,
            program_hold: None,
            prompt_wait: None,
            undrawn_since: None,
        }
    }

    pub(super) fn update(&mut self, terminal: &Terminal<'_>) {
        if !self.is_held() {
            self.builder.update(terminal);
        }
    }

    pub(super) fn note_drawn(&mut self) {
        self.undrawn_since = None;
    }

    fn is_held(&self) -> bool {
        self.program_hold.is_some() || self.prompt_wait.is_some()
    }

    fn update_for_hold(&mut self, terminal: &Terminal<'_>, now: Instant) {
        let is_fresh = self
            .undrawn_since
            .is_some_and(|since| now.saturating_duration_since(since) < REFRESH);
        if self.is_held() || (is_fresh && !self.builder.is_stale()) {
            return;
        }
        self.builder.update(terminal);
        self.undrawn_since = Some(now);
    }
}

/// A panic in here would end the app, so a borrow is tried and not taken.
impl OnRenderHold for EffectHandler {
    fn on_render_hold(&mut self, terminal: &Terminal<'_>, held: bool) {
        let Ok(mut shown) = self.shown.try_borrow_mut() else {
            return;
        };
        if held {
            shown.update_for_hold(terminal, Instant::now());
        }
        shown.program_hold = held.then(ProgramHold::default);
    }
}

impl Screen {
    /// How long the frame may stay as it is, for the pane to ask again then;
    /// `None` where nothing holds it. To be asked after each write and resize.
    pub fn frame_hold_left(&mut self, now: Instant) -> Option<Duration> {
        let is_waiting_for_prompt = self.shown.borrow().prompt_wait.is_some();
        let prompt = match is_waiting_for_prompt {
            true => self.drawn_prompt(),
            false => None,
        };
        let mut shown = self.shown.borrow_mut();
        let for_prompt = shown
            .prompt_wait
            .as_mut()
            .and_then(|wait| wait.time_left(prompt, now));
        if for_prompt.is_none() {
            shown.prompt_wait = None;
        }
        let for_program = shown
            .program_hold
            .as_mut()
            .and_then(|hold| hold.time_left(now));
        if for_program.is_none() && shown.program_hold.take().is_some() {
            let _held_on_error = self.terminal.set_mode(Mode::SYNC_OUTPUT, false);
        }
        for_prompt.max(for_program)
    }

    /// The library ends a program's hold as it resizes, which would show the
    /// screen half drawn, so the hold is put back with the time it had left.
    pub(super) fn resize_terminal_in_hold(
        &mut self,
        resize: impl FnOnce(&mut Terminal<'static>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let program_hold = self.shown.borrow().program_hold;
        resize(&mut self.terminal)?;
        if program_hold.is_some() {
            self.terminal.set_mode(Mode::SYNC_OUTPUT, true)?;
            self.shown.borrow_mut().program_hold = program_hold;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use multishell_core::shared::terminal::TerminalSize;

    use super::super::Screen;
    use super::REFRESH;
    use crate::config::TerminalSettings;
    use crate::screen::tests::{reattached, screen_of};

    const HOLD: &str = "\x1b[?2026h";
    const RELEASE: &str = "\x1b[?2026l";
    const CLEAR: &str = "\x1b[2J\x1b[H";

    fn screen() -> Screen {
        screen_of(20, 4, &TerminalSettings::default())
    }

    fn first_row(screen: &mut Screen) -> String {
        screen.frame().rows[0].text.trim_end().to_owned()
    }

    #[test]
    fn a_program_holding_its_output_leaves_the_frame_it_had_finished_until_it_lets_go() {
        let mut screen = screen();
        screen.write(format!("finished{HOLD}{CLEAR}ha").as_bytes());
        assert_eq!(first_row(&mut screen), "finished");
        screen.write(b"lf");
        assert_eq!(first_row(&mut screen), "finished");

        screen.write(RELEASE.as_bytes());

        assert_eq!(first_row(&mut screen), "half");
    }

    #[test]
    fn a_frame_finished_between_two_holds_is_shown_during_the_second() {
        let mut screen = screen();
        screen.write(format!("one{HOLD}{CLEAR}").as_bytes());
        assert_eq!(first_row(&mut screen), "one");

        screen.write(format!("two{RELEASE}{HOLD}{CLEAR}thr").as_bytes());

        assert_eq!(first_row(&mut screen), "two");
    }

    #[test]
    fn a_flood_of_holds_builds_no_more_than_one_frame_a_refresh() {
        let mut screen = screen();
        let flood = format!("{HOLD}{CLEAR}full{RELEASE}").repeat(2000);
        let started_at = Instant::now();

        screen.write(flood.as_bytes());

        let refreshes = started_at.elapsed().as_nanos() / REFRESH.as_nanos();
        let built = screen.shown.borrow().builder.frames_built();
        assert!(built as u128 <= refreshes + 1, "{built} in {refreshes}");
        assert_eq!(first_row(&mut screen), "full");
    }

    #[test]
    fn a_frame_built_and_never_drawn_gives_way_to_the_one_finished_a_refresh_later() {
        let mut screen = screen();
        screen.write(format!("one{HOLD}{CLEAR}two{RELEASE}").as_bytes());
        std::thread::sleep(REFRESH);

        screen.write(format!("{HOLD}{CLEAR}thr").as_bytes());

        assert_eq!(first_row(&mut screen), "two");
    }

    #[test]
    fn a_hold_just_after_a_resize_keeps_a_frame_of_the_new_size() {
        let mut screen = screen();
        screen.write(format!("one{HOLD}{RELEASE}").as_bytes());
        let size = TerminalSize {
            columns: 30,
            ..screen.size()
        };
        screen.resize(size).unwrap();

        screen.write(format!("{HOLD}{CLEAR}ha").as_bytes());

        assert_eq!(first_row(&mut screen), "one");
        assert_eq!(screen.frame().rows[0].cells.len(), 30);
    }

    #[test]
    fn a_resize_during_a_hold_shows_nothing_half_drawn_and_the_program_still_ends_it() {
        let mut screen = screen();
        screen.write(format!("finished{HOLD}{CLEAR}ha").as_bytes());
        for columns in [30, 12] {
            let size = TerminalSize {
                columns,
                ..screen.size()
            };
            screen.resize(size).unwrap();
            assert_eq!(first_row(&mut screen), "finished");
        }

        screen.write(format!("lf{RELEASE}").as_bytes());

        assert_eq!(first_row(&mut screen), "half");
        assert_eq!(screen.frame().rows[0].cells.len(), 12);
    }

    #[test]
    fn a_reset_ends_a_hold() {
        let mut screen = screen();
        screen.write(format!("finished{HOLD}\x1bcnew").as_bytes());
        assert_eq!(first_row(&mut screen), "new");
    }

    #[test]
    fn a_pane_reattached_during_a_hold_draws_at_once() {
        let mut session = screen();
        session.write(format!("finished{HOLD}{CLEAR}ha").as_bytes());
        let size = session.size();

        let mut again = reattached(&mut session, size);

        assert_eq!(first_row(&mut again), "ha");
        again.write(b"lf");
        assert_eq!(first_row(&mut again), "half");
    }
}
