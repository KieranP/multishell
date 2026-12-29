use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use gpui::{ClipboardItem, Image, ImageFormat};
use image::{DynamicImage, RgbaImage};
use multishell_test_support::scratch::scratch_dir;
use tiff::encoder::colortype::{ColorType, RGBA8};
use tiff::encoder::{TiffEncoder, TiffValue};
use tiff::tags::{PhotometricInterpretation, SampleFormat, Tag};

use super::dropped_files::FilesOverPane;
use super::*;
use crate::drops_directory::DropsDirectory;

pub(super) struct PaneWithDrops {
    pub(super) files: FilesOverPane,
    drops: PathBuf,
    _scratch: TempDir,
}

impl PaneWithDrops {
    pub(super) fn new(files: FilesOverPane) -> PaneWithDrops {
        PaneWithDrops::with_drops_named("drops", files)
    }

    fn with_drops_named(name: &str, files: FilesOverPane) -> PaneWithDrops {
        let scratch = scratch_dir("drops");
        let drops = scratch.path().join(name);
        files
            .pane
            .cx
            .update(|cx| cx.set_global(DropsDirectory(drops.clone())));
        PaneWithDrops {
            files,
            drops,
            _scratch: scratch,
        }
    }

    pub(super) fn copy(&self, images: &[(ImageFormat, &[u8])], text: Option<&str>) {
        let mut entries: Vec<_> = images
            .iter()
            .map(|(format, bytes)| Image::from_bytes(*format, bytes.to_vec()).into())
            .collect();
        entries.extend(text.map(|text| text.to_owned().into()));
        self.files
            .pane
            .cx
            .write_to_clipboard(ClipboardItem { entries });
    }

    pub(super) fn paste(&mut self) {
        self.files.pane.press(KeybindAction::PasteFromClipboard);
    }

    pub(super) fn typed_before_end(&mut self) -> String {
        self.files.typed_before_end().replace("\r\n", "")
    }

    pub(super) fn saved(&self) -> Vec<PathBuf> {
        let mut saved: Vec<PathBuf> = entries_of(&self.drops)
            .iter()
            .flat_map(|directory| entries_of(directory))
            .collect();
        saved.sort();
        saved
    }
}

fn entries_of(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .collect()
}

#[test]
fn a_copied_image_is_saved_as_it_came_and_its_path_typed() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Jpeg, b"a jpeg")], None);

    pane.paste();

    let saved = pane.saved();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].ends_with("pasted-image.jpg"));
    assert_eq!(fs::read(&saved[0]).unwrap(), b"a jpeg");
    let typed = pane.typed_before_end();
    assert!(typed.ends_with(saved[0].to_str().unwrap()), "{typed:?}");
}

#[test]
fn several_copied_images_are_files_of_one_directory_mentioned_at_an_agent() {
    let mut pane = PaneWithDrops::new(FilesOverPane::with_claude_in("/repos/demo"));
    pane.copy(
        &[(ImageFormat::Png, b"one"), (ImageFormat::Gif, b"two")],
        None,
    );

    pane.paste();

    let saved = pane.saved();
    assert_eq!(entries_of(&pane.drops).len(), 1);
    assert!(saved[0].ends_with("pasted-image-2.gif"));
    assert!(saved[1].ends_with("pasted-image.png"));
    let typed = pane.typed_before_end();
    let mentions = format!("@{} @{}", saved[1].display(), saved[0].display());
    assert!(typed.ends_with(&mentions), "{typed:?}");
}

#[test]
fn text_beside_an_image_is_pasted_and_blank_text_is_not() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Png, b"cells")], Some("A1"));
    pane.paste();
    assert!(pane.saved().is_empty());

    for blank in ["", " \n", "\u{FFFC}\n"] {
        pane.copy(&[(ImageFormat::Png, blank.as_bytes())], Some(blank));
        pane.paste();
    }

    assert_eq!(pane.saved().len(), 3);
    assert!(pane.typed_before_end().contains("A1/"));
}

#[test]
fn blank_text_alone_is_pasted_as_it_is() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[], Some("   "));

    pane.paste();

    let typed = pane.typed_before_end();
    assert!(typed.ends_with("   "), "{typed:?}");
}

#[test]
fn one_copy_pasted_again_is_one_file_dated_by_the_last_paste() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Png, b"shot")], None);
    pane.paste();
    let directory = entries_of(&pane.drops).remove(0);
    let last_week = SystemTime::now() - Duration::from_secs(7 * 24 * 60 * 60);
    let dated = || fs::metadata(&directory).unwrap().modified().unwrap();
    let handle = fs::File::open(&directory).unwrap();
    handle.set_modified(last_week).unwrap();

    pane.files.press_paste_from_helper();
    assert_eq!(dated(), last_week);

    pane.paste();
    assert!(dated() > last_week + Duration::from_secs(60 * 60));
    assert_eq!(pane.saved().len(), 1);
}

#[test]
fn a_copy_whose_file_was_swept_is_saved_again() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Png, b"shot")], None);
    pane.paste();
    fs::remove_dir_all(entries_of(&pane.drops).remove(0)).unwrap();

    pane.paste();

    assert_eq!(pane.saved().len(), 1);
}

#[test]
fn a_paste_key_the_helper_presses_saves_no_image_and_types_the_path_of_one_saved() {
    let mut pane = PaneWithDrops::new(FilesOverPane::with_claude_in("/repos/demo"));
    pane.copy(&[(ImageFormat::Png, b"shot")], None);
    pane.files.press_paste_from_helper();
    assert!(!pane.drops.exists());

    pane.paste();
    pane.files.press_paste_from_helper();

    let saved = pane.saved();
    assert_eq!(saved.len(), 1);
    let typed = pane.typed_before_end();
    let path = saved[0].display();
    assert!(typed.ends_with(&format!("@{path}{path}")), "{typed:?}");
}

#[test]
fn an_image_whose_path_is_left_out_leaves_no_file() {
    let mut pane = PaneWithDrops::with_drops_named("two\nlines", FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Png, b"shot")], None);

    pane.paste();
    pane.paste();

    assert!(pane.drops.exists());
    assert!(entries_of(&pane.drops).is_empty());
    assert!(!pane.typed_before_end().contains("lines"));
}

#[test]
fn a_tiff_is_saved_as_a_png_of_the_same_pixels() {
    let pixels = RgbaImage::from_fn(3, 2, |x, y| {
        image::Rgba([x as u8 * 80, y as u8 * 90, 7, 255])
    });
    let mut tiff = std::io::Cursor::new(Vec::new());
    DynamicImage::from(pixels.clone())
        .write_to(&mut tiff, image::ImageFormat::Tiff)
        .unwrap();
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Tiff, tiff.get_ref())], None);

    pane.paste();

    let saved = pane.saved();
    assert!(saved[0].ends_with("pasted-image.png"));
    assert_eq!(image::open(&saved[0]).unwrap().to_rgba8(), pixels);
}

fn tiff_of<Colors: ColorType>(samples: &[Colors::Inner], extra: Option<u16>) -> Vec<u8>
where
    [Colors::Inner]: TiffValue,
{
    let mut tiff = std::io::Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut tiff).unwrap();
    let mut image = encoder.new_image::<Colors>(2, 1).unwrap();
    if let Some(extra) = extra {
        let extra = &[extra][..];
        image.encoder().write_tag(Tag::ExtraSamples, extra).unwrap();
    }
    image.write_data(samples).unwrap();
    tiff.into_inner()
}

const HALF: u16 = 0x3800;
const ONE: u16 = 0x3C00;

struct HalfFloats<const SAMPLES: usize>;

impl<const SAMPLES: usize> ColorType for HalfFloats<SAMPLES> {
    type Inner = u16;
    const TIFF_VALUE: PhotometricInterpretation = PhotometricInterpretation::RGB;
    const BITS_PER_SAMPLE: &'static [u16] = &[16; SAMPLES];
    const SAMPLE_FORMAT: &'static [SampleFormat] = &[SampleFormat::IEEEFP; SAMPLES];

    fn horizontal_predict(_: &[u16], _: &mut Vec<u16>) {}
}

#[test]
fn a_tiffs_see_through_parts_keep_their_colours_whether_or_not_it_multiplied_them_in() {
    const MULTIPLIED_IN: Option<u16> = Some(1);
    const LEFT_ALONE: Option<u16> = Some(2);
    let see_through_red_then_nothing = [255, 0, 0, 128, 0, 0, 0, 0];
    let tiffs = [
        tiff_of::<RGBA8>(&[128, 0, 0, 128, 0, 0, 0, 0], MULTIPLIED_IN),
        tiff_of::<RGBA8>(&see_through_red_then_nothing, LEFT_ALONE),
        tiff_of::<HalfFloats<4>>(&[HALF, 0, 0, HALF, 0, 0, 0, 0], MULTIPLIED_IN),
        tiff_of::<HalfFloats<4>>(&[ONE, 0, 0, HALF, 0, 0, 0, 0], LEFT_ALONE),
    ];
    for (index, tiff) in tiffs.iter().enumerate() {
        let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
        pane.copy(&[(ImageFormat::Tiff, tiff)], None);

        pane.paste();

        let saved = pane.saved();
        assert_eq!(saved.len(), 1, "{index}");
        let pixels = image::open(&saved[0]).unwrap().to_rgba8();
        assert_eq!(pixels.as_raw()[..], see_through_red_then_nothing, "{index}");
    }
}

#[test]
fn a_tiff_of_half_floats_with_no_alpha_is_saved_too() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    let tiff = tiff_of::<HalfFloats<3>>(&[ONE, 0, 0, 0, ONE, 0], None);
    pane.copy(&[(ImageFormat::Tiff, &tiff)], None);

    pane.paste();

    let pixels = image::open(&pane.saved()[0]).unwrap().to_rgb8();
    assert_eq!(pixels.as_raw()[..], [255, 0, 0, 0, 255, 0]);
}

#[test]
fn an_image_that_cannot_be_read_pastes_nothing_and_makes_no_directory() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    pane.copy(&[(ImageFormat::Tiff, b"not an image")], None);

    pane.paste();

    assert!(!pane.drops.exists());
}

#[test]
fn an_image_pasted_before_the_shell_is_there_is_typed_once_it_is() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_pane_with_no_shell());
    pane.copy(&[(ImageFormat::Png, b"shot")], None);

    pane.paste();

    let saved = pane.saved();
    assert_eq!(fs::read(&saved[0]).unwrap(), b"shot");
    let is_kept = pane.files.pane.update(|pane, _, _| {
        let [EarlyInput::Paste(text)] = &pane.early_input[..] else {
            return false;
        };
        text.contains(saved[0].to_str().unwrap())
    });
    assert!(is_kept);
}

#[test]
fn an_image_pasted_at_a_pane_whose_host_is_away_is_not_saved() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_pane_with_no_shell());
    pane.files
        .change(|pane| pane.home.host = Some("devbox".into()));
    pane.copy(&[(ImageFormat::Png, b"shot")], None);

    pane.paste();

    assert!(!pane.drops.exists());
}
