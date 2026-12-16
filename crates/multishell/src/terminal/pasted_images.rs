//! Copied images as files a pane can be typed the paths of, saved once per
//! copy. See Docs/design/terminals/paste-and-drop.md.

use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use gpui::{App, Global, Image, ImageFormat};
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageError, ImageReader, ImageResult};
use multishell_daemon::drops_directory::{keep, make_directory};

use crate::app::log_error;
use crate::drops_directory::DropsDirectory;
use crate::platform::copied_images::CopiedImages;

/// The last copy any pane was pasted the images of.
struct SavedCopy {
    copy_id: u64,
    directory: PathBuf,
    files: Vec<PathBuf>,
}

impl Global for SavedCopy {}

pub(super) struct PastedImages {
    pub(super) files: Vec<PathBuf>,
    is_new: bool,
}

/// The files of this copy where a paste already saved them.
pub(super) fn already_saved(copied: &CopiedImages, cx: &App) -> Option<Vec<PathBuf>> {
    let saved = cx.try_global::<SavedCopy>()?;
    let is_whole = saved.copy_id == copied.copy_id && saved.files.iter().all(|file| file.exists());
    is_whole.then(|| saved.files.clone())
}

/// This copy's files, saved unless they already are, and kept for a week from
/// now. `None` where it holds no image, or none that could be saved.
pub(super) fn save(copied: CopiedImages, cx: &mut App) -> Option<PastedImages> {
    if let Some(files) = already_saved(&copied, cx) {
        if let Err(error) = keep(&cx.global::<SavedCopy>().directory) {
            log_error("keeping a pasted image", &error);
        }
        return Some(PastedImages {
            files,
            is_new: false,
        });
    }
    let drops = cx.try_global::<DropsDirectory>()?.0.clone();
    match save_new(copied, &drops) {
        Ok(saved) => {
            let saved = saved?;
            let files = saved.files.clone();
            cx.set_global(saved);
            Some(PastedImages {
                files,
                is_new: true,
            })
        }
        Err(error) => {
            log_error("saving a pasted image", &error);
            None
        }
    }
}

/// Removes files no pane was typed the paths of. One saved by an earlier
/// paste stays, its path being in that pane.
pub(super) fn discard(pasted: &PastedImages, cx: &mut App) {
    if pasted.is_new {
        remove(&cx.remove_global::<SavedCopy>().directory);
    }
}

fn save_new(copied: CopiedImages, drops: &Path) -> io::Result<Option<SavedCopy>> {
    let mut images = copied.images.filter_map(kept_image).peekable();
    if images.peek().is_none() {
        return Ok(None);
    }
    let directory = make_directory(drops)?;
    let mut files = Vec::new();
    for (bytes, extension) in images {
        let name = match files.len() {
            0 => format!("pasted-image.{extension}"),
            earlier => format!("pasted-image-{}.{extension}", earlier + 1),
        };
        let file = directory.join(name);
        if let Err(error) = std::fs::write(&file, bytes) {
            remove(&directory);
            return Err(error);
        }
        files.push(file);
    }
    Ok(Some(SavedCopy {
        copy_id: copied.copy_id,
        directory,
        files,
    }))
}

fn remove(directory: &Path) {
    if let Err(error) = std::fs::remove_dir_all(directory) {
        log_error("removing a pasted image", &error);
    }
}

/// What to write and its extension: the formats agents read as they came, and
/// TIFF, which they do not, as PNG.
fn kept_image(image: Image) -> Option<(Vec<u8>, &'static str)> {
    let extension = match image.format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::Webp => "webp",
        ImageFormat::Tiff => {
            return match png_of_tiff(&image.bytes) {
                Ok(png) => Some((png, "png")),
                Err(error) => {
                    log_error("reading a copied TIFF image", &error);
                    None
                }
            };
        }
        _ => return None,
    };
    Some((image.bytes, extension))
}

fn png_of_tiff(tiff: &[u8]) -> ImageResult<Vec<u8>> {
    let reader = ImageReader::with_format(Cursor::new(tiff), image::ImageFormat::Tiff);
    let mut decoder = reader.into_decoder()?;
    let colour_profile = decoder.icc_profile()?;
    let pixels = DynamicImage::from_decoder(decoder)?;
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    if let Some(profile) = colour_profile {
        encoder
            .set_icc_profile(profile)
            .map_err(ImageError::Unsupported)?;
    }
    pixels.write_with_encoder(encoder)?;
    Ok(png)
}
