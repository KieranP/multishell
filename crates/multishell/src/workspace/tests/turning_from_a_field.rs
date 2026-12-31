use multishell_core::model::settings::{ProjectAction, ProjectSettings};

use super::keyed::Keyed;
use super::*;
use crate::files_panel::FileOpening;
use crate::quick_switcher::SwitcherScope;
use crate::test_support::drawn_elements::click;
use crate::workspace::header_buttons::WORKTREE_MENU_BUTTON;

#[derive(Clone, Copy, Debug)]
enum Field {
    SidebarFilter,
    FilesPanel,
}

const FIELDS: [Field; 2] = [Field::SidebarFilter, Field::FilesPanel];

fn over_two_tabs_with_the_changes_page_open() -> Keyed {
    Keyed::over(|store| {
        for _ in 0..2 {
            store
                .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                .unwrap();
        }
        store.set_shows_files_panel(true);
        store.set_files_panel_mode(PanelPage::Changes.mode());
    })
}

impl Keyed {
    fn type_in(&mut self, field: Field) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| match field {
                Field::SidebarFilter => workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.filter_projects(window, cx);
                }),
                Field::FilesPanel => {
                    window.focus(&workspace.files_panel.focus_handle(cx), cx);
                }
            })
            .unwrap();
        self.cx.run_until_parked();
        assert!(!self.has_keyboard_in_tabs(), "{field:?}");
    }

    fn has_keyboard_in_tabs(&mut self) -> bool {
        self.cx.run_until_parked();
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let area = &workspace.tab_areas[&WorktreeId::new(REPOSITORY)];
                area.focus_handle(cx).contains_focused(window, cx)
            })
            .unwrap()
    }

    fn hear_from_files_panel(&mut self, event: FilesPanelEvent) {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace.files_panel.update(cx, |_, cx| cx.emit(event));
            })
            .unwrap();
    }

    fn index_in_worktree_menu(&mut self, label: &str) -> usize {
        self.window
            .read_with(&self.cx, |workspace, cx| {
                let sidebar = &workspace.sidebar;
                let repository = WorktreeId::new(REPOSITORY);
                let items = sidebar
                    .read(cx)
                    .worktree_menu_items(sidebar, &repository, cx);
                let mut items = items.unwrap().into_iter();
                items.position(|item| item.label_for_test() == Some(label))
            })
            .unwrap()
            .unwrap()
    }

    fn first_pane(&mut self) -> PaneId {
        self.saved(|saved| saved.tabs[0].focused_session_id)
    }
}

#[test]
fn a_file_opened_while_a_field_has_the_keyboard_takes_it() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        keyed.type_in(field);

        keyed
            .window
            .update(&mut keyed.cx, |workspace, window, cx| {
                workspace.show_file_tab(&WorktreeId::new(REPOSITORY), "a.rs", None, window, cx);
            })
            .unwrap();

        assert!(keyed.has_keyboard_in_tabs(), "{field:?}");
    }
}

#[test]
fn a_file_opened_out_of_view_leaves_the_keyboard_in_the_field() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        keyed.type_in(field);

        keyed
            .window
            .update(&mut keyed.cx, |workspace, window, cx| {
                workspace.show_file_tab(&WorktreeId::new(FEATURE), "a.rs", None, window, cx);
            })
            .unwrap();

        assert!(!keyed.has_keyboard_in_tabs(), "{field:?}");
    }
}

#[test]
fn a_changes_row_hands_the_keyboard_to_all_changes_opened_or_turned_to() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        for _ in 0..2 {
            keyed.type_in(field);
            keyed.hear_from_files_panel(FilesPanelEvent::OpenFile(FileOpening {
                worktree: WorktreeId::new(REPOSITORY),
                path: "a.rs".to_owned(),
                line: None,
                found: None,
                page: PanelPage::Changes,
            }));

            assert!(keyed.has_keyboard_in_tabs(), "{field:?}");
        }
    }
}

#[test]
fn the_open_all_changes_button_hands_the_keyboard_to_the_tab() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        keyed.type_in(field);

        click("open-all-changes", &mut keyed.cx);

        assert_eq!(keyed.saved(|saved| saved.all_changes_tabs.len()), 1);
        assert!(keyed.has_keyboard_in_tabs(), "{field:?}");
    }
}

#[test]
fn a_review_row_hands_the_keyboard_to_the_tab_with_its_card() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        let repository = WorktreeId::new(REPOSITORY);
        let comment = crate::review_comments::comment_for_test("a.rs", 1, "a", "Guard it.");
        let id = comment.id;
        let reviews = keyed.folder.path().join("reviews");
        keyed.cx.update(|_, cx| {
            crate::review_comments::set_comments_for_test(reviews, cx);
            crate::review_comments::change_comments(&repository, cx, |it| it.push(comment));
        });
        keyed.type_in(field);

        keyed.hear_from_files_panel(FilesPanelEvent::ShowComment {
            worktree: repository,
            comment: id,
        });

        assert!(keyed.has_keyboard_in_tabs(), "{field:?}");
    }
}

#[test]
fn a_pane_shown_in_the_selected_worktree_takes_the_keyboard_from_a_field() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        let pane = keyed.first_pane();
        for _ in 0..2 {
            keyed.type_in(field);
            keyed
                .window
                .update(&mut keyed.cx, |workspace, _, cx| {
                    let sidebar = &workspace.sidebar;
                    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::ShowPane(pane)));
                })
                .unwrap();
            keyed.cx.run_until_parked();

            assert_eq!(keyed.tab().focused_session_id, pane);
            assert!(keyed.has_keyboard_in_focused_pane(), "{field:?}");
        }
    }
}

type Turn = fn(&mut Workspace, PaneId, TabId, &mut Context<Workspace>);

#[test]
fn turning_to_a_pane_a_tab_or_a_worktree_closes_the_quick_switcher_and_hands_over_the_keyboard() {
    let turns: [Turn; 3] = [
        |workspace, pane, _, cx| assert_eq!(workspace.show_pane(pane, cx), Shown::InView),
        |workspace, _, tab, cx| assert_eq!(workspace.show_tab(tab, cx), Shown::InView),
        |workspace, _, _, cx| {
            let repository = WorktreeId::new(REPOSITORY);
            assert_eq!(workspace.show_worktree(&repository, cx), Shown::InView);
        },
    ];
    for turn in turns {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        let (pane, tab) = (keyed.first_pane(), keyed.tab().id);
        keyed
            .window
            .update(&mut keyed.cx, |workspace, window, cx| {
                workspace.open_quick_switcher(SwitcherScope::All, window, cx);
            })
            .unwrap();
        assert!(!keyed.has_keyboard_in_tabs());

        keyed
            .window
            .update(&mut keyed.cx, |workspace, _, cx| {
                turn(workspace, pane, tab, cx)
            })
            .unwrap();

        assert!(keyed.has_keyboard_in_tabs());
        let is_open = |workspace: &Workspace, _: &App| workspace.quick_switcher.is_some();
        assert!(!keyed.window.read_with(&keyed.cx, is_open).unwrap());
    }
}

#[test]
fn an_action_run_in_the_selected_worktree_takes_the_keyboard_from_a_field() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        keyed.cx.update(|_, cx| {
            let mut settings = ProjectSettings::default();
            settings.actions = vec![ProjectAction::new("Serve", "npm run dev")];
            change(cx, |store| {
                store.set_project_settings(&ProjectId::new(REPOSITORY), settings)
            });
        });
        keyed.type_in(field);

        keyed.cx.update(|_, cx| {
            cx.defer(|cx| {
                crate::project_actions::run_action("Serve", &WorktreeId::new(REPOSITORY), cx);
            });
        });
        keyed.cx.run_until_parked();

        assert_eq!(keyed.saved(|saved| saved.tabs.len()), 3);
        assert!(keyed.has_keyboard_in_focused_pane(), "{field:?}");
    }
}

#[test]
fn a_new_shell_tab_from_the_selected_worktrees_menu_takes_the_keyboard_from_a_field() {
    for field in FIELDS {
        let mut keyed = over_two_tabs_with_the_changes_page_open();
        keyed.type_in(field);

        let new_shell_tab = keyed.index_in_worktree_menu("New Shell Tab");
        click(WORKTREE_MENU_BUTTON, &mut keyed.cx);
        click(&format!("context-menu-item {new_shell_tab}"), &mut keyed.cx);

        assert_eq!(keyed.saved(|saved| saved.tabs.len()), 3);
        assert!(keyed.has_keyboard_in_focused_pane(), "{field:?}");
    }
}
