//! A page's foot: the agent picker and Send, what the last Send did, or that
//! there is nobody to send to. A view of its own, so an agent's state change
//! redraws it and not the page. See Docs/design/services/send-feedback.md.

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FontWeight, Hsla, SharedString, Stateful,
    Task, Window, div, prelude::*, px,
};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::CiRunStatus;

use super::handoff_state::{HandoffState, miss_on, pick_recipient, picked_recipient};
use super::recipients::{HandoffRecipient, ListedRecipient, handoff_recipients};
use crate::agents::{ELAPSED_TICK, PaneMark, pane_mark, redraw_every};
use crate::appearance::Appearance;
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuButton, MenuPlacement, context_menu,
};
use crate::components::filled_button::{FilledButtonColors, filled_button, filled_button_width};
use crate::components::pop_up_button::{PopUpButtonColors, pop_up_button, pop_up_button_width};
use crate::components::screen_reader::read_text;
use crate::components::tooltip::WithTooltip;
use crate::files_panel::PanelPage;
use crate::metrics::{HAIRLINE_THICKNESS, PANEL_FOOTER_HEIGHT, PANEL_SIDE_INSET};
use crate::services::ci_run_glyph;
use crate::tabs::OpenPanes;
use crate::text_width::{TextFace, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const ITEM_GAP: f32 = 8.0;
const MISS_TOP_INSET: f32 = 10.0;

/// What the page has for its foot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SendOffer {
    /// The page lists nothing Send could carry, so it has no foot.
    Nothing,
    /// What a Send under way is doing before its paste.
    Reading(String),
    /// What its last Send did, while there is nothing more to send.
    Sent(String),
    /// What Send would carry, in words; `None` turns Send off.
    ToSend(Option<String>),
}

/// The user's Send, to the pane the picker showed and no other.
pub(crate) struct SendAsked(pub(crate) HandoffRecipient);

pub(crate) struct SendFoot {
    page: PanelPage,
    offer_in: fn(&WorktreeId, &App) -> SendOffer,
    panes: Entity<OpenPanes>,
    worktree: Option<WorktreeId>,
    width: f32,
    /// The open picker's, which keeps its "working for 6m" current.
    open_menu: Option<Task<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum FootContent {
    Reading(String),
    Sent(String),
    NoAgent,
    Ready {
        picked: ListedRecipient,
        recipients: Vec<ListedRecipient>,
        to_send: Option<String>,
    },
}

impl EventEmitter<SendAsked> for SendFoot {}

impl SendFoot {
    pub(crate) fn new(
        page: PanelPage,
        offer_in: fn(&WorktreeId, &App) -> SendOffer,
        panes: Entity<OpenPanes>,
        cx: &mut Context<SendFoot>,
    ) -> SendFoot {
        cx.observe(&panes, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<HandoffState>(|_, cx| cx.notify())
            .detach();
        SendFoot {
            page,
            offer_in,
            panes,
            worktree: None,
            width: 0.0,
            open_menu: None,
        }
    }

    /// Told by the page as it draws.
    pub(crate) fn place(&mut self, worktree: &WorktreeId, width: f32) {
        self.width = width;
        if self.worktree.as_ref() != Some(worktree) {
            self.worktree = Some(worktree.clone());
            self.open_menu = None;
        }
    }

    pub(super) fn content(&self, cx: &App) -> Option<FootContent> {
        let worktree = self.worktree.as_ref()?;
        let to_send = match (self.offer_in)(worktree, cx) {
            SendOffer::Nothing => return None,
            SendOffer::Reading(reading) => return Some(FootContent::Reading(reading)),
            SendOffer::Sent(summary) => return Some(FootContent::Sent(summary)),
            SendOffer::ToSend(to_send) => to_send,
        };
        let recipients = handoff_recipients(worktree, self.panes.read(cx), cx);
        Some(match picked_recipient(&recipients, worktree, cx) {
            Some(picked) => FootContent::Ready {
                picked: picked.clone(),
                recipients,
                to_send,
            },
            None => FootContent::NoAgent,
        })
    }

    fn toggle_menu(&mut self, cx: &mut Context<SendFoot>) {
        self.open_menu = match self.open_menu {
            Some(_) => None,
            None => Some(redraw_every(ELAPSED_TICK, cx)),
        };
        cx.notify();
    }

    fn menu(
        &self,
        picked: &ListedRecipient,
        recipients: &[ListedRecipient],
        look: &FootLook,
        cx: &Context<SendFoot>,
    ) -> AnyElement {
        let colors = ContextMenuColors::of(look.theme);
        let now = Instant::now();
        let items = recipients.iter().map(|listed| {
            let HandoffRecipient { pane, worktree, .. } = listed.recipient.clone();
            let pick = cx.listener(move |foot, _, _, cx| {
                foot.open_menu = None;
                pick_recipient(&worktree, pane, cx);
                cx.notify();
            });
            let is_picked = pane == picked.recipient.pane;
            ContextMenuItem::new(listed.menu_text(now), pick)
                .with_check(is_picked, look.mark_size, colors.text)
                .with_icon(look.mark_of(listed, colors.text))
        });
        let dismiss = cx.listener(|foot, _: &(), _, cx| {
            foot.open_menu = None;
            cx.notify();
        });
        context_menu(
            MenuPlacement::Above,
            items.collect(),
            colors,
            look.text_size,
            move |window, cx| dismiss(&(), window, cx),
        )
    }

    /// "Send to", dropped where the panel is too narrow, the picker and Send.
    fn ready_row(
        &self,
        picked: &ListedRecipient,
        recipients: &[ListedRecipient],
        to_send: Option<String>,
        look: &FootLook,
        window: &Window,
        cx: &Context<SendFoot>,
    ) -> Div {
        let name = picked.recipient.agent_name.clone();
        let width_of = line_width_in(window, look.ui_font_family.clone());
        let face = TextFace::Interface(FontWeight::NORMAL);
        let width_of = |text: &str| width_of(text, face, look.text_size);
        let picker_width = pop_up_button_width(width_of(&name), look.mark_size).ceil();
        let label = t!("handoff-send-to");
        let shows_label = fits_in_row(
            &[
                width_of(&label),
                picker_width,
                filled_button_width(width_of(&t!("handoff-send"))),
            ],
            self.width,
        );
        let menu = self.open_menu.as_ref().map(|_| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .debug_selector(|| "send-foot-recipients".to_owned())
                .child(self.menu(picked, recipients, look, cx))
        });
        let picker = pop_up_button(
            "send-foot-picker",
            t!("handoff-recipient-menu"),
            name,
            Some(look.mark_of(picked, look.text)),
            PopUpButtonColors {
                background: look.fill,
                border: look.border,
                text: look.text,
                chevron: look.secondary,
            },
        )
        .debug_selector(|| "send-foot-picker".to_owned())
        .on_menu_press(cx.listener(|foot, _, _, cx| foot.toggle_menu(cx)))
        .children(menu);
        let recipient = picked.recipient.clone();
        let send = send_button(to_send.is_none(), look).when_some(to_send, |button, to_send| {
            let spoken = format!("{}, {to_send}", t!("handoff-send"));
            button
                .aria_label(SharedString::from(spoken))
                .with_tooltip(to_send)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(SendAsked(recipient.clone()))))
        });
        row()
            .children(shows_label.then(|| {
                read_text("send-foot-label", label)
                    .flex_none()
                    .debug_selector(|| "send-foot-label".to_owned())
                    .text_color(look.secondary)
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().flex_1().max_w(px(picker_width)).child(picker)),
            )
            .child(send)
    }
}

/// Whether the items fit the foot, its insets and the gaps between them.
fn fits_in_row(item_widths: &[f32], width: f32) -> bool {
    let gaps = ITEM_GAP * item_widths.len().saturating_sub(1) as f32;
    let items: f32 = item_widths.iter().sum();
    items + gaps + PANEL_SIDE_INSET * 2.0 <= width
}

struct FootLook {
    theme: &'static Theme,
    ui_font_family: SharedString,
    text_size: f32,
    mark_size: f32,
    reading_size: f32,
    background: Hsla,
    fill: Hsla,
    border: Hsla,
    text: Hsla,
    secondary: Hsla,
    attention: Hsla,
}

impl FootLook {
    fn of(appearance: &Appearance) -> FootLook {
        let theme = appearance.theme;
        let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
        FootLook {
            theme,
            ui_font_family: appearance.ui_font_family.clone(),
            text_size: appearance.metrics.secondary(),
            mark_size: appearance.metrics.pane_glyph_size(),
            reading_size: appearance.metrics.service_page_row_glyph_size(),
            background: color(InterfaceColorKey::Background),
            fill: color(InterfaceColorKey::Fill),
            border: color(InterfaceColorKey::Border),
            text: color(InterfaceColorKey::Text),
            secondary: color(InterfaceColorKey::TextSecondary),
            attention: theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
        }
    }

    fn mark_of(&self, listed: &ListedRecipient, plain: Hsla) -> AnyElement {
        let agent = listed.recipient.agent_id.as_str();
        pane_mark(PaneMark::Agent(agent), self.mark_size, plain, self.theme)
    }
}

fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .h(px(PANEL_FOOTER_HEIGHT))
        .whitespace_nowrap()
}

fn said(text: String, look: &FootLook) -> Stateful<Div> {
    read_text("send-foot-said", text)
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(look.secondary)
}

fn send_button(is_disabled: bool, look: &FootLook) -> Stateful<Div> {
    let colors = FilledButtonColors {
        fill: look.attention,
        text: look.background,
    };
    let label = t!("handoff-send");
    filled_button("send-foot-send", label, colors, look.text_size, is_disabled)
}

impl Render for SendFoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = FootLook::of(cx.global::<Appearance>());
        let worktree = self.worktree.as_ref();
        let miss = worktree.and_then(|it| miss_on(self.page, it, cx));
        let miss = miss.map(|miss| {
            read_text("send-foot-miss", miss.to_owned())
                .debug_selector(|| "send-foot-miss".to_owned())
                .pt(px(MISS_TOP_INSET))
                .text_color(look.attention)
        });
        let content = self.content(cx);
        if !matches!(content, Some(FootContent::Ready { .. })) {
            self.open_menu = None;
        }
        let Some(content) = content else {
            return div().id("send-foot");
        };
        let row = match content {
            FootContent::Reading(reading) => {
                let glyph = ci_run_glyph(CiRunStatus::Running, look.theme, look.reading_size);
                row()
                    .child(div().flex_none().child(glyph))
                    .child(said(reading, &look))
                    .child(send_button(true, &look))
            }
            FootContent::Sent(summary) => row().child(said(summary, &look)),
            FootContent::NoAgent => row()
                .child(said(t!("handoff-no-agent"), &look))
                .child(send_button(true, &look)),
            FootContent::Ready {
                picked,
                recipients,
                to_send,
            } => self.ready_row(&picked, &recipients, to_send, &look, window, cx),
        };
        div()
            .id("send-foot")
            .flex_none()
            .flex()
            .flex_col()
            .px(px(PANEL_SIDE_INSET))
            .border_t(px(HAIRLINE_THICKNESS))
            .border_color(look.border)
            .text_size(px(look.text_size))
            .children(miss)
            .child(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_to_is_dropped_where_its_row_would_not_fit_whole() {
        let items = [50.0, 100.0, 50.0];
        let needed = 200.0 + ITEM_GAP * 2.0 + PANEL_SIDE_INSET * 2.0;

        assert!(fits_in_row(&items, needed));
        assert!(!fits_in_row(&items, needed - 0.5));
    }
}
