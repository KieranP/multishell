//! The images programs show by the Kitty graphics protocol: where each one is
//! and its pixels, as the window draws them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::RenderImage;
use image::{Frame, RgbaImage, imageops};
use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
use libghostty_vt::kitty::graphics::{Graphics, Image, ImageFormat};
use libghostty_vt::render::{ImageIteration, ImageIterator, Snapshot};

use super::Screen;
use crate::frame::{IMAGE_BORDER, ImageSource, PlacedImage};

/// The least every graphics card GPUI runs on takes; GPUI draws none larger.
const LONGEST_DRAWN_SIDE: u32 = 8192 - 2 * IMAGE_BORDER;
/// Ghostty's own: no animation redraws the window more often than 120 Hz.
const SHORTEST_ANIMATION_FRAME: Duration = Duration::from_millis(8);

pub(super) struct ImageReader {
    iterator: ImageIterator<'static>,
    /// The render state's count as the list was last read.
    read_at: Option<u64>,
    /// By generation, which no two images or animation frames share. Only
    /// those placed on screen; dropping one frees its texture too.
    pixels: HashMap<u64, Arc<RenderImage>>,
}

impl ImageReader {
    pub(super) fn new() -> Result<ImageReader, Error> {
        Ok(ImageReader {
            iterator: ImageIterator::new()?,
            read_at: None,
            pixels: HashMap::new(),
        })
    }

    #[cfg(test)]
    pub(super) fn has_no_pixels(&self) -> bool {
        self.pixels.is_empty()
    }

    /// Reads the list again only where it changed, so a screen with no images
    /// costs one comparison.
    pub(super) fn update(
        &mut self,
        terminal: &Terminal<'_>,
        snapshot: &Snapshot<'static, '_>,
        images: &mut Vec<PlacedImage>,
    ) {
        let Ok(generation) = snapshot.image_placements_generation() else {
            return;
        };
        if self.read_at.replace(generation) == Some(generation) {
            return;
        }
        images.clear();
        let mut shown = HashMap::new();
        if let Ok(graphics) = terminal.kitty_graphics()
            && let Ok(mut placements) = self.iterator.update(snapshot)
        {
            let mut by_depth = Vec::new();
            while let Some(placement) = placements.next() {
                // A protocol a later libghostty adds is not one read here.
                let Ok(generation) = placement.protocol().and(placement.image_generation()) else {
                    continue;
                };
                let known = shown.get(&generation).or(self.pixels.get(&generation));
                if let Ok(Some(placed)) = placed_image(placement, &graphics, known) {
                    shown.insert(generation, Arc::clone(&placed.pixels));
                    by_depth.push((placement.z().unwrap_or(0), placed));
                }
            }
            by_depth.sort_by_key(|(z, placed)| (placed.layer as i32, *z));
            images.extend(by_depth.into_iter().map(|(_, placed)| placed));
        }
        self.pixels = shown;
    }
}

fn placed_image(
    placement: &ImageIteration<'_, '_>,
    graphics: &Graphics<'_>,
    known: Option<&Arc<RenderImage>>,
) -> Result<Option<PlacedImage>, Error> {
    let Some(image) = graphics.image(placement.image_id()?) else {
        return Ok(None);
    };
    let image_size = (image.width()?, image.height()?);
    let pixels = match known {
        Some(pixels) => Arc::clone(pixels),
        None => match drawable(&image, image_size)? {
            Some(pixels) => Arc::new(pixels),
            None => return Ok(None),
        },
    };
    Ok(Some(PlacedImage {
        layer: placement.layer()?,
        column: placement.viewport_col()?,
        row: placement.viewport_row()?,
        offset: (placement.cell_offset_x()?, placement.cell_offset_y()?),
        size: (placement.pixel_width()?, placement.pixel_height()?),
        source: ImageSource {
            left: placement.source_x()?,
            top: placement.source_y()?,
            width: placement.source_width()?,
            height: placement.source_height()?,
            image_size,
        },
        pixels,
    }))
}

fn drawable(image: &Image<'_>, (width, height): (u32, u32)) -> Result<Option<RenderImage>, Error> {
    let Some(data) = image.data()? else {
        return Ok(None);
    };
    let Some(bytes) = blue_first(data, image.format()?) else {
        return Ok(None);
    };
    Ok(RgbaImage::from_raw(width, height, bytes)
        .map(|whole| RenderImage::new([Frame::new(bordered(&shrunk_to_draw(whole)))])))
}

pub(crate) fn shrunk_to_draw(whole: RgbaImage) -> RgbaImage {
    let (width, height) = whole.dimensions();
    let longest = width.max(height);
    if longest <= LONGEST_DRAWN_SIDE {
        return whole;
    }
    let fit = |side: u32| {
        let shrunk = u64::from(side) * u64::from(LONGEST_DRAWN_SIDE) / u64::from(longest);
        (shrunk as u32).max(1)
    };
    imageops::thumbnail(&whole, fit(width), fit(height))
}

/// GPUI keeps small images side by side in one texture, so an enlarged one
/// would blend with its neighbour at its edges. This has it blend with itself.
fn bordered(image: &RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    let border = IMAGE_BORDER as usize;
    let row_bytes = width as usize * 4;
    let mut bytes = Vec::with_capacity((row_bytes + 8 * border) * (height as usize + 2 * border));
    let mut rows = image.as_raw().chunks_exact(row_bytes).peekable();
    let mut push_row = |row: &[u8], times: usize| {
        let first_pixel = row.first_chunk::<4>();
        let last_pixel = row.last_chunk::<4>();
        for _ in 0..times {
            bytes.extend(first_pixel.into_iter().flatten());
            bytes.extend_from_slice(row);
            bytes.extend(last_pixel.into_iter().flatten());
        }
    };
    if let Some(first) = rows.peek() {
        push_row(first, border);
    }
    while let Some(row) = rows.next() {
        let is_last = rows.peek().is_none();
        push_row(row, if is_last { 1 + border } else { 1 });
    }
    RgbaImage::from_raw(width + 2 * IMAGE_BORDER, height + 2 * IMAGE_BORDER, bytes)
        .unwrap_or_default()
}

/// GPUI takes its pixels as blue, green, red and alpha.
fn blue_first(data: &[u8], format: ImageFormat) -> Option<Vec<u8>> {
    match format {
        ImageFormat::Rgba => Some(converted(data, |[r, g, b, a]| [b, g, r, a])),
        ImageFormat::Rgb => Some(converted(data, |[r, g, b]| [b, g, r, 0xff])),
        ImageFormat::GrayAlpha => Some(converted(data, |[gray, a]| [gray, gray, gray, a])),
        ImageFormat::Gray => Some(converted(data, |[gray]| [gray, gray, gray, 0xff])),
        _ => None,
    }
}

fn converted<const LENGTH: usize>(
    data: &[u8],
    convert: impl Fn([u8; LENGTH]) -> [u8; 4],
) -> Vec<u8> {
    let (pixels, _) = data.as_chunks::<LENGTH>();
    let mut converted = vec![0; pixels.len() * 4];
    let (places, _) = converted.as_chunks_mut::<4>();
    for (place, pixel) in places.iter_mut().zip(pixels) {
        *place = convert(*pixel);
    }
    converted
}

impl Screen {
    /// Moves playing animations on to the frame due now; returns how long
    /// until the next one, where any plays.
    pub fn advance_animations(&mut self, opened_for: Duration) -> Option<Duration> {
        let now = opened_for.as_millis() as u64;
        let mut graphics = self.terminal.kitty_graphics().ok()?;
        let due = graphics.tick_animation(now).ok()??;
        Some(Duration::from_millis(due.saturating_sub(now)).max(SHORTEST_ANIMATION_FRAME))
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use gpui::{DevicePixels, size};
    use libghostty_vt::render::ImageLayer;
    use libghostty_vt::terminal::ScrollViewport;
    use multishell_core::shared::terminal::TerminalSize;
    use multishell_ui::theme::default_theme;

    use super::*;
    use crate::config::TerminalSettings;
    use crate::screen::tests::{screen, screen_of};
    use crate::terminal_colors::TerminalColors;

    /// One of `keys`' choosing, 8 pixels wide and 16 tall as a cell is.
    fn cell_sized(keys: &str) -> String {
        let pixels = BASE64.encode([10, 20, 30].repeat(8 * 16));
        format!("\x1b_Gf=24,s=8,v=16,{keys};{pixels}\x1b\\")
    }

    fn places(screen: &mut Screen) -> Vec<(i32, i32)> {
        let images = &screen.frame().images;
        images.iter().map(|it| (it.column, it.row)).collect()
    }

    #[test]
    fn an_image_is_placed_at_the_cursor_in_its_own_size_with_its_colours() {
        let mut screen = screen();
        screen.write(b"ab");
        screen.write(cell_sized("a=T,i=1").as_bytes());

        let [image] = &screen.frame().images[..] else {
            panic!("not one image");
        };

        assert_eq!((image.column, image.row), (2, 0));
        assert_eq!(image.size, (8, 16));
        assert_eq!(image.layer, ImageLayer::AboveText);
        assert_eq!(image.pixels.as_bytes(0).unwrap()[..4], [30, 20, 10, 0xff]);
        let with_border = size(DevicePixels(10), DevicePixels(18));
        assert_eq!(image.pixels.size(0), with_border);
    }

    #[test]
    fn images_are_listed_lowest_first_each_in_its_layer() {
        let mut screen = screen();
        for (id, depth) in [(1, 5), (2, -1), (3, -1_500_000_000), (4, 1)] {
            let sent = cell_sized(&format!("a=T,C=1,i={id},z={depth}"));
            screen.write(sent.as_bytes());
        }

        let layers: Vec<_> = screen.frame().images.iter().map(|it| it.layer).collect();

        assert_eq!(
            layers,
            [
                ImageLayer::BelowBackground,
                ImageLayer::BelowText,
                ImageLayer::AboveText,
                ImageLayer::AboveText,
            ]
        );
    }

    #[test]
    fn an_image_scrolls_with_its_text_and_keeps_its_pixels_as_it_moves() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,i=1,r=3,c=3").as_bytes());
        let before = screen.frame().images[0].clone();
        screen.write(b"\r\n\n");

        let after = screen.frame().images[0].clone();
        screen.write(b"\n\n\n\n");
        let scrolled_away = places(&mut screen);
        screen.scroll(ScrollViewport::Top);

        assert_eq!((before.row, after.row), (0, -1));
        assert!(Arc::ptr_eq(&before.pixels, &after.pixels));
        assert!(scrolled_away.is_empty());
        assert_eq!(places(&mut screen), [(0, 0)]);
    }

    #[test]
    fn a_deleted_image_goes_and_so_does_one_cleared_with_the_screen() {
        for removal in ["\x1b_Ga=d\x1b\\", "\x1b_Ga=d,d=I,i=1\x1b\\", "\x1b[2J"] {
            let mut screen = screen();
            screen.write(cell_sized("a=T,i=1").as_bytes());
            assert_eq!(places(&mut screen), [(0, 0)]);

            screen.write(removal.as_bytes());

            assert!(places(&mut screen).is_empty(), "{removal:?}");
            assert!(screen.shown.borrow().builder.has_no_image_pixels());
        }
    }

    #[test]
    fn an_image_sent_again_under_its_number_shows_its_new_pixels() {
        let mut screen = screen();
        screen.write(b"\x1b_Ga=T,C=1,f=24,s=1,v=1,i=1;/wAA\x1b\\");
        let first = screen.frame().images[0].pixels.clone();
        screen.write(b"\x1b_Ga=T,C=1,f=24,s=1,v=1,i=1;AAD/\x1b\\");

        let second = &screen.frame().images[0].pixels;

        assert_eq!(first.as_bytes(0).unwrap(), [0, 0, 0xff, 0xff].repeat(9));
        assert_eq!(second.as_bytes(0).unwrap(), [0xff, 0, 0, 0xff].repeat(9));
    }

    #[test]
    fn placeholder_characters_show_their_piece_of_the_image_and_no_glyph() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,U=1,i=1,c=2,r=1").as_bytes());
        screen.write("\x1b[38;5;1m\u{10EEEE}\u{0305}\u{0305}\u{10EEEE}\u{0305}\u{030D}".as_bytes());

        let frame = screen.frame();

        let [image] = &frame.images[..] else {
            panic!("{:?}", frame.images);
        };
        assert_eq!((image.column, image.row), (0, 0));
        assert_eq!(image.layer, ImageLayer::BelowText);
        assert!(!frame.rows[0].text.contains('\u{10EEEE}'));
    }

    #[test]
    fn with_a_storage_limit_of_nothing_no_image_shows() {
        let settings = TerminalSettings {
            image_storage_limit: 0,
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(20, 4, &settings);
        screen.write(cell_sized("a=T,i=1").as_bytes());

        assert!(places(&mut screen).is_empty());
    }

    #[test]
    fn an_animation_says_when_its_next_frame_is_due_and_a_still_image_never_does() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,i=1").as_bytes());
        assert_eq!(screen.advance_animations(Duration::ZERO), None);

        screen.write(cell_sized("a=f,i=1,z=500").as_bytes());
        screen.write(b"\x1b_Ga=a,i=1,s=3,v=1,r=1,z=500\x1b\\");

        let next = screen
            .advance_animations(Duration::from_millis(10))
            .unwrap();
        assert!(next <= Duration::from_millis(500) && next > Duration::from_millis(100));
    }

    #[test]
    fn an_image_too_large_for_a_graphics_card_is_drawn_from_a_smaller_copy() {
        let sent = BASE64.encode(vec![7; 27000]);
        let mut screen = screen();
        screen.write(format!("\x1b_Ga=T,f=24,s=9000,v=1,i=1,c=2,r=1;{sent}\x1b\\").as_bytes());

        let frame = screen.frame();
        let Some(image) = frame.images.first() else {
            panic!("no image");
        };

        assert_eq!(i32::from(image.pixels.size(0).width), 8192);
        assert_eq!(image.source.image_size, (9000, 1));
    }

    #[test]
    fn a_playing_animation_shows_each_frame_once_its_time_comes_and_stops_at_its_last() {
        let mut screen = screen();
        screen.write(b"\x1b_Ga=T,C=1,f=24,s=1,v=1,i=1,q=2;/wAA\x1b\\");
        screen.write(b"\x1b_Ga=f,f=24,s=1,v=1,i=1,z=20,q=2;AAD/\x1b\\");
        screen.write(b"\x1b_Ga=a,i=1,r=1,z=20,q=2\x1b\\\x1b_Ga=a,i=1,s=3,v=2,q=2\x1b\\");
        let shown = |screen: &mut Screen| {
            let pixels = &screen.frame().images[0].pixels;
            pixels.as_bytes(0).unwrap()[..4].to_vec()
        };
        let mut changes = Vec::new();
        for milliseconds in (0..=200).step_by(5) {
            screen.advance_animations(Duration::from_millis(milliseconds));
            let pixel = shown(&mut screen);
            if changes.last().is_none_or(|(_, last)| *last != pixel) {
                changes.push((milliseconds, pixel));
            }
        }

        let (red, blue) = (vec![0, 0, 0xff, 0xff], vec![0xff, 0, 0, 0xff]);
        assert_eq!(changes, [(0, red), (20, blue)]);
        assert_eq!(screen.advance_animations(Duration::from_millis(200)), None);
    }

    #[test]
    fn an_image_given_in_cells_follows_a_change_of_cell_size() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,i=1,c=2,r=1").as_bytes());
        let before = screen.frame().images[0].size;

        let size = TerminalSize {
            columns: 20,
            rows: 4,
            cell_width: 16,
            cell_height: 32,
        };
        screen.resize(size).unwrap();

        assert_eq!(
            (before, screen.frame().images[0].size),
            ((16, 16), (32, 32))
        );
    }

    #[test]
    fn the_alternate_screen_shows_its_own_images_and_leaving_it_brings_the_others_back() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,i=1").as_bytes());

        screen.write(b"\x1b[?1049h");
        let on_alternate = places(&mut screen);
        screen.write(b"\x1b[?1049l");

        assert!(on_alternate.is_empty());
        assert_eq!(places(&mut screen), [(0, 0)]);
    }

    #[test]
    fn lowering_the_storage_limit_to_nothing_takes_the_images_shown_away() {
        let mut screen = screen();
        screen.write(cell_sized("a=T,i=1").as_bytes());
        assert_eq!(places(&mut screen), [(0, 0)]);

        let settings = TerminalSettings {
            image_storage_limit: 0,
            ..TerminalSettings::default()
        };
        let colors = TerminalColors::new(default_theme(), &settings);
        screen.set_settings(&settings, &colors).unwrap();

        assert!(places(&mut screen).is_empty());
    }
}
