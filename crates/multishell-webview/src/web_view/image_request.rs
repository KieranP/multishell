use tokio::sync::oneshot;

use crate::html::for_browser::PageImage;
use crate::inline_image::TypedImage;

/// An image the page's view waits for. It stays on the main thread, where the view is answered.
pub struct ImageRequest {
    image: PageImage,
    is_dropped: oneshot::Receiver<()>,
    answer: Box<dyn FnOnce(Option<TypedImage>)>,
}

impl ImageRequest {
    /// `is_dropped` ends as the view stops waiting, its other half then being gone.
    pub fn new(
        image: PageImage,
        is_dropped: oneshot::Receiver<()>,
        answer: impl FnOnce(Option<TypedImage>) + 'static,
    ) -> ImageRequest {
        ImageRequest {
            image,
            is_dropped,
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
            _ = self.is_dropped => {}
            image = read => (self.answer)(image),
        }
    }
}
