use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use image::ImageFormat;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::{
    CommittedImage, DiffLine, FileContent, FileRead, ImageBytes, LineKind, TEXT_SIZE_LIMIT,
};

use super::super::covered_window_tests::{
    choosing_split_colours_the_left_column, opened_in_a_file_tab,
};
use super::super::file_font;
use super::super::file_reads::{Coloring, ReadyContent, built, colored_rows, ready_content};
use super::super::image_copies::tests::encoded;
use super::super::sideways_scroll::ColumnsLook;
use super::tests::{boxed_row, show_deleted, show_rows, shown_tab, step};
use super::*;

const PNG: &str = "logo.png";

fn rows_read(lines: Vec<DiffLine>, path: &str) -> FileRows {
    let content = FileContent::Text {
        lines,
        marks_staging: false,
        has_mode_change: false,
    };
    match ready_content(
        content,
        path,
        Coloring {
            is_waited_for: true,
            split_rule: None,
        },
    ) {
        ReadyContent::Rows(rows, _) => rows,
        _ => panic!("text reads as rows"),
    }
}

fn land_read(
    view: &Entity<FileTab>,
    path: &str,
    content: FileContent,
    is_file_gone: bool,
    cx: &mut VisualTestContext,
) {
    let svg = cx.update(|_, cx| cx.svg_renderer());
    let read = FileRead {
        content,
        is_file_gone,
        change: None,
    };
    view.update(cx, |view, cx| {
        let shows_text = matches!(view.shown, Shown::Text(_));
        let (built, lines_to_color) = built(
            read,
            path,
            view.shown.image_copies(),
            &svg,
            Coloring {
                is_waited_for: shows_text,
                split_rule: None,
            },
        );
        view.land(built, is_file_gone, cx);
        if let Some(lines) = lines_to_color {
            view.color_rows(lines, None, cx);
        }
        cx.notify();
    });
    cx.run_until_parked();
}

fn drawn(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| match &view.shown {
        Shown::Text(rows) => rows
            .unified
            .iter()
            .map(|row| format!("{:?} {}", row.kind, row.text))
            .collect(),
        Shown::Image(copies) => copies
            .drawn()
            .into_iter()
            .map(|(copy, side)| copy.caption(side))
            .collect(),
        Shown::Notice(notice) => vec![notice.text.clone()],
        Shown::Nothing => Vec::new(),
    })
}

fn pictures(sides: &[u32]) -> Vec<String> {
    sides
        .iter()
        .map(|side| format!("{side} × {side} pixels"))
        .collect()
}

fn has_pictures(found: &[String], sides: &[u32]) -> bool {
    let expected = pictures(sides);
    found.len() == expected.len()
        && found
            .iter()
            .zip(&expected)
            .all(|(caption, picture)| caption.contains(picture.as_str()))
}

fn image_beside(bytes: Vec<u8>, committed: CommittedImage) -> FileContent {
    FileContent::Image {
        on_disk: Some(ImageBytes(bytes)),
        committed,
    }
}

fn image_on_disk(bytes: Vec<u8>) -> FileContent {
    image_beside(bytes, CommittedImage::Absent)
}

#[gpui::test]
fn a_committed_copy_git_could_not_read_stays_beside_the_file_as_it_now_is(cx: &mut TestAppContext) {
    let picture = |side| encoded(side, side, ImageFormat::Png);
    let committed = || CommittedImage::Bytes {
        object: "committed".to_owned(),
        bytes: ImageBytes(picture(1)),
    };
    let same = CommittedImage::SameAsOnDisk {
        object: "committed".to_owned(),
    };
    for (first, expected) in [
        (image_beside(picture(2), committed()), vec![1, 3]),
        (image_beside(picture(1), same), vec![1, 3]),
        (image_on_disk(picture(2)), vec![3]),
    ] {
        let (view, cx) = shown_tab(cx);
        land_read(&view, PNG, first, false, cx);

        let unread = image_beside(picture(3), CommittedImage::Unreadable);
        land_read(&view, PNG, unread, false, cx);

        let found = drawn(&view, cx);
        assert!(has_pictures(&found, &expected), "{found:?}");
    }
}

#[gpui::test]
fn a_damaged_image_git_could_not_place_keeps_the_last_copies(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let damaged = || image_beside(vec![0, 1], CommittedImage::Unreadable);
    view.update(cx, |view, _| view.shown = Shown::Nothing);
    land_read(&view, PNG, damaged(), false, cx);
    assert_eq!(drawn(&view, cx), [Notice::unreadable().text]);

    let first = image_on_disk(encoded(4, 4, ImageFormat::Png));
    land_read(&view, PNG, first, false, cx);
    land_read(&view, PNG, damaged(), false, cx);

    let found = drawn(&view, cx);
    assert!(has_pictures(&found, &[4]), "{found:?}");
}

#[gpui::test]
fn the_dot_stays_over_a_read_git_could_not_answer_and_goes_with_one_it_could(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let plain = || Built::Notice(Notice::binary(3));
    view.update(cx, |view, _| {
        view.note_change(Some(ChangeKind::Modified), &plain(), false);
        view.note_change(None, &Built::Unreadable, false);
        assert_eq!(view.change(), Some(ChangeKind::Modified));

        view.note_change(None, &plain(), false);
        assert_eq!(view.change(), None);

        view.note_change(None, &Built::Unreadable, true);
        assert_eq!(view.change(), Some(ChangeKind::Deleted));
        view.is_file_gone = true;
        view.note_change(None, &Built::Unreadable, false);
        assert_eq!(view.change(), None);
    });
}

#[gpui::test]
fn a_file_deleted_with_no_copy_in_git_keeps_the_text_its_tab_last_read(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &["+only", "+here"], cx);

    for _ in 0..2 {
        land_read(&view, "a.rs", FileContent::Missing, true, cx);

        assert_eq!(drawn(&view, cx), ["Context only", "Context here"]);
    }
}

#[gpui::test]
fn each_later_read_of_a_deleted_file_keeps_its_last_text_too(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &[" kept", "-old", "+edited"], cx);

    for _ in 0..3 {
        show_deleted(&view, &["-kept", "-old"], cx);

        assert_eq!(drawn(&view, cx), ["Context kept", "Context edited"]);
    }
}

#[gpui::test]
fn a_tab_opened_on_a_deleted_file_follows_its_committed_text(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.shown = Shown::Nothing);

    show_deleted(&view, &["-first"], cx);
    show_deleted(&view, &["-second"], cx);

    assert_eq!(drawn(&view, cx), ["Removed second"]);
}

#[gpui::test]
fn a_read_git_could_not_answer_keeps_the_rows_the_selection_and_the_box(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &[" a", "+b"], cx);
    assert_eq!(step(&view, CycleDirection::Next, cx), Some(1));
    cx.simulate_keystrokes("cmd-a");
    view.update(cx, |view, _| view.stepped = Some(0));

    land_read(&view, "a.rs", FileContent::Unreadable, false, cx);

    assert_eq!(drawn(&view, cx), ["Context a", "Added b"]);
    assert_eq!(boxed_row(&view, cx), Some(1));
    assert!(view.read_with(cx, |view, _| view.selection.is_some()));
}

#[gpui::test]
fn a_deleted_file_that_comes_back_unreadable_is_not_drawn_as_its_old_text(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &["+b"], cx);
    show_deleted(&view, &["-b"], cx);

    land_read(&view, "a.rs", FileContent::Unreadable, false, cx);

    assert_eq!(drawn(&view, cx), [Notice::unreadable().text]);
}

#[gpui::test]
fn a_deleted_images_tab_keeps_the_copy_it_last_read_over_every_later_read(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let on_disk = encoded(9, 9, ImageFormat::Png);
    land_read(&view, PNG, image_on_disk(on_disk), false, cx);

    for _ in 0..2 {
        land_read(&view, PNG, FileContent::Missing, true, cx);

        let found = drawn(&view, cx);
        assert!(has_pictures(&found, &[9]), "{found:?}");
    }
}

#[gpui::test]
fn an_image_is_drawn_by_its_bytes_whatever_format_its_name_gives(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);

    let content = image_on_disk(encoded(7, 7, ImageFormat::Tiff));
    land_read(&view, PNG, content, false, cx);

    let found = drawn(&view, cx);
    assert!(has_pictures(&found, &[7]), "{found:?}");
}

#[gpui::test]
fn an_image_no_decoder_reads_says_it_is_binary_or_too_large(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let past_the_text_cap = TEXT_SIZE_LIMIT + 1;

    let broken = image_on_disk(vec![0x89, 0x50, 0x00]);
    land_read(&view, PNG, broken, false, cx);
    assert_eq!(drawn(&view, cx), [Notice::binary(3).text]);

    let large = image_on_disk(vec![0; usize::try_from(past_the_text_cap).unwrap()]);
    land_read(&view, PNG, large, false, cx);
    assert_eq!(
        drawn(&view, cx),
        [Notice::too_large(past_the_text_cap).text]
    );
}

#[test]
fn a_shebang_changed_on_disk_names_the_language_over_the_committed_one_listed_first() {
    let lines = [
        DiffLine::new(LineKind::Removed, Some(1), None, "set -e"),
        DiffLine::new(LineKind::Added, None, Some(1), "#!/bin/bash"),
        DiffLine::new(LineKind::Added, None, Some(2), "echo hi"),
    ];

    let removed = DiffLine::new(LineKind::Removed, Some(1), None, "#!/bin/bash");

    let colored = |lines: Vec<DiffLine>| rows_read(lines, "deploy");
    let rows = colored(lines.to_vec());
    let deleted = colored(vec![removed]);

    assert!(!rows.unified[1].spans.is_empty());
    assert!(!deleted.unified[0].spans.is_empty());
}

fn rust_text(text: &str) -> FileContent {
    let line = DiffLine::new(LineKind::Context, Some(1), Some(1), text);
    FileContent::Text {
        lines: vec![line],
        marks_staging: false,
        has_mode_change: false,
    }
}

fn text_shown(view: &FileTab) -> Option<Arc<FileRows>> {
    match &view.shown {
        Shown::Text(rows) => Some(rows.clone()),
        _ => None,
    }
}

fn colored_ranges(view: &FileTab) -> Option<usize> {
    let rows = text_shown(view)?;
    Some(rows.unified.iter().map(|row| row.spans.len()).sum())
}

#[gpui::test]
fn a_first_read_shows_its_text_before_its_colours_and_a_later_one_comes_with_them(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let svg = cx.update(|_, cx| cx.svg_renderer());
    let read = |text: &str| FileRead {
        content: rust_text(text),
        is_file_gone: false,
        change: None,
    };

    view.update(cx, |view, cx| {
        view.shown = Shown::Nothing;
        let (first, lines) = built(
            read("fn first() {}"),
            "a.rs",
            None,
            &svg,
            Coloring {
                is_waited_for: false,
                split_rule: None,
            },
        );
        view.land(first, false, cx);
        assert_eq!(colored_ranges(view), Some(0));
        view.color_rows(lines.unwrap(), None, cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| colored_ranges(view)) > Some(0));

    view.update(cx, |view, cx| {
        let (later, lines) = built(
            read("fn later() {}"),
            "a.rs",
            None,
            &svg,
            Coloring {
                is_waited_for: true,
                split_rule: None,
            },
        );
        view.land(later, false, cx);
        assert!(colored_ranges(view) > Some(0));
        assert!(lines.is_none());
    });
}

#[gpui::test]
fn a_first_reads_colouring_counts_in_the_wait_before_the_next(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| {
        view.shown = Shown::Nothing;
        view.read_pace = ReadPace::default();
    });

    land_read(&view, "a.rs", rust_text("fn first() {}"), false, cx);

    assert!(view.read_with(cx, |view, _| view.read_pace.last_cost) > Duration::ZERO);
}

#[gpui::test]
fn colours_land_in_the_columns_already_measured_for_their_text(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let lines = vec![DiffLine::new(
        LineKind::Context,
        Some(1),
        Some(1),
        "fn a() {}",
    )];
    let rows = rows_read(lines.clone(), "notes");
    view.update(cx, |view, cx| {
        view.land(Built::Text(rows.clone()), false, cx);
        cx.notify();
    });
    cx.run_until_parked();

    view.update(cx, |view, cx| {
        let look = ColumnsLook {
            font: file_font(cx).0,
            font_size: file_font(cx).1,
            is_split: false,
        };
        let uncolored = text_shown(view).unwrap();
        view.land_colors(&uncolored, colored_rows(rows, &lines, "a.rs", None), cx);

        let measured = view.measured_columns.as_ref().unwrap();
        assert!(measured.are_of(&text_shown(view).unwrap(), &look));
        assert!(!measured.columns[0].rows[0].spans.is_empty());
    });
}

#[gpui::test]
fn colours_of_a_text_no_longer_shown_are_dropped(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let svg = cx.update(|_, cx| cx.svg_renderer());
    let uncolored = |text: &str| {
        let read = FileRead {
            content: rust_text(text),
            is_file_gone: false,
            change: None,
        };
        let coloring = Coloring {
            is_waited_for: false,
            split_rule: None,
        };
        built(read, "a.rs", None, &svg, coloring)
    };
    let second = uncolored("fn second() {}").0;
    let notice = Built::Notice(Notice::binary(3));

    for (later, expected) in [
        (second, "Context fn second() {}".to_owned()),
        (notice, Notice::binary(3).text),
    ] {
        view.update(cx, |view, cx| {
            let (first, lines) = uncolored("fn first() {}");
            view.land(first, false, cx);
            view.color_rows(lines.unwrap(), None, cx);
            view.land(later, false, cx);
        });
        cx.run_until_parked();

        assert_eq!(drawn(&view, cx), [expected]);
    }
}

#[test]
fn choosing_split_colours_its_left_column_from_the_committed_text() {
    let (mut opened, view) = opened_in_a_file_tab();
    choosing_split_colours_the_left_column(&mut opened, &view);
}
