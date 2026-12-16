//! WebKit's requests for a page's images. One it has stopped raises if it is answered, which ends
//! the app, so every answer goes through `LiveTasks`. Docs/develop/rust-port.md lists the safe
//! ways tried.
#![expect(unsafe_code, reason = "every call of objc2-web-kit is unsafe")]

use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_foundation::{NSData, NSDictionary, NSError, NSHTTPURLResponse, NSString, ns_string};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView, WKWebViewConfiguration};
use tokio::sync::oneshot;

use super::image_request::ImageRequest;
use crate::html::for_browser::PageImage;
use crate::inline_image::TypedImage;
use crate::page_address::WORKTREE_ROOT;
use crate::remote_images::REMOTE_IMAGE_PREFIX;

type SchemeTask = ProtocolObject<dyn WKURLSchemeTask>;

struct LiveTask {
    /// Never used again, as a pointer may be.
    id: u64,
    task: Retained<SchemeTask>,
    is_worktree_file: bool,
    /// Dropped with the task, which tells its request.
    _waits: oneshot::Sender<()>,
}

/// The tasks begun, and neither answered nor stopped.
#[derive(Default)]
struct LiveTasks {
    next_id: Cell<u64>,
    tasks: RefCell<Vec<LiveTask>>,
}

impl LiveTasks {
    fn begin(&self, task: &SchemeTask, image: &PageImage, waits: oneshot::Sender<()>) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.tasks.borrow_mut().push(LiveTask {
            id,
            task: task.retain(),
            is_worktree_file: matches!(image, PageImage::Worktree(_)),
            _waits: waits,
        });
        id
    }

    fn stop(&self, task: &SchemeTask) {
        let is_other = |live: &LiveTask| !ptr::eq(Retained::as_ptr(&live.task), task);
        self.tasks.borrow_mut().retain(is_other);
    }

    /// Nothing where the task was stopped meanwhile.
    fn answer(&self, id: u64, image: Option<TypedImage>) {
        let live = {
            let mut tasks = self.tasks.borrow_mut();
            let index = tasks.iter().position(|live| live.id == id);
            index.map(|index| tasks.swap_remove(index))
        };
        let Some(LiveTask {
            task,
            is_worktree_file,
            ..
        }) = live
        else {
            return;
        };
        let response = image
            .as_ref()
            .and_then(|image| response(&task, image, is_worktree_file));
        match (image, response) {
            (Some(image), Some(response)) => give(&task, image, &response),
            _ => refuse(&task),
        }
    }
}

pub(super) struct ImageTasksState {
    live: Rc<LiveTasks>,
    asks: Box<dyn Fn(ImageRequest)>,
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ImageTasksState]
    pub(super) struct ImageTasks;

    // SAFETY: NSObject itself answers the protocol.
    unsafe impl NSObjectProtocol for ImageTasks {}

    // SAFETY: each signature is the protocol's own.
    unsafe impl WKURLSchemeHandler for ImageTasks {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _: &WKWebView, task: &SchemeTask) {
            let Some(image) = image_asked_for(task) else {
                return refuse(task);
            };
            let state = self.ivars();
            let (waits, is_dropped) = oneshot::channel();
            let id = state.live.begin(task, &image, waits);
            let live = Rc::downgrade(&state.live);
            let answer = move |image| {
                if let Some(live) = live.upgrade() {
                    live.answer(id, image);
                }
            };
            (state.asks)(ImageRequest::new(image, is_dropped, answer));
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _: &WKWebView, task: &SchemeTask) {
            self.ivars().live.stop(task);
        }
    }
);

impl ImageTasks {
    pub(super) fn new(
        asks: Box<dyn Fn(ImageRequest)>,
        main_thread: MainThreadMarker,
    ) -> Retained<ImageTasks> {
        let tasks = ImageTasks::alloc(main_thread).set_ivars(ImageTasksState {
            live: Rc::default(),
            asks,
        });
        // SAFETY: NSObject's own init, on an object just made with its ivars set.
        unsafe { msg_send![super(tasks), init] }
    }

    /// Has a view not yet made from `configuration` ask for its images here.
    pub(super) fn answer_for(&self, configuration: &WKWebViewConfiguration) {
        for address in [WORKTREE_ROOT, REMOTE_IMAGE_PREFIX] {
            let scheme = address
                .split_once(':')
                .map_or(address, |(scheme, _)| scheme);
            let scheme = NSString::from_str(scheme);
            let handler = ProtocolObject::from_ref(self);
            // SAFETY: both are valid schemes that WebKit does not handle itself, each set once,
            // which is what it raises for. The configuration keeps its own hold on the handler.
            unsafe { configuration.setURLSchemeHandler_forURLScheme(Some(handler), &scheme) };
        }
    }

    pub(super) fn stop_all(&self) {
        self.ivars().live.tasks.take();
    }
}

fn image_asked_for(task: &SchemeTask) -> Option<PageImage> {
    // SAFETY: a plain getter, of a live task on the main thread.
    let request = unsafe { task.request() };
    let address = request.URL()?.absoluteString()?;
    PageImage::at(&address.to_string())
}

fn response(
    task: &SchemeTask,
    image: &TypedImage,
    is_worktree_file: bool,
) -> Option<Retained<NSHTTPURLResponse>> {
    // SAFETY: a plain getter, of a live task on the main thread.
    let address = unsafe { task.request() }.URL()?;
    let mime_type = NSString::from_str(image.mime_type);
    let length = NSString::from_str(&image.bytes.len().to_string());
    let mut names = vec![ns_string!("Content-Type"), ns_string!("Content-Length")];
    let mut values: Vec<&NSString> = vec![&mime_type, &length];
    if is_worktree_file {
        // WebKit's memory cache would show the old image on a page loaded after a save.
        names.push(ns_string!("Cache-Control"));
        values.push(ns_string!("no-store"));
    }
    NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
        NSHTTPURLResponse::alloc(),
        &address,
        200,
        Some(ns_string!("HTTP/1.1")),
        Some(&NSDictionary::from_slices(&names, &values)),
    )
}

/// Only for a task just taken out of `LiveTasks`.
fn give(task: &SchemeTask, image: TypedImage, response: &NSHTTPURLResponse) {
    // SAFETY: the task is live and unanswered, and this is the one response it gets.
    unsafe { task.didReceiveResponse(response) };
    // SAFETY: the response went first, and nothing on this thread ran since to stop the task.
    unsafe { task.didReceiveData(&NSData::from_vec(image.bytes)) };
    // SAFETY: as above, and the task is let go of after this.
    unsafe { task.didFinish() };
}

/// Only for a task just taken out of `LiveTasks`, or one never put there.
fn refuse(task: &SchemeTask) {
    let error = NSError::new(0, ns_string!("multishell.page-image"));
    // SAFETY: the task is live and unanswered, and is let go of after this.
    unsafe { task.didFailWithError(&error) };
}
