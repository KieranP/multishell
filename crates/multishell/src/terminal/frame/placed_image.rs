use std::sync::Arc;

use gpui::RenderImage;
use libghostty_vt::render::ImageLayer;

/// How wide a copy of its edge surrounds the pixels an image is drawn from.
pub(crate) const IMAGE_BORDER: u32 = 1;

/// One rectangle of one image a program showed. It may start above or left of
/// the grid, and run past its other edges.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedImage {
    pub(crate) layer: ImageLayer,
    pub(crate) column: i32,
    pub(crate) row: i32,
    /// From its cell's top left, in device pixels.
    pub(crate) offset: (u32, u32),
    /// What it is drawn at, in device pixels.
    pub(crate) size: (u32, u32),
    pub(crate) source: ImageSource,
    /// With `IMAGE_BORDER` around it, and smaller than `source.image_size`
    /// where that is more than a graphics card takes.
    pub(crate) pixels: Arc<RenderImage>,
}

/// The part of an image that is drawn, in the image's own pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImageSource {
    pub(crate) left: u32,
    pub(crate) top: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) image_size: (u32, u32),
}
