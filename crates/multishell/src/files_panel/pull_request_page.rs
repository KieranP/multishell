//! The pull request page: the card, what makes it old and the way to its merge,
//! or why there is none. See Docs/design/services/marks-and-pages.md.

use gpui::{
    AnyElement, Context, Div, FontWeight, Stateful, StyledText, Window, div, prelude::*, px,
    relative,
};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::PullRequest;

use super::file_rows::with_scroll_bar;
use super::handoff_slot::HandoffSlots;
use super::merge_form::merge_form;
use super::merge_path_rows::PathDrawing;
use super::service_page::{
    ButtonPress, CARD_LINE_GAP, PAGE_GLYPH_GAP, corner_link, link_clearance, page_card, page_note,
    service_button,
};
use super::{FilesPanel, LIST_BOTTOM_INSET};
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::empty_page::empty_page;
use crate::components::screen_reader::{ScreenReaderText, read_text};
use crate::components::system_button::SystemButtonSize;
use crate::components::text_highlight::colored_letters;
use crate::handoff::worktree_choices::choices_of;
use crate::icons::Icon;
use crate::metrics::{Metrics, TEXT_LINE_HEIGHT};
use crate::services::{
    self, PullRequestMark, PullRequestOffer, PullRequestPage, pull_request_glyph,
};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees;

const SCROLL_BAR: &str = "pull-request-scroll-bar";
const CREATE_BUTTON: &str = "pull-request-create";
const REMOVE_BUTTON: &str = "pull-request-remove-worktree";
const EMPTY_PAGE_BUTTON_GAP: f32 = 4.0;

pub(super) fn pull_request_page(
    panel: &FilesPanel,
    theme: &Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let worktree = panel
        .worktree
        .as_ref()
        .and_then(|id| saved_workspace(cx)?.worktree(id))
        .cloned();
    let Some(worktree) = worktree else {
        return div().flex_1().into_any_element();
    };
    let (id, width) = (worktree.id(), panel.width);
    let foot = panel.feedback_foot.clone();
    foot.update(cx, |foot, _| foot.place(id, width));
    let page = services::pull_request_page(&worktree, cx);
    if let Some((title, detail)) = page.empty_words() {
        let create = create_button(&worktree, SystemButtonSize::Regular, theme, window, cx);
        return empty_page(
            Icon::PullRequestOpen,
            title,
            detail,
            InterfaceSection::FilesPanel,
            theme,
            metrics,
        )
        .children(create.map(|it| it.mt(px(EMPTY_PAGE_BUTTON_GAP))))
        .into_any_element();
    }
    let PullRequestPage::PullRequest { shown, is_outgrown } = page else {
        return div().flex_1().into_any_element();
    };
    if let Some(form) = services::pending_merge(&worktree, cx) {
        return merge_form(form, &worktree, &panel.merge_fields, theme, metrics);
    }
    let path = services::merge_path(shown, &worktree, is_outgrown, cx);
    let drawing = PathDrawing {
        path: &path,
        worktree: &worktree,
        collapsed: panel.collapsed_lists,
        slots: HandoffSlots {
            worktree: id,
            choices: choices_of(id, cx),
            theme,
            metrics,
            is_window_active: window.is_window_active(),
        },
        theme,
        metrics,
    };
    let path_rows = drawing.rows(window, cx);
    let notes = services::pull_request_notes(&path, &worktree, cx)
        .into_iter()
        .enumerate()
        .map(|(index, note)| page_note(format!("page-note {index}"), note, theme, metrics));
    let list = div()
        .id("pull-request-page")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&panel.pull_request_scroll)
        .flex()
        .flex_col()
        .pb(px(LIST_BOTTOM_INSET))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .child(page_card(summary(shown, &worktree, theme, metrics), theme))
        .children(notes)
        .child(path_rows);
    let scrolled = panel.pull_request_scroll.clone();
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(with_scroll_bar(
            list, scrolled, SCROLL_BAR, theme, window, cx,
        ))
        .child(foot)
        .into_any_element()
}

/// The title and number, the branches and the state, under the link to the site.
fn summary(
    pull_request: &PullRequest,
    worktree: &Worktree,
    theme: &Theme,
    metrics: Metrics,
) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let side = metrics.service_glyph_size();
    let number = t!(
        "pull-request-number",
        number = pull_request.number.to_string()
    );
    let title = format!("{} {number}", pull_request.title);
    let faint = colored_letters(color(InterfaceColorKey::TextTertiary));
    let number_at = title.len() - number.len()..title.len();
    let branches = t!(
        "panel-branch-into-base",
        head = pull_request.head_branch.as_str(),
        base = pull_request.base_branch.as_str()
    );
    let mark = PullRequestMark::of(pull_request, InterfaceSection::Header);
    let id = worktree.id().clone();
    let help = t!(
        "action-open-on",
        service = services::service_name(ServiceIntegration::GitHub)
    );
    let line = |id, text: String| {
        read_text(id, text)
            .pl(px(side + PAGE_GLYPH_GAP))
            .text_size(px(metrics.caption()))
            .text_color(color(InterfaceColorKey::TextSecondary))
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(CARD_LINE_GAP))
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(PAGE_GLYPH_GAP))
                .pr(px(link_clearance(metrics)))
                .child(pull_request_glyph(mark, theme, side).flex_none())
                .child(
                    div()
                        .id("pull-request-title")
                        .reads_as(title.clone())
                        .flex_1()
                        .min_w_0()
                        .text_size(px(metrics.secondary()))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(InterfaceColorKey::Text))
                        .child(StyledText::new(title).with_highlights([(number_at, faint)])),
                ),
        )
        .child(
            line("pull-request-branches", branches)
                .font_family(MONOSPACED_FAMILY)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis_middle(),
        )
        .child(line(
            "pull-request-state",
            services::state_text(pull_request),
        ))
        .child(corner_link(
            "pull-request-link",
            help,
            theme,
            metrics,
            move |_, cx| services::open_pull_request(&id, cx),
        ))
}

/// Where a new one can be made of the branch, off while one is being made.
pub(super) fn create_button(
    worktree: &Worktree,
    size: SystemButtonSize,
    theme: &Theme,
    window: &Window,
    cx: &Context<FilesPanel>,
) -> Option<Stateful<Div>> {
    let Some(PullRequestOffer::Create { is_under_way }) =
        services::pull_request_offer(worktree, cx)
    else {
        return None;
    };
    let id = worktree.id().clone();
    let create: ButtonPress = Box::new(move |window, cx| {
        services::create_pull_request(&id, window.window_handle(), cx);
    });
    let label = t!("action-create-pull-request");
    let press = (!is_under_way).then_some(create);
    Some(service_button(
        CREATE_BUTTON,
        label,
        size,
        press,
        theme,
        window,
    ))
}

/// The worktree menu's own item, here and greyed where it is there.
pub(super) fn remove_button(
    worktree: &Worktree,
    size: SystemButtonSize,
    theme: &Theme,
    window: &Window,
    cx: &Context<FilesPanel>,
) -> Option<Stateful<Div>> {
    if !worktree.is_removable() {
        return None;
    }
    let id = worktree.id().clone();
    let remove: ButtonPress = Box::new(move |window, cx| {
        let sessions = saved_workspace(cx).map(|it| it.sessions_in(&id).count());
        worktrees::ask_to_remove(id.clone(), sessions.unwrap_or_default(), window, cx);
    });
    let label = t!("menu-remove-worktree");
    let press = worktrees::can_remove(worktree, cx).then_some(remove);
    Some(service_button(
        REMOVE_BUTTON,
        label,
        size,
        press,
        theme,
        window,
    ))
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{Modifiers, VisualTestContext};
    use multishell_core::shared::files_panel::FilesPanelMode;
    use multishell_daemon::{
        BranchServices, CiRunStatus, ProjectServices, PullRequestCheck, PullRequestChecks,
        PullRequestPageReading, PullRequestState, ReviewThreads,
    };

    use super::super::tests::{FEATURE, PanelWindow, REPOSITORY, panel_window};
    use super::super::{PanelPage, saved_page};
    use super::*;
    use crate::platform::opened_urls_for_test;
    use crate::services::{hear, hear_branch_for_test, hear_page, samples};
    use crate::spoken::nodes_for_test::SpokenNodes;
    use crate::workspace::alerts_before_window_for_test;
    use crate::workspace_state::change;

    /// `feat` in view with the panel on its page.
    pub(in crate::files_panel) fn page_hearing(
        services: BranchServices,
    ) -> (PanelWindow, VisualTestContext) {
        let panel = panel_window();
        panel.cx.update(|cx| {
            let mut worktrees = saved_workspace(cx).unwrap().worktrees.clone();
            let feature = worktrees
                .iter_mut()
                .find(|it| it.id() == Path::new(FEATURE));
            let feature = feature.unwrap();
            feature.branch = Some("feat".to_owned());
            hear_branch_for_test(feature, services, cx);
            change(cx, |store| {
                store.replace_worktrees(worktrees, Path::new(REPOSITORY), &Default::default());
                store.select_worktree(Some(Path::new(FEATURE)));
                store.set_files_panel_mode(FilesPanelMode::PullRequest);
            });
        });
        let visual = VisualTestContext::from_window(panel.window.into(), &panel.cx);
        visual.run_until_parked();
        (panel, visual)
    }

    pub(in crate::files_panel) fn showing(
        state: PullRequestState,
        is_outgrown: bool,
    ) -> BranchServices {
        BranchServices {
            pull_request: Some(samples::pull_request(7, state)),
            is_pull_request_outgrown: is_outgrown,
            ..BranchServices::default()
        }
    }

    pub(in crate::files_panel) fn click(selector: &'static str, cx: &mut VisualTestContext) {
        let target = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(target.center(), Modifiers::none());
        cx.run_until_parked();
    }

    #[test]
    fn its_tab_and_page_go_with_the_hosts_tool_and_the_saved_page_stays() {
        let (panel, mut visual) = page_hearing(showing(PullRequestState::Open, false));
        let has_tab =
            |cx: &mut VisualTestContext| SpokenNodes::of(cx).labels("Tab").contains(&"PR");
        assert!(has_tab(&mut visual));
        assert_eq!(panel.cx.update(|cx| saved_page(cx)), PanelPage::PullRequest);

        panel.cx.update(|cx| {
            hear(PathBuf::from(REPOSITORY), ProjectServices::default(), cx);
        });

        assert!(!has_tab(&mut visual));
        panel.cx.update(|cx| {
            assert_eq!(saved_page(cx), PanelPage::Files);
            let saved = saved_workspace(cx).unwrap().files_panel_mode;
            assert_eq!(saved, FilesPanelMode::PullRequest);
        });
    }

    #[test]
    fn the_card_is_read_out_and_its_link_opens_the_pull_request() {
        let (panel, mut visual) = page_hearing(showing(PullRequestState::Draft, false));

        let spoken = SpokenNodes::of(&mut visual);
        for text in ["Read runs #7", "feat \u{2192} main", "Draft"] {
            assert!(spoken.values("Label").contains(&text), "{text}");
        }
        assert_eq!(spoken.labelled("Open on GitHub").len(), 1);
        click("pull-request-link", &mut visual);

        assert_eq!(
            panel.cx.update(|cx| opened_urls_for_test(cx)),
            ["https://github.com/octocat/app/pull/7"]
        );
    }

    #[test]
    fn its_end_offers_removal_once_merged_and_a_new_one_once_closed_or_outgrown() {
        use PullRequestState::{Closed, Merged, Open};
        let offered = |state, is_outgrown| {
            let (_panel, mut visual) = page_hearing(showing(state, is_outgrown));
            let offers = [REMOVE_BUTTON, CREATE_BUTTON];
            offers.map(|button| visual.debug_bounds(button).is_some())
        };

        assert_eq!(offered(Merged, false), [true, false]);
        assert_eq!(offered(Merged, true), [false, true]);
        assert_eq!(offered(Closed, false), [false, true]);
        assert_eq!(offered(Open, false), [false, false]);
    }

    #[test]
    fn its_checks_and_threads_open_their_pages_and_collapse_at_their_titles() {
        let (panel, mut visual) = page_hearing(showing(PullRequestState::Open, false));
        let unlinked = PullRequestCheck {
            link: Some("file:///etc/hosts".to_owned()),
            ..samples::check("lint", CiRunStatus::Failed, false)
        };
        let reading = PullRequestPageReading {
            checks: Some(PullRequestChecks {
                pull_request: 7,
                head_commit: samples::pull_request(7, PullRequestState::Open).head_commit,
                checks: Some(vec![
                    samples::check("build", CiRunStatus::Passed, true),
                    unlinked,
                ]),
                failure: None,
            }),
            threads: Some(ReviewThreads {
                pull_request: 7,
                threads: Some(vec![samples::review_thread("src/a.rs")]),
                failure: None,
            }),
        };
        panel
            .cx
            .update(|cx| hear_page(PathBuf::from(FEATURE), reading, cx));
        panel.cx.update(|cx| cx.refresh_windows());
        visual.run_until_parked();

        let spoken = SpokenNodes::of(&mut visual);
        let buttons = spoken.labels("Button");
        for label in ["build, Required, passed", "octocat, src/a.rs:12, Guard it."] {
            assert!(buttons.contains(&label), "{label} in {buttons:?}");
        }
        assert!(spoken.values("Label").contains(&"lint, failed"));
        click("merge-check 0", &mut visual);
        click("merge-check 1", &mut visual);
        click("merge-thread 0", &mut visual);
        assert_eq!(
            panel.cx.update(|cx| opened_urls_for_test(cx)),
            [
                "https://github.com/octocat/app/runs/build",
                "https://github.com/octocat/app/pull/7#discussion_r1",
            ]
        );

        let rail = visual.debug_bounds("merge-rail 1").unwrap();
        let last_check = visual.debug_bounds("merge-check 1").unwrap();
        assert!(rail.top() < last_check.top() && rail.bottom() > last_check.bottom());

        click("merge-path-checks", &mut visual);
        assert!(visual.debug_bounds("merge-check 0").is_none());
        assert!(visual.debug_bounds("merge-thread 0").is_some());
        click("merge-path-threads", &mut visual);
        assert!(visual.debug_bounds("merge-thread 0").is_none());
        click("merge-path-checks", &mut visual);
        assert!(visual.debug_bounds("merge-check 0").is_some());
    }

    #[test]
    fn a_branch_with_none_offers_create_which_tells_why_it_could_not_start() {
        let (panel, mut visual) = page_hearing(BranchServices::default());
        let spoken = SpokenNodes::of(&mut visual);
        assert!(
            spoken
                .values("Label")
                .contains(&"No pull request for this branch")
        );

        click(CREATE_BUTTON, &mut visual);

        let alerts = panel.cx.update(|cx| alerts_before_window_for_test(cx));
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].title.contains("feat"), "{}", alerts[0].title);
    }
}
