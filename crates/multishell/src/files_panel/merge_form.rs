//! The merge form, drawn in place of the pull request page: the method, the
//! commit's message as the host would write it, and the merge.

use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable, FontWeight, Hsla, Role, Stateful,
    Subscription, Window, div, prelude::*, px, relative,
};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{MergeMessage, MergeMethod};

use super::service_page::{PAGE_SIDE_INSET, page_button};
use super::{FilesPanel, PanelPage, field_colors};
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::field_well::well_height;
use crate::components::filled_button::{FilledButtonColors, filled_button};
use crate::components::progress_spinner::named_progress_spinner;
use crate::components::screen_reader::{DisabledControl, read_text};
use crate::components::segmented_control::{Segment, SegmentedControlColors, segmented_control};
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::metrics::{HAIRLINE_THICKNESS, Metrics, TEXT_LINE_HEIGHT};
use crate::services::{MergeFormContent, PendingMerge, merging, method_name, pending_merge};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::saved_workspace;

const FORM: &str = "merge-form";
const CONFIRM_BUTTON: &str = "merge-form-confirm";
const DISMISS_BUTTON: &str = "merge-form-dismiss";
const RESTORE_BUTTON: &str = "merge-form-restore";
const SECTION_GAP: f32 = 12.0;
const HEADING_GAP: f32 = 2.0;
const LABEL_GAP: f32 = 5.0;
const READING_GAP: f32 = 6.0;
const BUTTON_GAP: f32 = 8.0;
const FIELD_CORNER_RADIUS: f32 = 6.0;
const FIELD_PADDING: f32 = 6.0;
/// Low enough that the buttons stay on screen in the shortest window.
const BODY_MIN_HEIGHT: f32 = 60.0;
const SPINNER_SIDE: f32 = 14.0;
const BUSY_OPACITY: f32 = 0.5;

/// The panel's own, as a field outlives the form it shows.
pub(super) struct MergeFields {
    subject: Entity<TextField>,
    body: Entity<TextField>,
    /// The opening and method whose message they hold.
    shown: Option<(u64, MergeMethod)>,
    _edits: [Subscription; 2],
}

type EditMessage = fn(&WorktreeId, String, &mut App);

impl MergeFields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<FilesPanel>) -> MergeFields {
        let colors = field_colors(cx.global::<crate::appearance::Appearance>().theme);
        let subject =
            cx.new(|cx| TextField::new(colors, window, cx).spoken_as(t!("merge-form-subject")));
        let body = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .multi_line(1..=usize::MAX)
                .filling_height()
                .breaking_lines_on_return()
                .spoken_as(t!("merge-form-message"))
        });
        let mut edits = |field: &Entity<TextField>, edit: EditMessage| {
            cx.subscribe(field, move |panel, _, event, cx| {
                if let (TextFieldEvent::Changed(text), Some(worktree)) = (event, &panel.worktree) {
                    edit(worktree, text.clone(), cx);
                }
            })
        };
        let edits = [
            edits(&subject, merging::set_merge_subject),
            edits(&body, merging::set_merge_body),
        ];
        MergeFields {
            subject,
            body,
            shown: None,
            _edits: edits,
        }
    }

    fn each(&self) -> [&Entity<TextField>; 2] {
        [&self.subject, &self.body]
    }
}

impl FilesPanel {
    fn shown_merge_form<'a>(&self, cx: &'a App) -> Option<&'a PendingMerge> {
        let worktree = saved_workspace(cx)?.worktree(self.worktree.as_ref()?)?;
        pending_merge(worktree, cx)
    }

    /// Has the fields hold the message of the form about to be drawn, and takes
    /// the keyboard from them once there is none.
    pub(super) fn follow_merge_form(
        &mut self,
        page: PanelPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.shown_merge_form(cx);
        let drawn = form
            .filter(|_| page == PanelPage::PullRequest)
            .and_then(|form| {
                let MergeFormContent::Methods { chosen, .. } = form.content() else {
                    return None;
                };
                let key = (form.opening, chosen);
                Some((key, form.message()?, !form.is_editable()))
            });
        let Some((key, MergeMessage { subject, body }, is_busy)) = drawn else {
            let had_fields = self.merge_fields.shown.take().is_some();
            let mut fields = self.merge_fields.each().into_iter();
            if had_fields && fields.any(|it| it.focus_handle(cx).is_focused(window)) {
                window.focus(&self.focus_handle, cx);
            }
            return;
        };
        let is_another = self.merge_fields.shown.replace(key) != Some(key);
        let colors = field_colors(cx.global::<crate::appearance::Appearance>().theme);
        for (field, text) in self.merge_fields.each().into_iter().zip([subject, body]) {
            field.update(cx, |field, cx| {
                field.set_colors(colors, cx);
                if is_another || field.text() != text {
                    field.set_read_only(false, cx);
                    field.start_over_with(&text, cx);
                }
                field.set_read_only(is_busy, cx);
            });
        }
    }
}

pub(super) fn merge_form(
    form: &PendingMerge,
    worktree: &Worktree,
    fields: &MergeFields,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let drawing = FormDrawing {
        form,
        worktree: worktree.id(),
        fields,
        theme,
        metrics,
    };
    drawing.page().into_any_element()
}

struct FormDrawing<'a> {
    form: &'a PendingMerge,
    worktree: &'a WorktreeId,
    fields: &'a MergeFields,
    theme: &'a Theme,
    metrics: Metrics,
}

impl FormDrawing<'_> {
    fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }

    fn page(&self) -> Stateful<Div> {
        let form = self.form;
        let heading = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(HEADING_GAP))
            .child(
                read_text("merge-form-heading", form.heading())
                    .text_size(px(self.metrics.secondary()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.color(InterfaceColorKey::Text)),
            )
            .children(form.lede().map(|it| self.caption("merge-form-lede", it)));
        div()
            .id(FORM)
            .debug_selector(|| FORM.to_owned())
            .role(Role::Group)
            .aria_label(form.heading())
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(SECTION_GAP))
            .p(px(PAGE_SIDE_INSET))
            .line_height(relative(TEXT_LINE_HEIGHT))
            .child(heading)
            .children(self.method_picker())
            .child(self.middle())
            .children(
                form.status_note()
                    .map(|it| self.caption("merge-form-status", it)),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(HAIRLINE_THICKNESS))
                    .bg(self.color(InterfaceColorKey::Border)),
            )
            .child(self.buttons())
    }

    /// What stands between the heading and the buttons, filling the page.
    fn middle(&self) -> Div {
        let filling = div().flex_1().min_h_0().flex().flex_col();
        if let Some(note) = self.form.no_message_note() {
            return filling.child(self.caption("merge-form-note", note));
        }
        match self.form.content() {
            MergeFormContent::Reading => {
                let words = PendingMerge::reading_text();
                filling.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(READING_GAP))
                        .child(self.spinner("merge-form-reading", words.clone()))
                        .child(self.caption("merge-form-reading-text", words)),
                )
            }
            MergeFormContent::Unread(failure) => {
                let reason = PendingMerge::read_problem(failure);
                filling.child(self.caption("merge-form-unread", reason))
            }
            MergeFormContent::Methods { .. } => {
                let is_busy = !self.form.is_editable();
                filling
                    .gap(px(SECTION_GAP))
                    .when(is_busy, |fields| fields.opacity(BUSY_OPACITY))
                    .child(self.subject())
                    .child(self.body())
            }
        }
    }

    fn method_picker(&self) -> Option<Stateful<Div>> {
        let MergeFormContent::Methods { allowed, chosen } = self.form.content() else {
            return None;
        };
        let segments = allowed.iter().map(|method| {
            let (worktree, method) = (self.worktree.clone(), *method);
            Segment {
                label: method_name(method).into(),
                is_chosen: method == chosen,
                on_click: Box::new(move |_, _, cx| {
                    merging::choose_merge_method(&worktree, method, cx);
                }),
            }
        });
        let picker = segmented_control(
            "merge-form-methods",
            segments.collect(),
            self.metrics.caption(),
            SegmentedControlColors::of(self.theme, InterfaceSection::FilesPanel),
            true,
        );
        Some(
            div()
                .id("merge-form-method")
                .flex_none()
                .role(Role::RadioGroup)
                .aria_label(t!("merge-form-method"))
                .when(!self.form.is_editable(), |picker| {
                    picker.opacity(BUSY_OPACITY).reads_as_disabled()
                })
                .child(picker),
        )
    }

    fn subject(&self) -> Div {
        let restore = self.form.is_edited().then(|| {
            let worktree = self.worktree.clone();
            div()
                .id(RESTORE_BUTTON)
                .debug_selector(|| RESTORE_BUTTON.to_owned())
                .role(Role::Button)
                .aria_label(t!("merge-form-restore-default"))
                .flex_none()
                .text_size(px(self.metrics.caption()))
                .text_color(self.color(InterfaceColorKey::Accent))
                .child(t!("merge-form-restore-default"))
                .on_click(move |_, _, cx| merging::restore_merge_message(&worktree, cx))
        });
        let label = div()
            .flex()
            .flex_row()
            .justify_between()
            .child(self.label(t!("merge-form-subject")))
            .children(restore);
        let field = self
            .field_box()
            .flex()
            .items_center()
            .h(px(well_height(self.metrics)))
            .px(px(FIELD_PADDING))
            .text_size(px(self.metrics.body_size()))
            .child(self.fields.subject.clone());
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(LABEL_GAP))
            .child(label)
            .child(field)
    }

    fn body(&self) -> Div {
        let field = self
            .field_box()
            .flex_1()
            .min_h(px(BODY_MIN_HEIGHT))
            .relative()
            .font_family(MONOSPACED_FAMILY)
            .text_size(px(self.metrics.caption()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(FIELD_PADDING))
                    .child(self.fields.body.clone()),
            );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(LABEL_GAP))
            .child(self.label(t!("merge-form-message")))
            .child(field)
    }

    fn field_box(&self) -> Div {
        let fill = self
            .theme
            .interface_color(InterfaceColorKey::Background, InterfaceSection::Header);
        div()
            .rounded(px(FIELD_CORNER_RADIUS))
            .bg(fill)
            .border(px(HAIRLINE_THICKNESS))
            .border_color(self.color(InterfaceColorKey::Border))
    }

    fn buttons(&self) -> Div {
        let form = self.form;
        let worktree = self.worktree.clone();
        let dismiss = page_button(
            DISMISS_BUTTON,
            form.dismiss_label(),
            (!form.is_sending()).then(|| {
                let dismiss = move |_: &mut Window, cx: &mut App| {
                    merging::dismiss_merge_form(&worktree, cx);
                };
                Box::new(dismiss) as super::service_page::ButtonPress
            }),
            self.theme,
            self.metrics,
        );
        let confirm = form.confirm_label().map(|label| {
            let worktree = self.worktree.clone();
            let can_confirm = form.can_confirm();
            let colors = FilledButtonColors {
                fill: self
                    .theme
                    .interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
                text: self.color(InterfaceColorKey::Background),
            };
            let text_size = self.metrics.caption();
            filled_button(CONFIRM_BUTTON, label, colors, text_size, !can_confirm)
                .when(can_confirm, |button| {
                    button.on_click(move |_, _, cx| merging::confirm_merge(&worktree, cx))
                })
        });
        let sending = form
            .is_sending()
            .then(|| self.spinner("merge-form-sending", form.heading()));
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(BUTTON_GAP))
            .children(sending)
            .child(dismiss)
            .children(confirm)
    }

    fn spinner(&self, id: &'static str, words: String) -> Stateful<Div> {
        named_progress_spinner(id, words, self.theme, SPINNER_SIDE).flex_none()
    }

    fn label(&self, words: String) -> Div {
        div()
            .text_size(px(self.metrics.caption()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.color(InterfaceColorKey::TextSecondary))
            .child(words)
    }

    fn caption(&self, id: &'static str, words: String) -> Stateful<Div> {
        read_text(id, words)
            .flex_none()
            .text_size(px(self.metrics.caption()))
            .text_color(self.color(InterfaceColorKey::TextSecondary))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::VisualTestContext;
    use multishell_daemon::{
        MergeOptions, PullRequestChecks, PullRequestPageReading, PullRequestState,
        PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
    };

    use super::super::merge_path_rows::MERGE_BUTTON;
    use super::super::pull_request_page::tests::{click, page_hearing, showing};
    use super::super::tests::{FEATURE, PanelWindow};
    use super::*;
    use crate::services::merging::fake_daemon_calls::{
        answer_options_for_test, answer_write_for_test, writes_for_test,
    };
    use crate::services::{hear_page, samples};
    use crate::spoken::nodes_for_test::SpokenNodes;

    fn message(subject: &str) -> MergeMessage {
        MergeMessage {
            subject: subject.to_owned(),
            body: "One\nTwo".to_owned(),
        }
    }

    fn options() -> MergeOptions {
        MergeOptions {
            methods: vec![MergeMethod::Squash, MergeMethod::Rebase],
            default_method: MergeMethod::Squash,
            messages: [(MergeMethod::Squash, message("Read runs (#7)"))].into(),
            allows_auto_merge: true,
            viewer_may_merge: true,
        }
    }

    /// The form as Merge opens it, before the host says how it may be merged.
    fn opened_form() -> (PanelWindow, VisualTestContext) {
        let (panel, mut visual) = page_hearing(showing(PullRequestState::Open, false));
        let reading = PullRequestPageReading {
            checks: Some(PullRequestChecks {
                pull_request: 7,
                head_commit: samples::pull_request(7, PullRequestState::Open).head_commit,
                checks: Some(Vec::new()),
                failure: None,
            }),
            threads: None,
        };
        panel.cx.update(|cx| {
            hear_page(PathBuf::from(FEATURE), reading, cx);
            cx.refresh_windows();
        });
        visual.run_until_parked();
        click(MERGE_BUTTON, &mut visual);
        (panel, visual)
    }

    fn answered_form() -> (PanelWindow, VisualTestContext) {
        let (panel, visual) = opened_form();
        panel
            .cx
            .update(|cx| answer_options_for_test(Ok(options()), cx));
        visual.run_until_parked();
        (panel, visual)
    }

    fn texts(panel: &PanelWindow, visual: &mut VisualTestContext) -> [String; 2] {
        let panel = panel.window.root(visual).unwrap();
        panel.read_with(visual, |panel, cx| {
            let fields = panel.merge_fields.each();
            fields.map(|it| it.read(cx).text().to_owned())
        })
    }

    #[test]
    fn merge_turns_the_page_into_the_form_and_cancel_turns_it_back_having_sent_nothing() {
        let (panel, mut visual) = opened_form();
        let spoken = SpokenNodes::of(&mut visual);
        let words = spoken.values("Label");
        assert!(words.contains(&"Merge #7 into main"), "{words:?}");
        assert!(words.contains(&"Asking GitHub how it may be merged"));
        assert!(visual.debug_bounds(CONFIRM_BUTTON).is_none());
        assert!(visual.debug_bounds(MERGE_BUTTON).is_none());

        click(DISMISS_BUTTON, &mut visual);

        assert!(visual.debug_bounds(FORM).is_none());
        assert!(visual.debug_bounds(MERGE_BUTTON).is_some());
        assert_eq!(panel.cx.update(|cx| writes_for_test(cx)), []);
    }

    #[test]
    fn the_fields_hold_githubs_message_and_what_is_typed_there_is_what_is_merged() {
        let (panel, mut visual) = answered_form();
        assert_eq!(texts(&panel, &mut visual), ["Read runs (#7)", "One\nTwo"]);
        assert!(visual.debug_bounds(RESTORE_BUTTON).is_none());

        let subject = panel.window.root(&mut visual).unwrap();
        let subject = subject.read_with(&visual, |it, _| it.merge_fields.subject.clone());
        visual.update(|window, cx| window.focus(&subject.focus_handle(cx), cx));
        visual.simulate_input("!");
        click("segment Rebase", &mut visual);
        assert!(visual.debug_bounds(RESTORE_BUTTON).is_none());
        click("segment Squash", &mut visual);
        assert_eq!(texts(&panel, &mut visual)[0], "Read runs (#7)!");
        click(CONFIRM_BUTTON, &mut visual);
        click(CONFIRM_BUTTON, &mut visual);

        let writes = panel.cx.update(|cx| writes_for_test(cx));
        assert_eq!(writes.len(), 1);
        let (_, PullRequestWrite::Merge(merge)) = &writes[0] else {
            panic!("{writes:?}");
        };
        assert_eq!(merge.message, Some(message("Read runs (#7)!")));
    }

    #[test]
    fn restore_default_puts_githubs_message_back() {
        let (panel, mut visual) = answered_form();
        panel.cx.update(|cx| {
            merging::set_merge_body(&PathBuf::from(FEATURE), "Mine".to_owned(), cx);
        });
        visual.run_until_parked();
        assert_eq!(texts(&panel, &mut visual)[1], "Mine");

        click(RESTORE_BUTTON, &mut visual);

        assert_eq!(texts(&panel, &mut visual)[1], "One\nTwo");
        assert!(visual.debug_bounds(RESTORE_BUTTON).is_none());
    }

    #[test]
    fn a_merge_being_sent_takes_no_typing_and_once_refused_takes_it_again() {
        let (panel, mut visual) = answered_form();
        let body = panel.window.root(&mut visual).unwrap();
        let body = body.read_with(&visual, |it, _| it.merge_fields.body.clone());
        visual.update(|window, cx| window.focus(&body.focus_handle(cx), cx));
        click(CONFIRM_BUTTON, &mut visual);
        visual.update(|window, cx| window.focus(&body.focus_handle(cx), cx));

        visual.simulate_input("x");
        assert_eq!(texts(&panel, &mut visual)[1], "One\nTwo");

        let refused = PullRequestWriteEnd::Refused(ServiceReadFailure::NotRun);
        panel.cx.update(|cx| answer_write_for_test(Ok(refused), cx));
        visual.run_until_parked();
        visual.simulate_input("x");
        assert_eq!(texts(&panel, &mut visual)[1], "One\nTwox");
    }

    #[test]
    fn the_message_fills_the_page_above_the_buttons_and_the_keyboard_outlives_the_form() {
        let (panel, mut visual) = answered_form();
        let form = visual.debug_bounds(FORM).unwrap();
        let confirm = visual.debug_bounds(CONFIRM_BUTTON).unwrap();
        assert!(confirm.bottom() <= form.bottom());
        assert!(form.bottom() - confirm.bottom() < px(2.0 * PAGE_SIDE_INSET));

        let root = panel.window.root(&mut visual).unwrap();
        let body = root.read_with(&visual, |it, _| it.merge_fields.body.clone());
        visual.update(|window, cx| window.focus(&body.focus_handle(cx), cx));
        click(DISMISS_BUTTON, &mut visual);

        let has_keyboard = visual.update(|window, cx| {
            let panel = root.read(cx);
            panel.focus_handle.is_focused(window)
        });
        assert!(has_keyboard);
    }
}
