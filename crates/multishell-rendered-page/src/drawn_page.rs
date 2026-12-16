mod alt_text;
mod details;
mod document;
mod fonts;
mod image_address;
mod images;
mod nesting;
#[cfg(test)]
mod tests;

use std::io;
use std::sync::{Arc, mpsc};
use std::thread;

use tokio::sync::oneshot;

pub use document::{PageArea, PagePixels, PageSize, PageViewport};
pub(crate) use fonts::SYSTEM_CODE_FAMILY;
pub use image_address::ImageAddress;
pub use images::ImageReply;

use document::PageDocument;
use images::{AwaitedImages, LoadedImage, PageImages};

/// For the deepest page `nesting` lets through, in a debug build.
const STACK_BYTES: usize = 64 << 20;

enum Command {
    LayOut(PageViewport, oneshot::Sender<PageSize>),
    Paint(PageArea, oneshot::Sender<PagePixels>),
    TakeImage(LoadedImage),
}

/// The page's thread ended before it answered.
#[derive(Clone, Copy, Debug, thiserror::Error, PartialEq, Eq)]
#[error("the page could not be drawn")]
pub struct PageNotDrawn;

/// A page laid out and painted on a thread of its own, which ends as this drops. Lay it out
/// before painting it.
pub struct DrawnPage {
    commands: Arc<mpsc::Sender<Command>>,
}

impl DrawnPage {
    /// `html` is a page this crate made of the file at `path`, from its worktree's root.
    ///
    /// `load` is asked, on the page's thread, for each image the page draws from elsewhere.
    /// `images_arrived` is called there once images asked for have come, which the next layout
    /// takes in.
    pub fn open(
        html: String,
        path: &str,
        load: impl Fn(ImageAddress, ImageReply) + Send + Sync + 'static,
        images_arrived: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let address = image_address::of_page(path);
        let (sender, receiver) = mpsc::channel();
        let commands = Arc::new(sender);
        let images = PageImages {
            load,
            awaited: AwaitedImages::default(),
            commands: Arc::downgrade(&commands),
        };
        thread::Builder::new()
            .name("rendered-page".to_owned())
            .stack_size(STACK_BYTES)
            .spawn(move || {
                let document = PageDocument::parsed(&html, address, images);
                drop(html);
                run(document, &receiver, images_arrived);
            })?;
        Ok(Self { commands })
    }

    pub fn lay_out(
        &self,
        viewport: PageViewport,
    ) -> impl Future<Output = Result<PageSize, PageNotDrawn>> + Send + use<> {
        self.ask(move |answer| Command::LayOut(viewport, answer))
    }

    /// `area` may run past the page's edges, where its background goes on.
    pub fn paint(
        &self,
        area: PageArea,
    ) -> impl Future<Output = Result<PagePixels, PageNotDrawn>> + Send + use<> {
        self.ask(move |answer| Command::Paint(area, answer))
    }

    fn ask<Answer: Send, Make: FnOnce(oneshot::Sender<Answer>) -> Command>(
        &self,
        command: Make,
    ) -> impl Future<Output = Result<Answer, PageNotDrawn>> + Send + use<Answer, Make> {
        let (sender, answer) = oneshot::channel();
        // Where the thread has ended, the dropped sender answers.
        let _ = self.commands.send(command(sender));
        async { answer.await.map_err(|_| PageNotDrawn) }
    }
}

fn run(mut document: PageDocument, commands: &mpsc::Receiver<Command>, images_arrived: impl Fn()) {
    while let Ok(first) = commands.recv() {
        let mut took_image = false;
        // Forty badges come at once as often as not, and each would lay the page out again.
        for command in std::iter::once(first).chain(commands.try_iter()) {
            match command {
                // An answer no longer waited for is dropped.
                Command::LayOut(viewport, answer) => {
                    let _ = answer.send(document.lay_out(viewport));
                }
                Command::Paint(area, answer) => {
                    let _ = answer.send(document.paint(area));
                }
                Command::TakeImage(image) => {
                    document.take(image);
                    took_image = true;
                }
            }
        }
        if took_image {
            images_arrived();
        }
    }
}
