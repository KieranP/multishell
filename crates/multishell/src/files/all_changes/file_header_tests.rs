use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px, size};

use super::AllChangesTab;
use super::tests::{added_rows, tab_of};

const BUTTON_SIDE: f32 = 24.0;

fn narrow_tab_of<'a>(
    path: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<AllChangesTab>, &'a mut VisualTestContext) {
    let (view, cx) = tab_of(vec![added_rows(&["alpha"])], cx);
    cx.simulate_resize(size(px(360.0), px(400.0)));
    show_path(path, &view, cx);
    (view, cx)
}

fn show_path(path: &str, view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.files[0].change.path = path.to_owned();
        view.rebuild(cx);
    });
    cx.run_until_parked();
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap()
}

#[gpui::test]
fn a_deep_folder_gives_way_to_the_files_name_in_a_narrow_tab(cx: &mut TestAppContext) {
    let path = "crates/multishell/src/components/settings/appearance/themes/preview.rs";
    let (view, cx) = narrow_tab_of(path, cx);

    let name = drawn("all-changes-name 0", cx);
    let open = drawn("all-changes-open 0", cx);
    show_path("preview.rs", &view, cx);
    let bare_name = drawn("all-changes-name 0", cx);

    assert!(name.right() <= open.left(), "{name:?} {open:?}");
    assert_eq!(name.size.width, bare_name.size.width);
}

#[gpui::test]
fn a_name_too_long_for_a_narrow_tab_is_cut_before_the_open_button(cx: &mut TestAppContext) {
    let (_view, cx) = narrow_tab_of(&format!("src/{}.rs", "long_name_".repeat(10)), cx);

    let name = drawn("all-changes-name 0", cx);
    let open = drawn("all-changes-open 0", cx);

    assert!(name.right() <= open.left(), "{name:?} {open:?}");
}

#[gpui::test]
fn the_headers_chevron_and_open_button_are_squares_to_press_around_their_glyphs(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["alpha"])], cx);
    let chevron = drawn("all-changes-collapse 0", cx);
    let open = drawn("all-changes-open 0", cx);
    let near_its_corner = chevron.origin + point(px(3.0), px(3.0));

    cx.simulate_click(near_its_corner, Modifiers::none());

    let square = size(px(BUTTON_SIDE), px(BUTTON_SIDE));
    assert_eq!((chevron.size, open.size), (square, square));
    assert!(view.read_with(cx, |view, _| view.is_collapsed("f000.rs")));
}
