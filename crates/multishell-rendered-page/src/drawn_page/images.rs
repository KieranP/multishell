use std::collections::HashSet;
use std::io::Cursor;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};

use blitz_traits::net::{NetHandler, NetProvider, Request};
use data_url::DataUrl;
use image::ImageReader;

use super::Command;
use super::document::LONGEST_SIDE;
use super::image_address::ImageAddress;

/// The addresses of the images asked for and not answered yet.
#[derive(Clone, Default)]
pub(super) struct AwaitedImages(Arc<Mutex<HashSet<String>>>);

impl AwaitedImages {
    pub(super) fn addresses(&self) -> MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers what Blitz asks for while it parses and styles a page: an image written into the page
/// from its own address, one in the worktree or on a public host through `load`, else nothing.
pub(super) struct PageImages<Load> {
    pub(super) load: Load,
    pub(super) awaited: AwaitedImages,
    pub(super) commands: Weak<mpsc::Sender<Command>>,
}

impl<Load: Fn(ImageAddress, ImageReply) + Send + Sync + 'static> NetProvider for PageImages<Load> {
    fn fetch(&self, _document: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url;
        if url.scheme() == "data" {
            let bytes = DataUrl::process(url.as_str())
                .ok()
                .and_then(|data| data.decode_to_vec().ok())
                .map(|(bytes, _)| bytes);
            return LoadedImage::new(url.into(), handler, bytes).apply();
        }
        match ImageAddress::of(&url) {
            Some(address) => {
                let url = String::from(url);
                self.awaited.addresses().insert(url.clone());
                let commands = self.commands.clone();
                (self.load)(
                    address,
                    ImageReply {
                        url,
                        handler,
                        commands,
                    },
                );
            }
            None => LoadedImage::new(url.into(), handler, None).apply(),
        }
    }
}

/// Takes one image's bytes to the page that asked for it, from any thread.
pub struct ImageReply {
    url: String,
    handler: Box<dyn NetHandler>,
    commands: Weak<mpsc::Sender<Command>>,
}

impl ImageReply {
    /// `None` where no image could be read.
    pub fn answer(self, bytes: Option<Vec<u8>>) {
        if let Some(commands) = self.commands.upgrade() {
            let image = LoadedImage::new(self.url, self.handler, bytes);
            // A closed page has nothing left to draw it in.
            let _ = commands.send(Command::TakeImage(image));
        }
    }
}

pub(super) struct LoadedImage {
    pub(super) url: String,
    handler: Box<dyn NetHandler>,
    bytes: Option<Vec<u8>>,
}

impl LoadedImage {
    fn new(url: String, handler: Box<dyn NetHandler>, bytes: Option<Vec<u8>>) -> Self {
        Self {
            url,
            handler,
            bytes,
        }
    }

    /// Decodes it, so call it on the page's own thread: a deeply nested SVG needs its stack.
    pub(super) fn apply(self) {
        match self.bytes.filter(|bytes| is_drawable(bytes)) {
            Some(bytes) => self.handler.bytes(self.url, bytes.into()),
            None => self
                .handler
                .error(self.url, "the page does not draw it".to_owned()),
        }
    }
}

/// The renderer panics at an image longer than its longest side. What is no raster image passes,
/// as Blitz then reads it as an SVG.
fn is_drawable(bytes: &[u8]) -> bool {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_none_or(|(width, height)| width.max(height) <= LONGEST_SIDE)
}
