use std::path::PathBuf;

use gpui::{Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use gpui::{point, size};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_test_support::wait::poll_until;

use super::*;
use crate::appearance::ui_font_family;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::scratch_project::scratch;
use crate::theme::default_theme;

fn markdown(text: &str, cx: &gpui::App) -> PageSource {
    PageSource {
        kind: RenderedFileKind::Markdown,
        text: text.into(),
        style: page_style(cx),
    }
}

fn many_lines() -> String {
    (0..200).map(|line| format!("Line {line}\n\n")).collect()
}

fn set_appearance(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Appearance {
            theme: default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            ui_font_family: ui_font_family(cx),
        });
    });
}

fn drawn_page<'a>(
    worktree: PathBuf,
    text: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<RenderedPage>, &'a mut VisualTestContext) {
    set_appearance(cx);
    let (page, cx) = cx.add_window_view(|_, cx| {
        let source = markdown(text, cx);
        RenderedPage::new(&worktree, "README.md".to_owned(), source, cx)
    });
    cx.simulate_resize(size(px(600.0), px(400.0)));
    settled(&page, cx);
    (page, cx)
}

fn until(
    page: &Entity<RenderedPage>,
    cx: &mut VisualTestContext,
    holds: impl Fn(&RenderedPage) -> bool,
) {
    let held = poll_until(Duration::from_secs(60), || {
        cx.run_until_parked();
        page.read_with(cx, |page, _| holds(page))
    });
    assert!(held);
}

fn settled(page: &Entity<RenderedPage>, cx: &mut VisualTestContext) {
    until(page, cx, |page| {
        page.shown.is_some() && page.drawing.is_none()
    });
}

fn painted(page: &Entity<RenderedPage>, cx: &mut VisualTestContext) -> Vec<u32> {
    page.read_with(cx, |page, _| {
        page.shown.as_ref().unwrap().bands.keys().copied().collect()
    })
}

fn first_band(page: &Entity<RenderedPage>, cx: &mut VisualTestContext) -> Arc<RenderImage> {
    page.read_with(cx, |page, _| {
        let shown = page.shown.as_ref().unwrap();
        shown.bands.first_key_value().unwrap().1.clone()
    })
}

fn is_in_atlas(band: &Arc<RenderImage>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.has_image_atlas_entry(band))
}

fn press(page: &Entity<RenderedPage>, stride: Stride, cx: &mut VisualTestContext) {
    let direction = CycleDirection::Next;
    page.update(cx, |page, cx| {
        page.scroll_by_key(&ScrollText { stride, direction }, cx);
    });
}

fn scrolled(page: &Entity<RenderedPage>, cx: &mut VisualTestContext) -> f32 {
    page.read_with(cx, |page, _| -f32::from(page.scroll.offset().y))
}

#[gpui::test]
fn only_the_bands_near_what_is_in_view_are_kept_and_the_rest_leave_the_atlas(
    cx: &mut TestAppContext,
) {
    let (page, cx) = drawn_page(PathBuf::from("/repo"), &many_lines(), cx);
    assert_eq!(painted(&page, cx), [0, 1, 2]);
    let top = first_band(&page, cx);
    assert!(is_in_atlas(&top, cx));

    press(&page, Stride::Whole, cx);
    cx.run_until_parked();
    settled(&page, cx);

    let last = page.read_with(cx, |page, _| {
        page.shown
            .as_ref()
            .unwrap()
            .size
            .height
            .div_ceil(BAND_HEIGHT)
            - 1
    });
    let kept = painted(&page, cx);
    assert!(last > 10);
    assert_eq!(kept.last(), Some(&last));
    assert!(kept.len() <= 4, "{kept:?}");
    assert!(!is_in_atlas(&top, cx));
}

#[gpui::test]
fn a_wheel_scrolls_the_page_and_paints_what_comes_into_view(cx: &mut TestAppContext) {
    let (page, cx) = drawn_page(PathBuf::from("/repo"), &many_lines(), cx);

    cx.simulate_event(ScrollEvent {
        position: point(px(300.0), px(200.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-900.0))),
        modifiers: Modifiers::none(),
        ..ScrollEvent::default()
    });
    settled(&page, cx);

    assert_eq!(scrolled(&page, cx), 900.0);
    let seen = page.read_with(cx, |page, _| page.seen.unwrap());
    let in_view = seen.top / BAND_HEIGHT..=(seen.top + seen.height - 1) / BAND_HEIGHT;
    let kept = painted(&page, cx);
    assert!(in_view.clone().all(|band| kept.contains(&band)), "{kept:?}");
}

#[gpui::test]
fn the_last_page_stays_up_where_it_was_scrolled_until_the_next_is_drawn(cx: &mut TestAppContext) {
    let (page, cx) = drawn_page(PathBuf::from("/repo"), &many_lines(), cx);
    press(&page, Stride::Page, cx);
    settled(&page, cx);
    let before = scrolled(&page, cx);
    assert!(before > 300.0);
    let old_band = first_band(&page, cx);

    let edited = format!("{}The end\n", many_lines());
    page.update(cx, |page, cx| {
        let source = markdown(&edited, cx);
        page.set_source(source, cx);
    });

    assert!(is_in_atlas(&old_band, cx));
    until(&page, cx, |page| {
        page.drawing.is_none() && *page.shown.as_ref().unwrap().source.text == *edited
    });
    assert_eq!(scrolled(&page, cx), before);
    assert!(!is_in_atlas(&old_band, cx));
}

#[gpui::test]
fn a_new_width_lays_the_same_document_out_again_and_a_new_height_does_not(cx: &mut TestAppContext) {
    let text = "word ".repeat(400);
    let (page, cx) = drawn_page(PathBuf::from("/repo"), &text, cx);
    let shown = |cx: &mut VisualTestContext| {
        page.read_with(cx, |page, _| {
            let shown = page.shown.as_ref().unwrap();
            (shown.page.clone(), shown.viewport, shown.size.height)
        })
    };
    let (document, wide, height) = shown(cx);

    cx.simulate_resize(size(px(600.0), px(300.0)));
    settled(&page, cx);
    assert_eq!(shown(cx).1, wide);

    cx.simulate_resize(size(px(300.0), px(300.0)));
    let narrow = wide.width / 2;
    until(&page, cx, |page| {
        page.shown.as_ref().unwrap().viewport.width == narrow && page.drawing.is_none()
    });
    let (same_document, _, taller) = shown(cx);
    assert!(Arc::ptr_eq(&document, &same_document));
    assert!(taller > height);
}

#[gpui::test]
fn a_page_let_go_of_leaves_nothing_in_the_windows_atlas(cx: &mut TestAppContext) {
    struct Holder(Option<Entity<RenderedPage>>);
    impl Render for Holder {
        fn render(&mut self, _: &mut Window, _: &mut Context<Holder>) -> impl IntoElement {
            div().size_full().children(self.0.clone())
        }
    }
    set_appearance(cx);
    let (holder, cx) = cx.add_window_view(|_, cx| {
        let source = markdown("# Hello", cx);
        let page = |cx: &mut Context<RenderedPage>| {
            RenderedPage::new(&PathBuf::from("/repo"), "a.md".to_owned(), source, cx)
        };
        Holder(Some(cx.new(page)))
    });
    let page = holder.read_with(cx, |holder, _| holder.0.clone().unwrap());
    settled(&page, cx);
    let band = first_band(&page, cx);
    assert!(is_in_atlas(&band, cx));

    drop(page);
    holder.update(cx, |holder, cx| {
        holder.0 = None;
        cx.notify();
    });
    cx.run_until_parked();

    assert!(!is_in_atlas(&band, cx));
}

#[test]
fn a_worktrees_image_is_drawn_through_its_hosts_daemon() {
    let mut project = scratch();
    let image = RgbaImage::from_pixel(20, 700, image::Rgba([200, 30, 30, 255]));
    image.save(project.repository.join("tall.png")).unwrap();
    let repository = project.repository.clone();

    let (page, cx) = drawn_page(repository, "![A picture](tall.png)", &mut project.cx);

    until(&page, cx, |page| {
        page.drawing.is_none() && page.shown.as_ref().unwrap().size.height > 700
    });
}
