//! WebKit's requests for a page's images. Answering one it has stopped raises, which ends the app,
//! so each answer goes through `LiveTasks`. The safe ways tried: docs/develop/unsafe-code.md.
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
use url::Url;

use super::image_request::ImageRequest;
use crate::page_address::WORKTREE_SCHEME;
use crate::page_image::{PageImage, TypedImage};
use crate::remote_images::REMOTE_IMAGE_SCHEME;

type SchemeTask = ProtocolObject<dyn WKURLSchemeTask>;

/// A task WebKit waits on. Answering spends it, as a second answer raises.
struct UnansweredTask(Retained<SchemeTask>);

impl UnansweredTask {
    fn image_asked_for(&self) -> Option<PageImage> {
        // SAFETY: a plain getter, of a live task on the main thread.
        let request = unsafe { self.0.request() };
        let address = request.URL()?.absoluteString()?;
        PageImage::at(&Url::parse(&address.to_string()).ok()?)
    }

    fn response(
        &self,
        image: &TypedImage,
        is_worktree_file: bool,
    ) -> Option<Retained<NSHTTPURLResponse>> {
        // SAFETY: a plain getter, of a live task on the main thread.
        let address = unsafe { self.0.request() }.URL()?;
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

    fn give(self, image: TypedImage, response: &NSHTTPURLResponse) {
        // SAFETY: the task is live and unanswered, and this is the one response it gets.
        unsafe { self.0.didReceiveResponse(response) };
        // SAFETY: the response went first, and nothing on this thread ran since to stop the task.
        unsafe { self.0.didReceiveData(&NSData::from_vec(image.bytes)) };
        // SAFETY: as above, and the task is let go of after this.
        unsafe { self.0.didFinish() };
    }

    fn refuse(self) {
        let error = NSError::new(0, ns_string!("multishell.page-image"));
        // SAFETY: the task is live and unanswered, and is let go of after this.
        unsafe { self.0.didFailWithError(&error) };
    }
}

struct LiveTask {
    /// Never used again, as a pointer may be.
    id: u64,
    task: UnansweredTask,
    is_worktree_file: bool,
    /// Dropped with the task, which tells its request.
    _stops_when_dropped: oneshot::Sender<()>,
}

/// The tasks begun, and neither answered nor stopped.
#[derive(Default)]
struct LiveTasks {
    next_id: Cell<u64>,
    tasks: RefCell<Vec<LiveTask>>,
}

impl LiveTasks {
    fn begin(
        &self,
        task: UnansweredTask,
        image: &PageImage,
        stops_when_dropped: oneshot::Sender<()>,
    ) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.tasks.borrow_mut().push(LiveTask {
            id,
            task,
            is_worktree_file: matches!(image, PageImage::Worktree(_)),
            _stops_when_dropped: stops_when_dropped,
        });
        id
    }

    fn stop(&self, task: &SchemeTask) {
        let is_other = |live: &LiveTask| !ptr::eq(Retained::as_ptr(&live.task.0), task);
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
            .and_then(|image| task.response(image, is_worktree_file));
        match (image, response) {
            (Some(image), Some(response)) => task.give(image, &response),
            _ => task.refuse(),
        }
    }
}

pub(super) struct ImageTasksState {
    live: Rc<LiveTasks>,
    on_image_request: Box<dyn Fn(ImageRequest)>,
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
            let task = UnansweredTask(task.retain());
            let Some(image) = task.image_asked_for() else {
                return task.refuse();
            };
            let state = self.ivars();
            let (stops_when_dropped, stopped) = oneshot::channel();
            let id = state.live.begin(task, &image, stops_when_dropped);
            let live = Rc::downgrade(&state.live);
            let answer = move |image| {
                if let Some(live) = live.upgrade() {
                    live.answer(id, image);
                }
            };
            (state.on_image_request)(ImageRequest::new(image, stopped, answer));
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _: &WKWebView, task: &SchemeTask) {
            self.ivars().live.stop(task);
        }
    }
);

impl ImageTasks {
    pub(super) fn new(
        on_image_request: Box<dyn Fn(ImageRequest)>,
        main_thread: MainThreadMarker,
    ) -> Retained<ImageTasks> {
        let tasks = ImageTasks::alloc(main_thread).set_ivars(ImageTasksState {
            live: Rc::default(),
            on_image_request,
        });
        // SAFETY: NSObject's own init, on an object just made with its ivars set.
        unsafe { msg_send![super(tasks), init] }
    }

    /// Has a view not yet made from `configuration` ask for its images here.
    pub(super) fn answer_for(&self, configuration: &WKWebViewConfiguration) {
        for scheme in [WORKTREE_SCHEME, REMOTE_IMAGE_SCHEME] {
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
