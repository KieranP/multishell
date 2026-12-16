use gpui::{Bounds, Modifiers, Pixels, VisualTestContext};

use super::*;
use crate::git_state::{hear_status_for_test, status_summary};

const CARD_SIDE_PADDING: f32 = 9.0;
const WIDEST_CHARACTER: f32 = 10.0;

struct DrawnCard {
    _folder: TempDir,
    cx: VisualTestContext,
}

impl DrawnCard {
    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.cx.debug_bounds(selector).unwrap()
    }

    fn inner_right(&mut self) -> Pixels {
        self.bounds("board-card").right() - px(CARD_SIDE_PADDING)
    }
}

/// The only card of a board whose columns are at their narrowest.
fn narrow_card(repository: &'static str, branch: &str, status: WorktreeStatus) -> DrawnCard {
    let folder = tempfile::tempdir().unwrap();
    let state_file = StateFile::new(folder.path().join("state.json"));
    let (mut store, _) = WorkspaceStore::restored_from(state_file);
    let repository = PathBuf::from(repository);
    store.add_project(&repository, None);
    let mut worktree = Worktree::new(&repository, repository.clone(), "abc1234".to_owned());
    worktree.branch = Some(branch.to_owned());
    store.replace_worktrees(vec![worktree], &repository, &BTreeSet::new());
    store.open_tab(&repository, None, None).unwrap();
    store.select_worktree(Some(&repository));
    store.set_shows_all_terminals(true);
    let (cx, window) = window_over(store);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    cx.simulate_resize(gpui::size(px(1160.0), px(600.0)));
    cx.update(|_, cx| {
        agents::set_board_shown(true, cx);
        hear_status_for_test(repository, status, cx);
    });
    cx.run_until_parked();
    DrawnCard {
        _folder: folder,
        cx,
    }
}

#[test]
fn a_card_short_of_room_drops_git_counts_its_tooltip_still_tells() {
    let status = WorktreeStatus {
        changed_files: 5,
        insertions: 12_345,
        deletions: 16_789,
        unscored_files: 12,
        unstaged: 5,
        ahead: 13,
        behind: 12,
        ..WorktreeStatus::default()
    };
    let mut card = narrow_card(REPOSITORY, "feature/login-screen", status.clone());

    let badge = card.bounds("card-git-badge");
    assert_eq!(badge.right(), card.inner_right());
    assert!(badge.left() > card.bounds("card-branch").right());

    card.cx
        .simulate_mouse_move(badge.center(), None, Modifiers::none());
    card.cx
        .executor()
        .advance_clock(std::time::Duration::from_secs(2));
    card.cx.run_until_parked();
    let told = format!("tooltip {}", status_summary(&status));
    let told: &'static str = Box::leak(told.into_boxed_str());
    assert!(card.cx.debug_bounds(told).is_some());
    assert_eq!(card.bounds("card-git-badge"), badge);
}

#[test]
fn a_long_project_name_on_a_card_leaves_half_the_line_to_its_branch() {
    let mut card = narrow_card(
        "/repos/a-project-whose-name-is-far-too-long-for-a-card",
        "a-branch-whose-name-is-far-too-long-for-one-as-well",
        WorktreeStatus::default(),
    );

    let branch = card.bounds("card-branch");
    let project = card.bounds("card-project");

    let difference = f32::from(branch.size.width - project.size.width).abs();
    assert!(
        difference < WIDEST_CHARACTER,
        "{branch:?} beside {project:?}"
    );
    assert!(branch.right() <= card.inner_right());
}
