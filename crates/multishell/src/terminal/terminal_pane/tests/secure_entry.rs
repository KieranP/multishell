use multishell_subprocess::program_exit::ProgramExit;

use super::*;
use crate::terminal::change_settings_for_test;
use crate::terminal::secure_entry::is_on_for_test;

struct PromptingPane(PointedPane);

impl PromptingPane {
    fn with_the_keyboard() -> PromptingPane {
        let mut pane = PointedPane::printing("");
        pane.focus();
        PromptingPane(pane)
    }

    fn hear(&mut self, update: SessionUpdate) {
        self.0
            .pane
            .window
            .update(&mut self.0.pane.cx, |pane, _, cx| {
                pane.apply(vec![update], cx);
            })
            .unwrap();
        self.0.visual.run_until_parked();
    }

    fn prompt(&mut self, is_up: bool) {
        self.hear(SessionUpdate::PasswordPrompt(is_up));
    }

    fn follow_prompts(&mut self, follows: bool) {
        self.0
            .pane
            .cx
            .update(|cx| change_settings_for_test(|it| it.auto_secure_input = follows, cx));
        self.0.visual.run_until_parked();
    }

    fn is_secure(&self) -> bool {
        self.0.pane.cx.read(is_on_for_test)
    }
}

#[test]
fn a_password_prompt_secures_the_keyboard_until_it_is_answered() {
    let mut pane = PromptingPane::with_the_keyboard();
    assert!(!pane.is_secure());

    pane.prompt(true);
    let at_the_prompt = pane.is_secure();
    pane.prompt(false);

    assert!(at_the_prompt);
    assert!(!pane.is_secure());
}

#[test]
fn a_prompt_in_a_pane_without_the_keyboard_secures_nothing_until_the_pane_takes_it() {
    let mut pane = PromptingPane(PointedPane::printing(""));
    pane.prompt(true);
    assert!(!pane.is_secure());

    pane.0.focus();

    assert!(pane.is_secure());
}

#[test]
fn another_app_in_front_gets_the_keyboard_unsecured_and_coming_back_secures_it_again() {
    let mut pane = PromptingPane::with_the_keyboard();
    pane.prompt(true);

    pane.0.visual.deactivate_window();
    pane.0.visual.run_until_parked();
    let while_away = pane.is_secure();
    pane.0.focus();

    assert!(!while_away);
    assert!(pane.is_secure());
}

#[test]
fn with_macos_auto_secure_input_off_a_prompt_secures_nothing_and_one_secured_is_let_go() {
    let mut pane = PromptingPane::with_the_keyboard();
    pane.prompt(true);

    pane.follow_prompts(false);
    let while_off = pane.is_secure();
    pane.prompt(false);
    pane.prompt(true);
    let at_a_later_prompt = pane.is_secure();
    pane.follow_prompts(true);

    assert_eq!((while_off, at_a_later_prompt), (false, false));
    assert!(pane.is_secure());
}

#[test]
fn a_program_that_ends_at_its_prompt_lets_the_keyboard_go() {
    let mut pane = PromptingPane::with_the_keyboard();
    pane.prompt(true);

    pane.hear(SessionUpdate::Exited(Some(ProgramExit::Code(1))));

    assert!(!pane.is_secure());
}

#[test]
fn a_pane_closed_with_its_window_at_a_prompt_lets_the_keyboard_go() {
    let mut pane = PromptingPane::with_the_keyboard();
    pane.prompt(true);
    let cx = &mut pane.0.pane.cx;

    pane.0
        .pane
        .window
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    // The test platform holds on to the window in front until another is.
    let another = cx.add_window(|_, _| gpui::Empty);
    another
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();

    assert!(!pane.is_secure());
}

#[test]
fn quitting_at_a_prompt_lets_the_keyboard_go() {
    let mut pane = PromptingPane::with_the_keyboard();
    pane.prompt(true);

    pane.0.pane.cx.quit();

    assert!(!pane.is_secure());
}

#[cfg(target_os = "macos")]
#[test]
fn toggle_secure_input_turns_it_either_way_and_the_next_prompt_sets_it_outright() {
    let mut pane = PromptingPane::with_the_keyboard();
    super::mouse_settings::configure(&mut pane.0, |settings| {
        let applied = settings.keybinds.apply("ctrl+s=toggle_secure_input");
        assert!(applied.is_some());
    });

    let mut states = Vec::new();
    for _ in 0..3 {
        pane.0.visual.simulate_keystrokes("ctrl-s");
        states.push(pane.is_secure());
    }
    pane.prompt(true);
    states.push(pane.is_secure());
    pane.prompt(false);
    states.push(pane.is_secure());

    assert_eq!(states, [true, false, true, true, false]);
}
