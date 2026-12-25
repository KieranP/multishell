use gpui::{Entity, Modifiers};
use multishell_core::shared::layout::SplitAxis;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::tooltip::TOOLTIP_SELECTOR;
use multishell_ui::metrics::Metrics;
use multishell_ui::nodes_for_test::SpokenNodes;

use super::*;
use crate::clicks_for_test::click;
use crate::debug_tools::{count_window_draws, window_draws};
use crate::handoff::handoff_state::{
    forget_handoffs_but, forget_miss, miss_on, note_miss, note_pane_focused,
};
use crate::handoff::send_foot::{FootContent, SendFoot};
use crate::review_comments::clear_sent_comments;
use crate::workspace_state::{change, saved_workspace};

impl Sending {
    pub(crate) fn visual(&self) -> VisualTestContext {
        let visual = VisualTestContext::from_window(self.window.into(), &self.cx);
        visual.run_until_parked();
        visual
    }

    fn foot(&mut self) -> Entity<SendFoot> {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace.files_panel().read(cx).review_foot_for_test()
            })
            .unwrap()
    }

    fn content(&mut self) -> FootContent {
        self.cx.run_until_parked();
        let foot = self.foot();
        self.cx.update(|cx| foot.read(cx).content(cx)).unwrap()
    }

    pub(crate) fn is_drawn(&self, selector: &'static str) -> bool {
        self.visual().debug_bounds(selector).is_some()
    }

    pub(crate) fn click(&self, selector: &'static str) {
        click(selector, &mut self.visual());
    }

    pub(crate) fn until(&mut self, is_so: impl Fn(&mut Sending) -> bool) {
        let happened = poll_until(Duration::from_secs(10), || {
            self.cx.run_until_parked();
            is_so(self)
        });
        assert!(happened);
    }

    fn print(&mut self, output: &str) {
        let printed = SessionUpdate::Output(output.as_bytes().to_vec());
        let pane = self.pane;
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| pane.apply_for_test(vec![printed], cx));
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn picked(&mut self) -> Option<PaneId> {
        match self.content() {
            FootContent::Ready { picked, .. } => Some(picked.recipient.pane),
            _ => None,
        }
    }

    fn add_comment(&mut self, text: &str) {
        let comment = comment_saying(text);
        self.cx.update(|cx| {
            change_comments(&WorktreeId::new(REPOSITORY), cx, |it| it.push(comment));
        });
    }

    fn rows_drawn(&mut self) -> usize {
        self.cx.run_until_parked();
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace
                    .files_panel()
                    .read(cx)
                    .review_rows_drawn_for_test(cx)
            })
            .unwrap()
    }

    /// A second pane of the tab, at `agent`'s prompt and not yet focused.
    fn split_for(&mut self, agent: &str) -> (PaneId, DaemonSession) {
        let first = self.pane;
        self.cx.update(|cx| {
            change(cx, |store| {
                let tab = store.workspace().tab_owning(first).unwrap().id;
                store.split_focused_pane(tab, SplitAxis::Horizontal);
                store.focus_session(first);
            });
        });
        self.cx.run_until_parked();
        let second = self.cx.update(|cx| {
            let mut sessions = saved_workspace(cx).unwrap().sessions.iter();
            sessions.find(|it| it.id != first).unwrap().id
        });
        let session = DaemonSession::open();
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(second).unwrap().clone();
                pane.update(cx, |pane, cx| session.show_in(pane, cx));
            })
            .unwrap();
        self.pane = second;
        self.run_agent(Some(agent));
        self.pane = first;
        (second, session)
    }
}

#[test]
fn send_at_the_pages_foot_says_what_went_and_to_whom_until_another_comment_is_written() {
    let mut sending = one_comment_for("claude");
    let FootContent::Ready { to_send, .. } = sending.content() else {
        panic!("no picker");
    };
    assert_eq!(to_send.as_deref(), Some("1 comment to send"));

    sending.click("send-foot-send");
    sending.until(|it| it.picked().is_none());

    let summary = FootContent::Sent("1 comment sent to Claude Code".to_owned());
    assert_eq!(sending.content(), summary);
    assert!(!sending.is_drawn("send-foot-send"));
    assert!(sending.session.echoed_through(".md ").contains("@/"));

    sending.add_comment("And this.");
    assert!(sending.picked().is_some());
    sending.cx.update(|cx| {
        change_comments(&WorktreeId::new(REPOSITORY), cx, |it| {
            it.retain(|it| !it.is_pending())
        });
    });
    assert!(sending.picked().is_some());
}

#[test]
fn clearing_the_sent_comments_ends_what_the_foot_says_of_them() {
    let mut sending = one_comment_for("claude");
    assert_eq!(sending.send(), Ok(1));
    assert_eq!(sending.picked(), None);

    sending
        .cx
        .update(|cx| clear_sent_comments(&WorktreeId::new(REPOSITORY), cx));

    let FootContent::Ready { to_send, .. } = sending.content() else {
        panic!("no picker");
    };
    assert_eq!(to_send, None);
    sending.click("send-foot-send");
    assert_eq!(sending.notes().len(), 1);
}

#[test]
fn a_worktree_with_no_agent_says_so_and_its_send_sends_nothing() {
    let mut sending = one_comment_for("claude");

    sending.run_agent(None);

    assert_eq!(sending.content(), FootContent::NoAgent);
    assert!(!sending.is_drawn("send-foot-picker"));
    let mut visual = sending.visual();
    let said = visual.debug_bounds("send-foot-said").unwrap().center();
    visual.simulate_mouse_move(said, None, Modifiers::none());
    visual.executor().advance_clock(Duration::from_secs(2));
    visual.run_until_parked();
    assert!(visual.debug_bounds(TOOLTIP_SELECTOR).is_some());
    sending.click("send-foot-send");
    assert_eq!(sending.states(), [None]);
    assert_eq!(sending.notes(), Vec::<PathBuf>::new());
}

#[test]
fn the_picker_starts_on_the_agent_focused_last_and_sends_to_the_one_picked_from_it() {
    let mut sending = one_comment_for("claude");
    let first = sending.pane;
    let (second, session) = sending.split_for("codex");
    sending.cx.update(|cx| {
        note_pane_focused(first, cx);
        note_pane_focused(second, cx);
    });
    assert_eq!(sending.picked(), Some(second));
    sending.cx.update(|cx| note_pane_focused(first, cx));
    assert_eq!(sending.picked(), Some(first));

    let FootContent::Ready { recipients, .. } = sending.content() else {
        panic!("no picker");
    };
    let places = recipients.iter().map(|it| it.recipient.pane);
    let item = places.into_iter().position(|it| it == second).unwrap();
    sending.click("send-foot-picker");
    sending.click(["context-menu-item 0", "context-menu-item 1"][item]);

    assert_eq!(sending.picked(), Some(second));
    assert!(!sending.is_drawn("context-menu-item 0"));
    sending.cx.update(|cx| note_pane_focused(first, cx));
    sending.click("send-foot-send");
    sending.until(|it| it.states() == [Some("Codex".to_owned())]);
    assert!(
        session
            .echoed_through(".md ")
            .contains("Address the review comments in /")
    );
}

#[test]
fn a_send_whose_pane_took_no_paste_says_so_until_the_next_pick() {
    let mut sending = one_comment_for("claude");
    sending.session.lose_connection();

    sending.click("send-foot-send");
    sending.until(|it| it.is_drawn("send-foot-miss"));

    let said = |sending: &mut Sending| {
        sending.cx.update(|cx| {
            miss_on(PanelPage::Review, &WorktreeId::new(REPOSITORY), cx).map(str::to_owned)
        })
    };
    assert_eq!(
        said(&mut sending).as_deref(),
        Some("Nothing was sent to Claude Code: its pane took no paste.")
    );
    assert_eq!(sending.states(), [None]);
    sending.click("send-foot-picker");
    sending.click("context-menu-item 0");
    assert_eq!(said(&mut sending), None);
    assert!(!sending.is_drawn("send-foot-miss"));
}

#[test]
fn a_send_to_a_pane_closed_since_the_picker_drew_says_so_and_goes_to_no_other() {
    let mut sending = one_comment_for("claude");
    let (_, _other) = sending.split_for("codex");
    let closed = sending.recipient();
    let pane = sending.pane;
    sending
        .cx
        .update(|cx| change(cx, |store| store.close_session(pane)));
    sending.cx.run_until_parked();

    sending
        .window
        .update(&mut sending.cx, |workspace, window, cx| {
            workspace.send_review_from_page(closed, window, cx);
        })
        .unwrap();
    sending.until(|it| it.is_drawn("send-foot-miss"));

    sending.cx.update(|cx| {
        assert_eq!(
            miss_on(PanelPage::Review, &WorktreeId::new(REPOSITORY), cx),
            Some("The pane picked has closed. Pick another.")
        );
    });
    assert_eq!(sending.states(), [None]);
}

#[test]
fn a_miss_on_one_page_is_not_said_on_another_and_goes_with_its_worktree() {
    let mut sending = one_comment_for("claude");
    let recipient = sending.recipient();
    let worktree = recipient.worktree.clone();
    sending.cx.update(|cx| {
        note_miss(
            &HandoffFailure::NotPasted,
            &recipient,
            PanelPage::Review,
            cx,
        );
        note_miss(
            &HandoffFailure::NotWritten(note_not_written(&"disk full")),
            &recipient,
            PanelPage::Changes,
            cx,
        );
        assert!(miss_on(PanelPage::Review, &worktree, cx).is_some());
        assert_eq!(miss_on(PanelPage::Changes, &worktree, cx), None);

        note_miss(
            &HandoffFailure::NotPasted,
            &recipient,
            PanelPage::Search,
            cx,
        );
        forget_miss(PanelPage::Search, &worktree, cx);
        assert_eq!(miss_on(PanelPage::Search, &worktree, cx), None);
        assert!(miss_on(PanelPage::Review, &worktree, cx).is_some());

        forget_handoffs_but(|_| false, cx);
        assert_eq!(miss_on(PanelPage::Review, &worktree, cx), None);

        let elsewhere = HandoffRecipient {
            worktree: WorktreeId::new("/repos/gone"),
            ..recipient
        };
        note_miss(
            &HandoffFailure::NotPasted,
            &elsewhere,
            PanelPage::Review,
            cx,
        );
        let gone = &elsewhere.worktree;
        assert_eq!(miss_on(PanelPage::Review, gone, cx), None);
    });
}

#[test]
fn an_agents_state_change_redraws_the_foot_and_none_of_the_pages_rows() {
    let mut sending = one_comment_for("claude");
    let drawn = sending.rows_drawn();
    assert!(drawn > 0);

    sending.run_agent(Some("codex"));

    assert_eq!(sending.rows_drawn(), drawn);
    let FootContent::Ready { picked, .. } = sending.content() else {
        panic!("no picker");
    };
    assert_eq!(picked.recipient.agent_name, "Codex");
    assert!(sending.is_drawn("review-file a.rs"));

    sending.add_comment("And this.");
    assert!(sending.rows_drawn() > drawn);
}

#[test]
fn an_agent_the_foot_offers_draws_no_frame_as_it_prints_in_a_tab_behind() {
    let mut sending = one_comment_for("claude");
    let repository = WorktreeId::new(&sending.repository);
    sending.cx.update(|cx| {
        change(cx, |store| {
            store.open_tab(&repository, None, None).unwrap();
        });
        count_window_draws(cx);
    });
    assert_eq!(sending.picked(), Some(sending.pane));
    sending.cx.run_until_parked();
    let before = sending.cx.update(|cx| window_draws(cx));

    sending.print("Working\r");

    assert_eq!(sending.cx.update(|cx| window_draws(cx)), before);
}

#[test]
fn the_open_picker_lists_over_its_button_and_closes_on_a_press_of_it() {
    let sending = one_comment_for("claude");
    sending.click("send-foot-picker");

    let mut visual = sending.visual();
    let item = visual.debug_bounds("context-menu-item 0").unwrap();
    let picker = visual.debug_bounds("send-foot-picker").unwrap();
    assert!(item.bottom() <= picker.top());

    sending.click("send-foot-picker");
    assert!(!sending.is_drawn("context-menu-item 0"));
}

#[test]
fn a_picker_whose_last_agent_left_while_open_is_shut_when_one_comes_back() {
    let mut sending = one_comment_for("claude");
    sending.click("send-foot-picker");
    assert!(sending.is_drawn("context-menu-item 0"));

    sending.run_agent(None);
    sending.run_agent(Some("claude"));

    assert!(sending.is_drawn("send-foot-picker"));
    assert!(!sending.is_drawn("context-menu-item 0"));
}

#[test]
fn the_foot_reads_what_it_sends_to_whom_and_why_it_sent_nothing() {
    let mut sending = one_comment_for("claude");
    let read = |sending: &Sending, text: &str| {
        let spoken = SpokenNodes::of(&mut sending.visual());
        spoken.values("Label").contains(&text)
    };
    let spoken = SpokenNodes::of(&mut sending.visual());
    let picker = spoken.labelled("Agent to send to");
    assert_eq!(picker[0].value, "Claude Code");
    assert_eq!(spoken.labelled("Send, 1 comment to send").len(), 1);

    let recipient = sending.recipient();
    sending.cx.update(|cx| {
        let page = PanelPage::Review;
        note_miss(&HandoffFailure::NotPasted, &recipient, page, cx);
    });
    let miss = "Nothing was sent to Claude Code: its pane took no paste.";
    assert!(read(&sending, miss));

    sending.run_agent(None);
    assert!(read(&sending, "No agent in this worktree"));
}

#[test]
fn words_cut_short_of_send_keep_the_rows_gap_on_both_sides_of_the_spacer() {
    let mut sending = one_comment_for("claude");
    sending.run_agent(None);
    sending.cx.update(|cx| {
        cx.global_mut::<Appearance>().metrics = Metrics::new(18.0);
        cx.refresh_windows();
    });

    let mut visual = sending.visual();
    let said = visual.debug_bounds("send-foot-said").unwrap();
    let send = visual.debug_bounds("send-foot-send").unwrap();

    assert_eq!(send.left() - said.right(), gpui::px(16.0));
}

#[test]
fn the_send_foot_stands_as_tall_as_the_foot_of_the_file_list_at_every_font_size() {
    for ui_font_size in [13.0, 18.0] {
        for agent in ["claude", "none"] {
            let mut sending = one_comment_for("claude");
            if agent == "none" {
                sending.run_agent(None);
            }
            sending.cx.update(|cx| {
                cx.global_mut::<Appearance>().metrics = Metrics::new(ui_font_size);
                cx.refresh_windows();
            });
            let send_foot = sending.visual().debug_bounds("send-foot").unwrap();

            sending.cx.update(|cx| {
                change(cx, |store| {
                    store.set_files_panel_mode(PanelPage::Files.mode())
                });
            });
            let list_foot = sending.visual().debug_bounds("files-panel-footer").unwrap();

            let look = format!("{agent} at {ui_font_size}");
            assert_eq!(send_foot.size.height, list_foot.size.height, "{look}");
        }
    }
}
