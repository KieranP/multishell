mod align;
mod elements;
mod images;
mod nesting;
mod painting;
mod requests;

use std::sync::Mutex;

use super::document::PageDocument;
use super::*;
use crate::style::plain_style;
use crate::{markdown_page, svg_page};

const VIEWPORT: PageViewport = PageViewport {
    width: 800,
    height: 600,
    scale: 1.0,
    is_dark: true,
};
const RED: [u8; 4] = [0, 0, 255, 255];

type Answers = Box<dyn Fn(&ImageAddress) -> Option<Vec<u8>> + Send + Sync>;

/// A page whose images are answered at once, and every address it asked for.
struct TestPage {
    page: DrawnPage,
    asked: Arc<Mutex<Vec<ImageAddress>>>,
    arrivals: mpsc::Receiver<()>,
}

impl TestPage {
    fn open(html: String, answers: Answers) -> Self {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (arrived, arrivals) = mpsc::channel();
        let page = DrawnPage::open(
            html,
            "README.md",
            &[],
            {
                let asked = Arc::clone(&asked);
                move |address, reply| {
                    let bytes = answers(&address);
                    asked.lock().unwrap().push(address);
                    reply.answer(bytes);
                }
            },
            move || {
                let _ = arrived.send(());
            },
        )
        .unwrap();
        Self {
            page,
            asked,
            arrivals,
        }
    }

    fn without_images(html: String) -> Self {
        Self::open(html, Box::new(|_| None))
    }

    fn markdown(text: &str) -> Self {
        Self::without_images(markdown_page(text, &plain_style(true)))
    }

    fn lay_out(&self, viewport: PageViewport) -> PageSize {
        wait(self.page.lay_out(viewport)).unwrap().size
    }

    fn paint(&self, area: PageArea) -> PagePixels {
        wait(self.page.paint(area)).unwrap()
    }

    fn painted_whole(&self) -> PagePixels {
        let PageSize { width, height } = self.lay_out(VIEWPORT);
        self.paint(PageArea {
            left: 0,
            top: 0,
            width,
            height,
        })
    }

    fn asked(&self) -> Vec<ImageAddress> {
        self.asked.lock().unwrap().clone()
    }
}

fn wait<Answer>(answer: impl Future<Output = Answer>) -> Answer {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(answer)
}

impl PagePixels {
    fn at(&self, left: u32, top: u32) -> [u8; 4] {
        let start = ((top * self.width + left) * 4) as usize;
        self.bgra[start..start + 4].try_into().unwrap()
    }

    fn has(&self, color: [u8; 4]) -> bool {
        self.bgra.as_chunks::<4>().0.contains(&color)
    }
}

/// A laid out page whose elements' places can be asked for.
struct Places(PageDocument);

impl Places {
    fn of(html: &str, answers: Answers) -> Self {
        Self::with_fonts(html, Vec::new(), answers)
    }

    fn with_fonts(html: &str, fonts: Vec<&'static [u8]>, answers: Answers) -> Self {
        let (sender, arrived) = mpsc::channel();
        let commands = Arc::new(sender);
        let images = PageImages {
            load: move |address: ImageAddress, reply: ImageReply| {
                reply.answer(answers(&address));
            },
            awaited: AwaitedImages::default(),
            commands: Arc::downgrade(&commands),
        };
        let mut page =
            PageDocument::parsed(html, image_address::of_page("README.md"), &fonts, images);
        for command in arrived.try_iter() {
            if let Command::TakeImage(image) = command {
                page.take(image);
            }
        }
        page.lay_out(VIEWPORT);
        Self(page)
    }

    fn markdown(text: &str) -> Self {
        Self::of(&markdown_page(text, &plain_style(true)), Box::new(|_| None))
    }

    fn of_element(&self, selector: &str) -> blitz_dom::BoundingRect {
        let document = &self.0.document;
        let node = document.query_selector(selector).unwrap().unwrap();
        document.get_client_bounding_rect(node).unwrap()
    }
}

/// The page's text, read on a stack of the size a page's own thread has.
fn text_of(html: String) -> String {
    thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            let page = Places::of(&html, Box::new(|_| None)).0;
            let body = page.document.query_selector("article").unwrap().unwrap();
            page.document.get_node(body).unwrap().text_content()
        })
        .unwrap()
        .join()
        .unwrap()
}

fn png(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(color(x, y)));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn red_png(width: u32, height: u32) -> Vec<u8> {
    png(width, height, |_, _| [255, 0, 0, 255])
}
