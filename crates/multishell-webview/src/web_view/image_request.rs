use tokio::sync::oneshot;

use crate::page_image::{PageImage, TypedImage};

/// An image the page's view waits for. It stays on the main thread, where the view is answered.
pub struct ImageRequest {
    image: PageImage,
    stopped: oneshot::Receiver<()>,
    answer: Box<dyn FnOnce(Option<TypedImage>)>,
}

impl ImageRequest {
    /// `stopped` ends as the view stops waiting, its other half then being gone.
    pub fn new(
        image: PageImage,
        stopped: oneshot::Receiver<()>,
        answer: impl FnOnce(Option<TypedImage>) + 'static,
    ) -> ImageRequest {
        ImageRequest {
            image,
            stopped,
            answer: Box::new(answer),
        }
    }

    pub fn image(&self) -> &PageImage {
        &self.image
    }

    /// Gives the view what `read` ends with, its alt text showing for `None`. `read` is let go
    /// of as the view stops waiting.
    pub async fn answer_with(self, read: impl Future<Output = Option<TypedImage>>) {
        tokio::select! {
            biased;
            _ = self.stopped => {}
            image = read => (self.answer)(image),
        }
    }
}
