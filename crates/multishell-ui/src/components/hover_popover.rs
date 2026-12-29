//! A card under the control the pointer is on: up at once, and down a moment
//! after the pointer has left both.

use std::time::Duration;

use gpui::{AnyElement, App, Context, Div, ElementId, Stateful, Task, Window, prelude::*};

use crate::components::popover::{PopoverColors, popover_card, under_its_trigger};

/// Long enough to cross the gap between the trigger and its card.
const HIDE_DELAY: Duration = Duration::from_millis(250);

type Content = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct HoverPopover {
    id: ElementId,
    trigger: Stateful<Div>,
    content: Content,
    colors: PopoverColors,
}

impl HoverPopover {
    /// `id` keys the pointer's state, unique among the trigger's siblings. `content` is
    /// built on each draw while its card is up.
    pub fn new(
        id: impl Into<ElementId>,
        trigger: Stateful<Div>,
        content: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
        colors: PopoverColors,
    ) -> HoverPopover {
        HoverPopover {
            id: id.into(),
            trigger,
            content: Box::new(content),
            colors,
        }
    }
}

/// Two claims, as the trigger may hear the pointer leave before the card hears
/// it come or after.
#[derive(Default)]
struct PointerPlace {
    is_over_trigger: bool,
    is_over_card: bool,
    is_card_up: bool,
    hiding: Option<Task<()>>,
}

impl PointerPlace {
    fn moved_over_trigger(&mut self, is_over: bool, cx: &mut Context<PointerPlace>) {
        self.is_over_trigger = is_over;
        self.follow(cx);
    }

    fn moved_over_card(&mut self, is_over: bool, cx: &mut Context<PointerPlace>) {
        self.is_over_card = is_over;
        self.follow(cx);
    }

    fn follow(&mut self, cx: &mut Context<PointerPlace>) {
        if self.is_over_trigger || self.is_over_card {
            self.hiding = None;
            if !self.is_card_up {
                self.is_card_up = true;
                cx.notify();
            }
        } else if self.is_card_up {
            self.hiding = Some(cx.spawn(async move |place, cx| {
                cx.background_executor().timer(HIDE_DELAY).await;
                let _gone = place.update(cx, |place, cx| place.take_card_down(cx));
            }));
        }
    }

    fn take_card_down(&mut self, cx: &mut Context<PointerPlace>) {
        self.is_card_up = false;
        self.is_over_card = false;
        self.hiding = None;
        cx.notify();
    }
}

impl RenderOnce for HoverPopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let place = window.use_keyed_state(self.id, cx, |_, _| PointerPlace::default());
        let card = place.read(cx).is_card_up.then(|| {
            let (over_card, pressed_elsewhere) = (place.clone(), place.clone());
            under_its_trigger(
                popover_card(self.colors)
                    .id("hover-popover")
                    .occlude()
                    .on_hover(move |is_over, _, cx| {
                        over_card.update(cx, |place, cx| place.moved_over_card(*is_over, cx));
                    })
                    .on_mouse_down_out(move |_, _, cx| {
                        pressed_elsewhere.update(cx, PointerPlace::take_card_down);
                    })
                    .child((self.content)(window, cx)),
                self.colors,
            )
        });
        self.trigger
            .relative()
            .on_hover(move |is_over, _, cx| {
                place.update(cx, |place, cx| place.moved_over_trigger(*is_over, cx));
            })
            .children(card)
    }
}
