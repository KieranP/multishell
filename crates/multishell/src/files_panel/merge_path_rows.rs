//! The merge path under the pull request's card: its steps on a rail, the checks
//! and review threads they list, and its end. See Docs/design/services/merge-path.md.

use gpui::{
    Context, Div, ElementId, FontWeight, Hsla, Role, SharedString, Stateful, div, prelude::*, px,
};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{CiRunStatus, PullRequestCheck, ReviewThread};

use super::FilesPanel;
use super::pull_request_page::{create_button, remove_button};
use super::review_rows::{COMMENT_ITEM_GAP, COMMENT_LINE_GAP, comment_excerpt};
use super::service_page::{ButtonPress, PAGE_GLYPH_GAP, PAGE_SIDE_INSET, page_button};
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::screen_reader::ScreenReaderText;
use crate::components::tooltip::WithTooltip;
use crate::metrics::{Metrics, TEXT_LINE_HEIGHT};
use crate::review_comments::chip::{ReviewChip, chip_pill};
use crate::services::{
    self, MergeAction, MergePath, MergePathEnd, MergeStep, MergeStepKind, PullRequestMark,
    check_name, ci_run_color, ci_run_glyph, is_web_address, merge_step_glyph, pull_request_glyph,
    spoken_check,
};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

pub(super) const MERGE_BUTTON: &str = "pull-request-merge";
const PATH_TOP_GAP: f32 = 10.0;
const RAIL_WIDTH: f32 = 1.5;
const RAIL_GAP: f32 = 3.0;
/// Under each step, the rail running on through it.
const STEP_GAP: f32 = 14.0;
/// The rail under a passed step, faded so the glyphs on it stay first.
const PASSED_RAIL_OPACITY: f32 = 0.55;
const HINT_GAP: f32 = 1.0;
const CHEVRON_GAP: f32 = 6.0;
const CHECKS_TOP_GAP: f32 = 7.0;
const CHECK_ITEM_GAP: f32 = 8.0;
/// Kept between a check's name and its Required tag.
const REQUIRED_TAG_CLEARANCE: f32 = 4.0;
const THREADS_TOP_GAP: f32 = 5.0;
const THREAD_VERTICAL_PADDING: f32 = 5.0;
const END_BUTTON_GAP: f32 = 9.0;

/// The lists a step's title collapses, open until it is clicked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CollapsedLists {
    checks: bool,
    threads: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepList {
    Checks,
    Threads,
}

impl CollapsedLists {
    fn flag(&mut self, list: StepList) -> &mut bool {
        match list {
            StepList::Checks => &mut self.checks,
            StepList::Threads => &mut self.threads,
        }
    }

    fn is_collapsed(mut self, list: StepList) -> bool {
        *self.flag(list)
    }
}

impl StepList {
    fn selector(self) -> &'static str {
        match self {
            StepList::Checks => "merge-path-checks",
            StepList::Threads => "merge-path-threads",
        }
    }
}

/// What every row of the path is drawn from.
pub(super) struct PathDrawing<'a> {
    pub(super) path: &'a MergePath<'a>,
    pub(super) worktree: &'a Worktree,
    pub(super) collapsed: CollapsedLists,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl PathDrawing<'_> {
    pub(super) fn rows(&self, cx: &Context<FilesPanel>) -> Div {
        let steps = self.path.steps.iter().enumerate();
        div()
            .flex_none()
            .flex()
            .flex_col()
            .pt(px(PATH_TOP_GAP))
            .px(px(PAGE_SIDE_INSET))
            .children(steps.map(|(index, step)| self.step_row(index, *step, cx)))
            .child(self.end_row(cx))
    }

    fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }

    /// A glyph centred on its title's first line.
    fn glyph_at_title(&self, glyph: impl IntoElement) -> Div {
        let title_height = self.metrics.secondary() * TEXT_LINE_HEIGHT;
        let drop = (title_height - self.metrics.service_glyph_size()) / 2.0;
        div().flex_none().mt(px(drop.max(0.0))).child(glyph)
    }

    fn step_row(&self, index: usize, step: MergeStep, cx: &Context<FilesPanel>) -> Div {
        let list = self.list_of(step);
        let rows = list
            .filter(|it| !self.collapsed.is_collapsed(*it))
            .map(|it| match it {
                StepList::Checks => self.check_rows(),
                StepList::Threads => self.thread_rows(),
            });
        let rail = match step.status {
            CiRunStatus::Passed => {
                let (key, section) = ci_run_color(CiRunStatus::Passed);
                let passed = self.theme.interface_color(key, section);
                passed.opacity(PASSED_RAIL_OPACITY)
            }
            _ => self.color(InterfaceColorKey::Border),
        };
        let glyph = merge_step_glyph(step, self.theme, self.metrics.service_glyph_size());
        div()
            .flex()
            .flex_row()
            .gap(px(PAGE_GLYPH_GAP))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(RAIL_GAP))
                    .child(self.glyph_at_title(glyph))
                    .child(
                        div()
                            .debug_selector(move || format!("merge-rail {index}"))
                            .flex_1()
                            .w(px(RAIL_WIDTH))
                            .rounded_full()
                            .bg(rail),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pb(px(STEP_GAP))
                    .child(self.step_words(index, step, list, cx))
                    .children(rows),
            )
    }

    fn list_of(&self, step: MergeStep) -> Option<StepList> {
        match step.kind {
            MergeStepKind::Checks => Some(StepList::Checks),
            _ => self.path.lists_threads(step).then_some(StepList::Threads),
        }
    }

    /// A title that heads a list collapses it at a click.
    fn step_words(
        &self,
        index: usize,
        step: MergeStep,
        list: Option<StepList>,
        cx: &Context<FilesPanel>,
    ) -> Stateful<Div> {
        let (title, hint) = (self.path.step_title(step), self.path.step_hint(step));
        let Some(list) = list else {
            return self.words(("merge-step", index), title, hint);
        };
        let is_expanded = !self.collapsed.is_collapsed(list);
        let chevron = disclosure_chevron(
            chevron_turn(is_expanded),
            self.metrics.service_page_mark_size(),
            self.color(InterfaceColorKey::TextTertiary),
        );
        let heading = div()
            .id(("merge-step-list", index))
            .debug_selector(move || list.selector().to_owned())
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_expanded(is_expanded)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CHEVRON_GAP))
            .child(self.title(title))
            .child(chevron.flex_none())
            .on_click(cx.listener(move |panel, _, _, cx| {
                let flag = panel.collapsed_lists.flag(list);
                *flag = !*flag;
                cx.notify();
            }));
        let hint = hint.map(|it| {
            div()
                .id(("merge-step-hint", index))
                .reads_as(it.clone())
                .child(self.hint(it))
        });
        div()
            .id(("merge-step", index))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(HINT_GAP))
            .child(heading)
            .children(hint)
    }

    fn title(&self, title: String) -> Div {
        div()
            .text_size(px(self.metrics.secondary()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.color(InterfaceColorKey::Text))
            .child(title)
    }

    fn hint(&self, hint: String) -> Div {
        div()
            .text_size(px(self.metrics.caption()))
            .text_color(self.color(InterfaceColorKey::Text))
            .child(hint)
    }

    /// The title over the hint, read out as one.
    fn words(
        &self,
        id: impl Into<ElementId>,
        title: String,
        hint: Option<String>,
    ) -> Stateful<Div> {
        let spoken = [Some(title.clone()), hint.clone()];
        let spoken: Vec<String> = spoken.into_iter().flatten().collect();
        div()
            .id(id)
            .reads_as(spoken.join(", "))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(HINT_GAP))
            .child(self.title(title))
            .children(hint.map(|it| self.hint(it)))
    }

    fn check_rows(&self) -> Div {
        let checks = self.path.checks.unwrap_or_default().iter().enumerate();
        div()
            .flex()
            .flex_col()
            .pt(px(CHECKS_TOP_GAP))
            .children(checks.map(|(index, check)| self.check_row(index, check)))
    }

    fn check_row(&self, index: usize, check: &PullRequestCheck) -> Stateful<Div> {
        let name = check_name(check);
        let side = self.metrics.service_page_row_glyph_size();
        let page = check.link.clone().filter(|it| is_web_address(it));
        let required = check.is_required.then(|| {
            div()
                .flex_none()
                .pl(px(REQUIRED_TAG_CLEARANCE))
                .text_size(px(self.metrics.service_page_mark_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(self.color(InterfaceColorKey::Text))
                .child(t!("panel-required").to_uppercase())
        });
        let row = div()
            .id(("merge-check", index))
            .debug_selector(move || format!("merge-check {index}"))
            .with_tooltip(name.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CHECK_ITEM_GAP))
            .h(px(self.metrics.pane_row_height()))
            .child(ci_run_glyph(check.status, self.theme, side))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .text_size(px(self.metrics.secondary()))
                    .text_color(self.color(InterfaceColorKey::Text))
                    .child(SharedString::from(name)),
            )
            .children(required);
        opening(row, spoken_check(check), page)
    }

    fn thread_rows(&self) -> Div {
        let threads = self.path.threads.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .pt(px(THREADS_TOP_GAP))
            .children(threads.map(|(index, thread)| self.thread_row(index, thread)))
    }

    fn thread_row(&self, index: usize, thread: &ReviewThread) -> Stateful<Div> {
        let author = thread.author.clone();
        let author = author.unwrap_or_else(|| t!("panel-thread-no-author"));
        let place = place_of(thread);
        let outdated = thread.is_outdated.then_some(ReviewChip::Outdated);
        let chip_title = outdated.as_ref().map(ReviewChip::title);
        let spoken = [
            Some(author.clone()),
            Some(place.clone()),
            chip_title,
            Some(thread.text.clone()),
        ];
        let spoken: Vec<String> = spoken.into_iter().flatten().collect();
        let secondary = self.color(InterfaceColorKey::TextSecondary);
        let row = div()
            .id(("merge-thread", index))
            .debug_selector(move || format!("merge-thread {index}"))
            .flex()
            .flex_col()
            .gap(px(COMMENT_LINE_GAP))
            .py(px(THREAD_VERTICAL_PADDING))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(COMMENT_ITEM_GAP))
                    .whitespace_nowrap()
                    .child(self.title(author).flex_none())
                    .child(
                        div()
                            .flex_shrink_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis_start()
                            .font_family(MONOSPACED_FAMILY)
                            .text_size(px(self.metrics.caption()))
                            .text_color(secondary)
                            .child(SharedString::from(place)),
                    )
                    .children(
                        outdated.map(|it| chip_pill(&it, secondary, self.theme, self.metrics)),
                    ),
            )
            .child(comment_excerpt(&thread.text, self.theme, self.metrics));
        let page = thread.url.clone().filter(|it| is_web_address(it));
        opening(row, spoken.join(", "), page)
    }

    /// The merge to come with what it offers, or what became of the pull request
    /// with what follows.
    fn end_row(&self, cx: &Context<FilesPanel>) -> Div {
        let (theme, metrics) = (self.theme, self.metrics);
        let merge_button = |label, press| page_button(MERGE_BUTTON, label, press, theme, metrics);
        let button = match self.path.end {
            MergePathEnd::Offers(action) => {
                let id = self.worktree.id().clone();
                let perform: ButtonPress = Box::new(move |_, cx| {
                    services::perform_merge_action(&id, action, cx);
                });
                let is_under_way = action == MergeAction::CancelAutoMerge
                    && services::is_cancelling_auto_merge(self.worktree, cx);
                let press = (!is_under_way).then_some(perform);
                Some(merge_button(action.title(), press))
            }
            MergePathEnd::WaitsOnChecksRead | MergePathEnd::WaitsOnSteps(_) => {
                Some(merge_button(t!("action-merge"), None))
            }
            MergePathEnd::Sent(_) => None,
            MergePathEnd::Merged { is_outgrown: false } => {
                remove_button(self.worktree, theme, metrics, cx)
            }
            MergePathEnd::Closed | MergePathEnd::Merged { is_outgrown: true } => {
                create_button(self.worktree, theme, metrics, cx)
            }
        };
        let mark = PullRequestMark::at_end(self.path.end, InterfaceSection::FilesPanel);
        let glyph = pull_request_glyph(mark, theme, metrics.service_glyph_size());
        let words = self.words(
            "merge-path-end",
            self.path.end_title(),
            self.path.end_hint(),
        );
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(PAGE_GLYPH_GAP))
            .child(self.glyph_at_title(glyph))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(words)
                    .children(button.map(|it| it.mt(px(END_BUTTON_GAP)))),
            )
    }
}

/// A button to its page on the host, or words alone where it names none.
fn opening(row: Stateful<Div>, spoken: String, page: Option<String>) -> Stateful<Div> {
    match page {
        Some(page) => row
            .role(Role::Button)
            .aria_label(spoken)
            .on_click(move |_, _, cx| services::open_page(&page, ServiceIntegration::GitHub, cx)),
        None => row.reads_as(spoken),
    }
}

/// `src/a.rs:12`, the line it was made on where the head has moved past it, or
/// the path alone for a comment on the whole file.
fn place_of(thread: &ReviewThread) -> String {
    let line = match thread.is_outdated {
        true => thread.original_line,
        false => thread.line,
    };
    match line {
        Some(line) => format!("{}:{line}", thread.path),
        None => thread.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::samples::review_thread;

    #[test]
    fn a_threads_place_is_its_line_or_the_line_it_was_made_on_once_outdated() {
        let current = review_thread("src/a.rs");
        let outdated = ReviewThread {
            is_outdated: true,
            line: None,
            ..current.clone()
        };
        let on_the_file = ReviewThread {
            line: None,
            ..current.clone()
        };

        assert_eq!(place_of(&current), "src/a.rs:12");
        assert_eq!(place_of(&outdated), "src/a.rs:10");
        assert_eq!(place_of(&on_the_file), "src/a.rs");
    }
}
