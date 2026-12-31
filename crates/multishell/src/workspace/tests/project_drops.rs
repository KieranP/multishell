use super::*;

#[test]
fn a_project_dropped_over_the_lower_half_of_another_projects_worktree_rows_lands_below_it() {
    const OTHER: &str = "/repos/other";
    let (_folder, mut store) = store_with_one_project();
    store.add_project(Path::new(OTHER), None);
    let other = &ProjectId::new(OTHER);
    let other_worktrees = vec![
        Worktree::new(other, other.clone(), "main".to_owned()),
        Worktree::new(
            Path::new("/repos/other-fix"),
            other.clone(),
            "fix".to_owned(),
        ),
    ];
    store.replace_worktrees(other_worktrees, other, &BTreeSet::new());
    let (mut visual, _window) = active_window_over(store);
    let dragged = visual.debug_bounds("project-row /repos/demo").unwrap();
    let over = visual
        .debug_bounds("worktree-row /repos/other-fix")
        .unwrap();
    let left = MouseButton::Left;
    let none = gpui::Modifiers::none();

    visual.simulate_mouse_down(dragged.center(), left, none);
    visual.simulate_mouse_move(
        dragged.center() + gpui::point(px(0.0), px(20.0)),
        left,
        none,
    );
    visual.simulate_mouse_move(over.center(), left, none);
    visual.simulate_mouse_up(over.center(), left, none);
    visual.run_until_parked();

    let order: Vec<ProjectId> = visual.update(|_, cx| {
        saved_workspace(cx)
            .unwrap()
            .projects
            .iter()
            .map(|project| project.id().clone())
            .collect()
    });
    assert_eq!(order, [OTHER, REPOSITORY].map(ProjectId::new));
}
