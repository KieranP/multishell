use std::time::{Duration, Instant};

use gpui::size;

use super::*;

const COLUMNS: u16 = 200;
const ROWS: u16 = 60;
const WARM_UP_PAINTS: usize = 20;
const PAINTS: usize = 400;

/// The machine's own text system, so shaping and rasterizing cost what they
/// cost the app.
fn pane_with_real_text() -> PointedPane {
    let text_system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let pane = DrawnPane::drawn_by(text_system, "", (None, 13.0));
    pane.cx
        .update(|cx| multishell_ui::appearance::load_embedded_faces(cx))
        .unwrap();
    let mut pane = PointedPane::showing(pane, "");
    let grid = pane
        .pane
        .window
        .update(&mut pane.pane.cx, |pane, _, cx| {
            let PaneLayout { cell, insets, .. } = pane.layout.unwrap();
            let grid = TerminalSize {
                columns: COLUMNS,
                rows: ROWS,
                cell_width: (cell.width * 2.0) as u32,
                cell_height: (cell.height * 2.0) as u32,
            };
            pane.open_screen(grid, cx);
            size(
                px(f32::from(COLUMNS) * cell.width + 2.0 * insets.left + 1.0),
                px(f32::from(ROWS) * cell.height + 2.0 * insets.top + 1.0),
            )
        })
        .unwrap();
    pane.visual.simulate_resize(grid);
    pane
}

fn fastest_and_median_paint(pane: &mut PointedPane) -> (Duration, Duration) {
    let mut times: Vec<Duration> = (0..WARM_UP_PAINTS + PAINTS)
        .map(|_| {
            pane.visual.update(|window, cx| {
                let start = Instant::now();
                let painted = window.draw(cx);
                let time = start.elapsed();
                painted.clear(cx);
                time
            })
        })
        .skip(WARM_UP_PAINTS)
        .collect();
    times.sort();
    (times[0], times[PAINTS / 2])
}

fn shown_cells(pane: &mut PointedPane) -> (usize, usize) {
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, _| {
            let frame = pane.screen.as_mut().unwrap().frame();
            let drawn = |row: &multishell_terminal::frame::FrameRow| row.text.chars().count();
            let widest = frame.rows.iter().map(|row| drawn(row)).min().unwrap();
            (widest, frame.rows.len())
        })
        .unwrap()
}

fn screen_of(line: impl Fn(usize) -> String) -> String {
    let rows: Vec<String> = (0..usize::from(ROWS)).map(line).collect();
    format!("\x1b[H{}", rows.join("\r\n"))
}

fn cycled(characters: &str, row: usize) -> String {
    characters
        .chars()
        .cycle()
        .skip(row)
        .take(usize::from(COLUMNS))
        .collect()
}

#[test]
#[ignore = "a measurement: run it alone, in release, with --ignored --nocapture"]
fn how_long_a_full_screen_takes_to_paint() {
    let mut pane = pane_with_real_text();
    let letters = "The quick brown fox jumps over the lazy dog 0123456789. ";
    for (name, screen) in [
        ("plain text", screen_of(|row| cycled(letters, row))),
        (
            "unbroken text",
            screen_of(|row| cycled("abcdefghijklmnopqrstuvwxyz0123456789", row)),
        ),
        (
            "box drawing",
            screen_of(|row| cycled("┌─┬┐│├┼┤└┴┘═║╔╗╚╝╭╮╰╯", row)),
        ),
        ("one line character", screen_of(|row| cycled("─", row))),
        (
            "blocks and braille",
            screen_of(|row| cycled("█▀▄▌▐░▒▓⠿⣿⡇⢸", row)),
        ),
        ("icons", screen_of(|row| cycled("\u{f07b}a\u{e712} ", row))),
        (
            "underlined text",
            format!("\x1b[4m{}\x1b[m", screen_of(|row| cycled(letters, row))),
        ),
        (
            "curly underlined text",
            format!("\x1b[4:3m{}\x1b[m", screen_of(|row| cycled(letters, row))),
        ),
    ] {
        pane.print(&screen);
        assert_eq!(
            shown_cells(&mut pane),
            (usize::from(COLUMNS), usize::from(ROWS))
        );
        let (fastest, median) = fastest_and_median_paint(&mut pane);
        println!("{name}: fastest {fastest:?}, median {median:?}");
    }
}
