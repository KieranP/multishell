use gpui::{AppContext, HeadlessAppContext, size};
use gpui_platform_apple::AppleTextSystem;
use gpui_platform_apple::metal_renderer::MetalHeadlessRenderer;
use image::RgbaImage;

use super::*;

const COLUMNS: u16 = 20;
const ROWS: u16 = 4;
const RED: [u8; 3] = [0xff, 0, 0];
const GREEN: [u8; 3] = [0, 0xff, 0];
const BLUE: [u8; 3] = [0, 0, 0xff];
const RED_TEXT: &str = "\x1b[38;2;255;0;0m";
const BLUE_CELL: &str = "\x1b[48;2;0;0;255m";
/// One pixel stretched over one cell.
const GREEN_CELL: &str = "\x1b_Ga=T,C=1,f=24,s=1,v=1,c=1,r=1,q=2,z=";
const GREEN_PIXEL: &str = ";AP8A\x1b\\";

/// What a pane printing `output` puts on the screen.
struct Pixels {
    drawn: RgbaImage,
    cell: (u32, u32),
    grid: (u32, u32),
}

impl Pixels {
    fn of(output: &str, scale: f32) -> Pixels {
        Pixels::configured("", output, scale)
    }

    fn configured(ghostty_config: &str, output: &str, scale: f32) -> Pixels {
        let state_folder = tempfile::tempdir().unwrap();
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(AppleTextSystem::new()),
            Arc::new(()),
            || Ok(Some(Box::new(MetalHeadlessRenderer::new()?))),
        );
        cx.update(|cx| set_up_app(state_folder.path(), ghostty_config, (None, 13.0), cx));
        let window = cx
            .open_window(size(px(300.0), px(120.0)), |window, cx| {
                cx.new(|cx| pane_of_its_own(window, cx))
            })
            .unwrap();
        cx.simulate_window_scale_factor_change(window.into(), scale);
        cx.run_until_parked();
        let mut layout = None;
        cx.update_window(window.into(), |view, window, cx| {
            window.draw(cx).clear(cx);
            let pane = view.downcast::<TerminalPane>().unwrap();
            pane.update(cx, |pane, cx| {
                let laid_out = pane.layout.unwrap();
                let grid = TerminalSize {
                    columns: COLUMNS,
                    rows: ROWS,
                    cell_width: laid_out.cell.width_pixels(),
                    cell_height: laid_out.cell.height_pixels(),
                };
                pane.open_screen(grid, cx);
                pane.apply(vec![SessionUpdate::Output(output.as_bytes().to_vec())], cx);
                layout = Some(laid_out);
            });
            window.draw(cx).clear(cx);
        })
        .unwrap();
        let layout = layout.unwrap();
        let drawn = cx.capture_screenshot(window.into()).unwrap();
        let on_screen = |points: f32| (points * scale).round() as u32;
        Pixels {
            drawn,
            cell: (layout.cell.width_pixels(), layout.cell.height_pixels()),
            grid: (on_screen(layout.insets.left), on_screen(layout.insets.top)),
        }
    }

    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let [red, green, blue, _] = self.drawn.get_pixel(self.grid.0 + x, self.grid.1 + y).0;
        [red, green, blue]
    }

    fn in_window(&self, x: u32, y: u32) -> [u8; 3] {
        let [red, green, blue, _] = self.drawn.get_pixel(x, y).0;
        [red, green, blue]
    }

    fn middle_of(&self, column: u32) -> [u8; 3] {
        self.at(column * self.cell.0 + self.cell.0 / 2, self.cell.1 / 2)
    }
}

#[test]
fn an_image_goes_under_the_backgrounds_under_the_text_or_over_it_by_its_depth() {
    let at = |column: u32, depth: i64| format!("\x1b[1;{column}H{GREEN_CELL}{depth}{GREEN_PIXEL}");
    let pixels = Pixels::of(
        &[
            format!("\x1b[?25l{RED_TEXT}{BLUE_CELL} \x1b[49m {BLUE_CELL}█ █"),
            at(1, -1_500_000_000),
            at(2, -1_500_000_000),
            at(3, -1),
            at(4, -1),
            at(5, 0),
        ]
        .concat(),
        2.0,
    );

    let drawn: Vec<_> = (0..5).map(|column| pixels.middle_of(column)).collect();

    assert_eq!(drawn, [BLUE, GREEN, RED, GREEN, GREEN]);
}

#[test]
fn the_users_background_image_shows_behind_every_cell_with_no_background_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("green.png");
    RgbaImage::from_pixel(2, 2, image::Rgba([0, 0xff, 0, 0xff]))
        .save(&path)
        .unwrap();
    let config = format!(
        "background-image = {}\nbackground-image-fit = cover\n",
        path.display()
    );

    let pixels = Pixels::configured(&config, &format!("\x1b[?25l{BLUE_CELL} \x1b[49m "), 2.0);

    assert_eq!([0, 1].map(|column| pixels.middle_of(column)), [BLUE, GREEN]);
    assert_eq!(pixels.in_window(0, 0), GREEN);
}

#[test]
fn the_padding_takes_the_colour_of_the_cells_beside_it_where_the_user_says_so() {
    let blue_cell = format!("\x1b[?25l{BLUE_CELL} ");
    let beside_the_first_cell = |config: &str| {
        let pixels = Pixels::configured(config, &blue_cell, 2.0);
        let (left, top) = pixels.grid;
        [
            pixels.in_window(left / 2, top + 4),
            pixels.in_window(left + 4, top / 2),
        ]
    };
    let padded = |color: &str| {
        beside_the_first_cell(&format!(
            "window-padding-x = 10\nwindow-padding-y = 10\nwindow-padding-color = {color}\n"
        ))
    };

    assert!(!padded("background").contains(&BLUE));
    let [beside, above] = padded("extend");
    assert_eq!(beside, BLUE);
    assert_ne!(above, BLUE);
    assert_eq!(padded("extend-always"), [BLUE, BLUE]);
}

#[test]
fn a_see_through_background_lets_what_is_under_it_show() {
    let past_the_cursor = |config: &str| Pixels::configured(config, "", 2.0).middle_of(3);
    assert_ne!(
        past_the_cursor(""),
        past_the_cursor("background-opacity = 0")
    );
}

#[test]
fn a_pixel_stretched_over_a_cell_fills_it_and_no_more() {
    let pixels = Pixels::of(&format!("\x1b[?25l {GREEN_CELL}0{GREEN_PIXEL}"), 2.0);
    let (width, height) = pixels.cell;

    assert_ne!(pixels.at(width - 1, 0), GREEN);
    assert_eq!(pixels.at(width, 0), GREEN);
    assert_eq!(pixels.at(2 * width - 1, height - 1), GREEN);
    assert_ne!(pixels.at(2 * width, 0), GREEN);
    assert_ne!(pixels.at(width, height), GREEN);
}

#[test]
fn placeholders_each_show_their_own_piece_of_the_image() {
    let two_pixels = "\x1b_Ga=T,U=1,i=1,f=24,s=2,v=1,c=2,r=1,q=2;AP8AAAD/\x1b\\";
    let second_then_first = "\x1b[38;5;1m\u{10EEEE}\u{0305}\u{030D}\u{10EEEE}\u{0305}\u{0305}";
    let pixels = Pixels::of(&format!("\x1b[?25l{two_pixels}{second_then_first}"), 2.0);

    let (width, height) = pixels.cell;
    assert_eq!(pixels.at(width - 1, height / 2), BLUE);
    assert_eq!(pixels.at(width, height / 2), GREEN);
}

#[test]
fn crossing_lines_join_from_cell_to_cell_with_no_gap_at_a_fractional_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let crosses = format!("\x1b[?25l{RED_TEXT}┼┼┼┼┼┼\r\n┼┼┼┼┼┼");
        let pixels = Pixels::of(&crosses, scale);
        let (width, height) = pixels.cell;

        let across = (0..height).any(|y| (0..6 * width).all(|x| pixels.at(x, y) == RED));
        let down = (0..width).any(|x| (0..2 * height - 1).all(|y| pixels.at(x, y) == RED));

        assert!(across && down, "at {scale}");
    }
}
