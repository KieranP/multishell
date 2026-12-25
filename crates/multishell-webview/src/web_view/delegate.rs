//! What WebKit calls about a page, each call made safe values before anything reads it.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "every call of objc2-web-kit is unsafe")]

use std::cell::{Cell, RefCell};

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationType, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKWebView,
};

use super::events::PageEvent;
use super::navigation::{Asked, Navigation};
use crate::page_address::page_address;

pub(super) struct PageState {
    page_path: String,
    html: RefCell<Option<Retained<NSString>>>,
    /// Loads asked for and not yet let through, as a second can start before WebKit asks about
    /// the first.
    own_loads_awaited: Cell<u32>,
    is_loaded: Cell<bool>,
    on_event: Box<dyn Fn(PageEvent)>,
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PageState]
    pub(super) struct PageDelegate;

    // SAFETY: NSObject itself answers the protocol.
    unsafe impl NSObjectProtocol for PageDelegate {}

    // SAFETY: each signature is the protocol's own.
    unsafe impl WKNavigationDelegate for PageDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            answer: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let policy = if self.allows(action) {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            };
            answer.call((policy,));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            let state = self.ivars();
            if !state.is_loaded.replace(true) {
                (state.on_event)(PageEvent::Loaded);
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn process_ended(&self, view: &WKWebView) {
            self.load_kept_page(view);
            (self.ivars().on_event)(PageEvent::ProcessEnded);
        }
    }

    // SAFETY: the signature is the protocol's own.
    unsafe impl WKScriptMessageHandler for PageDelegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn posted(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: the message is live for the call, and its body is read on any type.
            let body = unsafe { message.body() };
            let event = body
                .downcast_ref::<NSString>()
                .and_then(|text| PageEvent::posted(&text.to_string()));
            if let Some(event) = event {
                (self.ivars().on_event)(event);
            }
        }
    }
);

impl PageDelegate {
    pub(super) fn new(
        page_path: &str,
        on_event: Box<dyn Fn(PageEvent)>,
        main_thread: MainThreadMarker,
    ) -> Retained<PageDelegate> {
        let delegate = PageDelegate::alloc(main_thread).set_ivars(PageState {
            page_path: page_path.to_owned(),
            html: RefCell::new(None),
            own_loads_awaited: Cell::new(0),
            is_loaded: Cell::new(false),
            on_event,
        });
        // SAFETY: NSObject's own init, on an object just made with its ivars set.
        unsafe { msg_send![super(delegate), init] }
    }

    pub(super) fn load(&self, html: &str, view: &WKWebView) {
        self.ivars().html.replace(Some(NSString::from_str(html)));
        self.load_kept_page(view);
    }

    fn load_kept_page(&self, view: &WKWebView) {
        let state = self.ivars();
        let Some(html) = state.html.borrow().clone() else {
            return;
        };
        state.is_loaded.set(false);
        state.own_loads_awaited.update(|awaited| awaited + 1);
        let address = page_address(&state.page_path)
            .and_then(|address| NSURL::URLWithString(&NSString::from_str(address.as_str())));
        // SAFETY: both are live strings WebKit copies, and the view is on the main thread.
        let _navigation = unsafe { view.loadHTMLString_baseURL(&html, address.as_deref()) };
    }

    fn allows(&self, action: &WKNavigationAction) -> bool {
        // SAFETY: the action is live for the call, and it is a plain getter.
        let kind = unsafe { action.navigationType() };
        // SAFETY: as above. WebKit names no frame for a new window.
        let frame = unsafe { action.targetFrame() };
        // SAFETY: as above.
        let request = unsafe { action.request() };
        let address = request.URL().and_then(|url| url.absoluteString());
        let address = address.map(|address| address.to_string());
        let asked = Asked {
            address: address.as_deref(),
            is_click: kind == WKNavigationType::LinkActivated,
            opens_new_window: frame.is_none(),
        };
        let state = self.ivars();
        let awaited = state.own_loads_awaited.get();
        match Navigation::of(&asked, &state.page_path, awaited > 0) {
            Navigation::OwnLoad => {
                state.own_loads_awaited.set(awaited - 1);
                true
            }
            Navigation::WithinPage => true,
            Navigation::Follow(link) => {
                (state.on_event)(PageEvent::LinkClicked(link));
                false
            }
            Navigation::Cancelled => false,
        }
    }
}
