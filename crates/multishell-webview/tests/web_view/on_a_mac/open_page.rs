#![expect(unsafe_code, reason = "every call of objc2-web-kit is unsafe")]

use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Waker};
use std::time::{Duration, Instant};

use block2::RcBlock;
use multishell_webview::{ImageRequest, PageEvent, PageView, TypedImage};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{NSDate, NSError, NSRect, NSRunLoop, NSString, ns_string};
use objc2_web_kit::{WKContentWorld, WKWebView};

const PATIENCE: Duration = Duration::from_secs(30);

pub(super) struct OpenPage {
    pub(super) view: PageView,
    events: Rc<RefCell<Vec<PageEvent>>>,
    images: Rc<RefCell<Vec<ImageRequest>>>,
    text: Rc<RefCell<String>>,
}

impl OpenPage {
    pub(super) fn load(path: &str, html: &str) -> OpenPage {
        let page = OpenPage::begin(path, html);
        assert_eq!(page.next_event(), PageEvent::Loaded);
        page
    }

    /// For a page that has yet to load, as it waits for its images.
    pub(super) fn begin(path: &str, html: &str) -> OpenPage {
        let events = Rc::new(RefCell::new(Vec::new()));
        let images = Rc::new(RefCell::new(Vec::new()));
        let text = Rc::new(RefCell::new(String::new()));
        let (heard, asked, read) = (events.clone(), images.clone(), text.clone());
        let on_event = move |event| match event {
            PageEvent::TextRead(text) => drop(read.replace(text)),
            event => heard.borrow_mut().push(event),
        };
        let on_image_request = move |request| asked.borrow_mut().push(request);
        let view = PageView::new(path, on_event, on_image_request).unwrap();
        let mut frame = NSRect::ZERO;
        (frame.size.width, frame.size.height) = (600.0, 400.0);
        view.as_view().setFrame(frame);
        view.load(html);
        OpenPage {
            view,
            events,
            images,
            text,
        }
    }

    pub(super) fn widen_to(&self, width: f64) {
        let mut frame = self.view.as_view().frame();
        frame.size.width = width;
        self.view.as_view().setFrame(frame);
        wait_for(|| self.run("return String(innerWidth)") == width.to_string());
    }

    pub(super) fn text(&self) -> String {
        self.text.borrow().clone()
    }

    pub(super) fn next_images(&self, count: usize) -> Vec<ImageRequest> {
        wait_for(|| self.images.borrow().len() >= count);
        self.images.take()
    }

    pub(super) fn reload(&self, html: &str) {
        self.view.load(html);
        assert_eq!(self.next_event(), PageEvent::Loaded);
    }

    pub(super) fn next_event(&self) -> PageEvent {
        wait_for(|| !self.events.borrow().is_empty());
        self.events.borrow_mut().remove(0)
    }

    pub(super) fn events_within(&self, time: Duration) -> Vec<PageEvent> {
        events_within(&self.events, time)
    }

    /// What `script` answers as text, run where the app's own script is.
    pub(super) fn run(&self, script: &str) -> String {
        // SAFETY: a shared world, asked for on the main thread.
        let world = unsafe { WKContentWorld::defaultClientWorld(main_thread()) };
        self.run_in(script, &world)
    }

    pub(super) fn run_in_the_pages_own_world(&self, script: &str) -> String {
        // SAFETY: a shared world, asked for on the main thread.
        let world = unsafe { WKContentWorld::pageWorld(main_thread()) };
        self.run_in(script, &world)
    }

    fn run_in(&self, script: &str, world: &WKContentWorld) -> String {
        let answer = Rc::new(RefCell::new(None));
        let answered = answer.clone();
        let on_answer = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit passes null or an object live for the call.
            let (value, error) = unsafe { (value.as_ref(), error.as_ref()) };
            let text = value.and_then(|value| value.downcast_ref::<NSString>());
            let text = text.map(ToString::to_string);
            let failure = error.map(|error| format!("{error:?}"));
            answered.replace(Some(text.or(failure).unwrap_or_default()));
        });
        // SAFETY: every argument is live for the call, which is on the main thread.
        unsafe {
            self.web_view()
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(script),
                    None,
                    None,
                    world,
                    Some(&on_answer),
                );
        }
        wait_for(|| answer.borrow().is_some());
        answer.take().unwrap()
    }

    pub(super) fn picture(&self) -> Vec<u8> {
        let answer = Rc::new(RefCell::new(None));
        let answered = answer.clone();
        self.view.take_picture(move |tiff| {
            answered.replace(Some(tiff));
        });
        wait_for(|| answer.borrow().is_some());
        answer.take().flatten().unwrap()
    }

    pub(super) fn kill_its_process(&self) {
        // SAFETY: WebKit's own getter, private, of the process this view started.
        let process: i32 = unsafe { msg_send![self.web_view(), _webProcessIdentifier] };
        assert!(process > 1);
        let killed = std::process::Command::new("/bin/kill")
            .args(["-9", &process.to_string()])
            .status();
        assert!(killed.unwrap().success());
    }

    fn web_view(&self) -> &WKWebView {
        let view: &NSView = self.view.as_view();
        view.downcast_ref().unwrap()
    }

    /// With WebKit's own view still held, as by AppKit for a turn after its window lets go.
    pub(super) fn told_once_dropped(self, time: Duration) -> Vec<PageEvent> {
        let still_held: Retained<NSView> = self.view.as_view().retain();
        let OpenPage { view, events, .. } = self;
        drop(view);
        let told = events_within(&events, time);
        drop(still_held);
        told
    }
}

/// Whether the request ended, by an answer or by the view no longer waiting.
pub(super) fn answer(
    request: ImageRequest,
    read: impl Future<Output = Option<TypedImage>>,
) -> bool {
    let answering = pin!(request.answer_with(read));
    let mut context = Context::from_waker(Waker::noop());
    answering.poll(&mut context).is_ready()
}

fn events_within(events: &RefCell<Vec<PageEvent>>, time: Duration) -> Vec<PageEvent> {
    let end = Instant::now() + time;
    while Instant::now() < end {
        turn_run_loop();
    }
    events.take()
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

fn wait_for(is_done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_done() && Instant::now() < deadline {
        turn_run_loop();
    }
    assert!(is_done(), "nothing came in {PATIENCE:?}");
}

fn turn_run_loop() {
    let until = NSDate::dateWithTimeIntervalSinceNow(0.01);
    // What NSDefaultRunLoopMode holds, as reading it is `unsafe`.
    let mode = ns_string!("kCFRunLoopDefaultMode");
    NSRunLoop::currentRunLoop().runMode_beforeDate(mode, &until);
}
