//! Every alert and question the app raises, one up in a window at a time and
//! the rest waiting behind it: off macOS a second would replace the first.

use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AsyncApp, Global, PromptButton, PromptLevel, Subscription, Window,
    WindowId,
};
use tokio::sync::oneshot;

use crate::alert_words::AlertWords;
use crate::platform::{dismiss_alert, redden_alert};
use crate::presentations::{Presentation, PresentationKind};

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

    fn show(&self, window: &mut Window, cx: &mut App) -> PromptAnswer {
        let AlertWords { title, message } = &self.words;
        let answer = window.prompt(self.level, title, Some(message), &self.buttons, cx);
        if self.is_destructive {
            let others = self.buttons.iter().filter(|button| !button.is_cancel());
            let red = others.map(|button| button.label().to_string()).collect();
            redden_alert(title, red, cx);
        }
        Box::pin(async move { answer.await.ok() })
    }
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
    withdraw: Option<oneshot::Sender<()>>,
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

enum Turn {
    Up(PromptAnswer),
    Waiting(oneshot::Receiver<()>),
}

/// The index of the button chosen, or `None` where it was withdrawn or its
/// window closed. It stays up though the caller drops the answer.
pub(crate) fn raise(
    prompt: Prompt,
    window: &mut Window,
    cx: &mut App,
) -> (PromptId, impl Future<Output = Option<usize>> + use<>) {
    let prompt = Rc::new(prompt);
    let handle = window.window_handle();
    let (withdraw, withdrawn) = oneshot::channel();
    let (id, waiting) = enlist(prompt.clone(), handle.window_id(), withdraw, cx);
    let turn = match waiting {
        Some(waiting) => Turn::Waiting(waiting),
        None => Turn::Up(prompt.show(window, cx)),
    };
    let (answered, answer) = oneshot::channel();
    cx.spawn(async move |cx| {
        let chosen = until_answered(&prompt, turn, withdrawn, handle, cx).await;
        cx.update(|cx| leave(id, cx));
        let _asker_gone = answered.send(chosen);
    })
    .detach();
    (id, async move { answer.await.ok().flatten() })
}

async fn until_answered(
    prompt: &Prompt,
    turn: Turn,
    mut withdrawn: oneshot::Receiver<()>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Option<usize> {
    let answer = match turn {
        Turn::Up(answer) => answer,
        Turn::Waiting(turn) => {
            tokio::select! {
                biased;
                _ = &mut withdrawn => return None,
                came = turn => came.ok()?,
            }
            window
                .update(cx, |_, window, cx| prompt.show(window, cx))
                .ok()?
        }
    };
    tokio::select! {
        biased;
        chosen = answer => chosen,
        _ = withdrawn => {
            dismiss_alert(&prompt.words.title, prompt.dismissing_button(), cx);
            None
        }
    }
}

/// What it waits on where another is up in its window.
fn enlist(
    prompt: Rc<Prompt>,
    window: WindowId,
    withdraw: oneshot::Sender<()>,
    cx: &mut App,
) -> (PromptId, Option<oneshot::Receiver<()>>) {
    if !cx.has_global::<Prompts>() {
        let window_closings = cx.on_window_closed(withdraw_all_in);
        cx.set_global(Prompts {
            _window_closings: Some(window_closings),
            ..Prompts::default()
        });
    }
    let prompts = cx.global_mut::<Prompts>();
    prompts.last_id += 1;
    let id = PromptId(prompts.last_id);
    let is_behind_another = prompts.raised.iter().any(|raised| raised.window == window);
    let (show, waiting) = is_behind_another.then(oneshot::channel).unzip();
    prompts.raised.push(Raised {
        id,
        window,
        prompt,
        withdraw: Some(withdraw),
        show,
    });
    (id, waiting)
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
pub(crate) fn raised(cx: &App) -> impl Iterator<Item = (PromptId, Presentation)> + use<'_> {
    let prompts = cx.try_global::<Prompts>();
    let raised = prompts.map_or(&[][..], |prompts| &prompts.raised);
    raised
        .iter()
        .filter(|raised| raised.withdraw.is_some())
        .map(|raised| {
            let kind = raised.prompt.kind;
            let alert = (kind == PresentationKind::Alert).then(|| raised.prompt.words.clone());
            (raised.id, Presentation { kind, alert })
        })
}

/// Takes it down, answered by its Cancel.
pub(crate) fn withdraw(id: PromptId, cx: &mut App) {
    let raised = cx.global_mut::<Prompts>().raised.iter_mut();
    let withdrawn = raised
        .filter(|raised| raised.id == id)
        .find_map(|raised| raised.withdraw.take());
    if let Some(withdraw) = withdrawn {
        let _answered_meanwhile = withdraw.send(());
    }
}

fn withdraw_all_in(cx: &mut App, closed: WindowId) {
    let raised = cx.global::<Prompts>().raised.iter();
    let in_it: Vec<PromptId> = raised
        .filter(|raised| raised.window == closed)
        .map(|raised| raised.id)
        .collect();
    for id in in_it {
        withdraw(id, cx);
    }
}
