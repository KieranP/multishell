//! Every alert and question the app raises, one up in a window at a time and
//! the rest waiting behind it: off macOS a second would replace the first.

use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AsyncApp, Global, PromptButton, PromptLevel, Subscription, Window,
    WindowId,
};
#[cfg(all(target_os = "macos", not(test)))]
use multishell_platform::RaisedAlert;
#[cfg(any(target_os = "linux", test))]
use multishell_ui::components::drawn_alert::RaisedAlert;
use multishell_ui::components::pointer_exit::pointer_left_for_a_system_window;
use tokio::sync::oneshot;

use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::presentations::{Presentation, PresentationKind};
use crate::workspace::workspace_window;

pub(crate) struct Prompt {
    pub(crate) kind: PresentationKind,
    pub(crate) level: PromptLevel,
    pub(crate) words: AlertWords,
    /// A question has a Cancel. An alert with none is put away by its first.
    pub(crate) buttons: Vec<PromptButton>,
    /// Each button but Cancel removes something or ends what runs, so is red.
    pub(crate) is_destructive: bool,
}

impl Prompt {
    fn dismissing_button(&self) -> usize {
        self.buttons
            .iter()
            .position(PromptButton::is_cancel)
            .unwrap_or_default()
    }

    fn show(&self, window: &mut Window, cx: &mut App) -> ShownPrompt {
        let AlertWords { title, message } = &self.words;
        let answer = window.prompt(self.level, title, Some(message), &self.buttons, cx);
        let alert = RaisedAlert::over(window, title);
        if self.is_destructive {
            let others = self.buttons.iter().filter(|button| !button.is_cancel());
            let red = others.map(|button| button.label().to_string()).collect();
            alert.redden(red, cx);
        }
        if !window.has_active_prompt() {
            pointer_left_for_a_system_window(window, cx);
        }
        ShownPrompt {
            answer: Box::pin(async move { answer.await.ok() }),
            alert,
        }
    }
}

struct ShownPrompt {
    answer: PromptAnswer,
    alert: RaisedAlert,
}

/// `None` where its window went first.
type PromptAnswer = std::pin::Pin<Box<dyn Future<Output = Option<usize>>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PromptId(u64);

struct Raised {
    id: PromptId,
    window: WindowId,
    prompt: Rc<Prompt>,
    /// Taken once it is withdrawn, so it is not listed while it goes.
    interrupt: Option<oneshot::Sender<Interruption>>,
    /// Held while it waits behind another in its window.
    show: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
struct Prompts {
    raised: Vec<Raised>,
    last_id: u64,
    _window_closings: Option<Subscription>,
}

impl Global for Prompts {}

/// Where a prompt stands, and what reaches it there.
struct Place {
    window: AnyWindowHandle,
    turn: Turn,
    interrupted: oneshot::Receiver<Interruption>,
}

enum Turn {
    Up(ShownPrompt),
    Next,
    Waiting(oneshot::Receiver<()>),
}

/// What ends a prompt's stay in its window but an answer.
enum Interruption {
    Withdrawn,
    /// Its window closed, and it goes over another.
    Moved(Place),
}

/// The index of the button chosen, or `None` where it was withdrawn, as a question is when its
/// window closes. It stays up though the caller drops the answer.
pub(crate) fn raise(
    prompt: Prompt,
    window: &mut Window,
    cx: &mut App,
) -> (PromptId, impl Future<Output = Option<usize>> + use<>) {
    let prompt = Rc::new(prompt);
    let (id, mut place) = enlist(prompt.clone(), window.window_handle(), cx);
    if matches!(place.turn, Turn::Next) {
        place.turn = Turn::Up(prompt.show(window, cx));
    }
    let (answered, answer) = oneshot::channel();
    cx.spawn(async move |cx| {
        let (chosen, last_over) = until_answered(&prompt, place, cx).await;
        cx.update(|cx| leave(id, cx));
        // GPUI redraws a window its alert has left only where the keyboard goes back to something.
        let _closed = last_over.update(cx, |_, window, _| window.refresh());
        let _asker_gone = answered.send(chosen);
    })
    .detach();
    (id, async move { answer.await.ok().flatten() })
}

/// The button chosen, and the window it was last over.
async fn until_answered(
    prompt: &Prompt,
    mut place: Place,
    cx: &mut AsyncApp,
) -> (Option<usize>, AnyWindowHandle) {
    loop {
        let window = place.window;
        match answered_at(place, prompt, cx).await {
            Ok(chosen) => return (Some(chosen), window),
            Err(Interruption::Withdrawn) => return (None, window),
            Err(Interruption::Moved(next)) => place = next,
        }
    }
}

async fn answered_at(
    place: Place,
    prompt: &Prompt,
    cx: &mut AsyncApp,
) -> Result<usize, Interruption> {
    let Place {
        window,
        turn,
        mut interrupted,
    } = place;
    let ShownPrompt { answer, alert } = match turn {
        Turn::Up(shown) => shown,
        Turn::Next => show_over(window, prompt, cx)?,
        Turn::Waiting(turn) => {
            tokio::select! {
                biased;
                interruption = &mut interrupted => {
                    return Err(interruption.unwrap_or(Interruption::Withdrawn));
                }
                came = turn => came.map_err(|_| Interruption::Withdrawn)?,
            }
            show_over(window, prompt, cx)?
        }
    };
    tokio::select! {
        biased;
        chosen = answer => match chosen {
            Some(chosen) => Ok(chosen),
            // A drawn alert goes unanswered with its window, which may have moved it.
            None => Err(interrupted.try_recv().unwrap_or(Interruption::Withdrawn)),
        },
        interruption = &mut interrupted => {
            alert.dismiss(prompt.dismissing_button(), cx);
            Err(interruption.unwrap_or(Interruption::Withdrawn))
        }
    }
}

fn show_over(
    window: AnyWindowHandle,
    prompt: &Prompt,
    cx: &mut AsyncApp,
) -> Result<ShownPrompt, Interruption> {
    window
        .update(cx, |_, window, cx| prompt.show(window, cx))
        .map_err(|_| Interruption::Withdrawn)
}

fn enlist(prompt: Rc<Prompt>, window: AnyWindowHandle, cx: &mut App) -> (PromptId, Place) {
    if !cx.has_global::<Prompts>() {
        let window_closings = cx.on_window_closed(clear_closed_window);
        cx.set_global(Prompts {
            _window_closings: Some(window_closings),
            ..Prompts::default()
        });
    }
    let prompts = cx.global_mut::<Prompts>();
    prompts.last_id += 1;
    let id = PromptId(prompts.last_id);
    (id, prompts.place_over(window, id, prompt))
}

impl Prompts {
    /// Behind any other there.
    fn place_over(&mut self, window: AnyWindowHandle, id: PromptId, prompt: Rc<Prompt>) -> Place {
        let window_id = window.window_id();
        let is_behind_another = self.raised.iter().any(|raised| raised.window == window_id);
        let (show, waiting) = is_behind_another.then(oneshot::channel).unzip();
        let (interrupt, interrupted) = oneshot::channel();
        self.raised.push(Raised {
            id,
            window: window_id,
            prompt,
            interrupt: Some(interrupt),
            show,
        });
        Place {
            window,
            turn: waiting.map_or(Turn::Next, Turn::Waiting),
            interrupted,
        }
    }
}

/// The next in its window comes up, where it was the one in front.
fn leave(id: PromptId, cx: &mut App) {
    let prompts = cx.global_mut::<Prompts>();
    let Some(position) = prompts.raised.iter().position(|raised| raised.id == id) else {
        return;
    };
    let left = prompts.raised.remove(position);
    let front = prompts
        .raised
        .iter_mut()
        .find(|raised| raised.window == left.window);
    if let Some(show) = front.and_then(|front| front.show.take()) {
        let _withdrawn_meanwhile = show.send(());
    }
}

/// Each not yet answered, oldest first: the one in front of its window comes
/// before those behind it. Only an alert gives its words.
pub(super) fn raised(cx: &App) -> impl Iterator<Item = (PromptId, Presentation)> + use<'_> {
    let prompts = cx.try_global::<Prompts>();
    let raised = prompts.map_or(&[][..], |prompts| &prompts.raised);
    raised
        .iter()
        .filter(|raised| raised.interrupt.is_some())
        .map(|raised| {
            let kind = raised.prompt.kind;
            let alert = (kind == PresentationKind::Alert).then(|| raised.prompt.words.clone());
            (raised.id, Presentation { kind, alert })
        })
}

/// Of the alert or question up in the window.
pub(crate) fn title_over(window: WindowId, cx: &App) -> Option<String> {
    let raised = cx.try_global::<Prompts>()?.raised.iter();
    raised
        .filter(|raised| raised.interrupt.is_some())
        .find(|raised| raised.window == window)
        .map(|raised| raised.prompt.words.title.clone())
}

/// Takes it down, answered by its Cancel.
pub(super) fn withdraw(id: PromptId, cx: &mut App) {
    let raised = cx.global_mut::<Prompts>().raised.iter_mut();
    let withdrawn = raised
        .filter(|raised| raised.id == id)
        .find_map(|raised| raised.interrupt.take());
    if let Some(interrupt) = withdrawn {
        let _answered_meanwhile = interrupt.send(Interruption::Withdrawn);
    }
}

/// A question goes with its window. An alert goes over the workspace window,
/// or nothing would show it.
fn clear_closed_window(cx: &mut App, closed: WindowId) {
    let workspace = workspace_window(cx).map(AnyWindowHandle::from);
    let prompts = cx.global_mut::<Prompts>();
    let over_it: Vec<Raised> = prompts
        .raised
        .extract_if(.., |raised| raised.window == closed)
        .collect();
    for raised in over_it {
        let Some(interrupt) = raised.interrupt else {
            continue;
        };
        let interruption = match workspace {
            Some(workspace) if raised.prompt.kind == PresentationKind::Alert => {
                Interruption::Moved(prompts.place_over(workspace, raised.id, raised.prompt))
            }
            _ => Interruption::Withdrawn,
        };
        let _answered_meanwhile = interrupt.send(interruption);
    }
}
