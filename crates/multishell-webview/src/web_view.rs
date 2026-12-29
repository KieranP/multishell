//! A page in a `WKWebView`: no script of its own, nothing kept on disk, every navigation decided
//! here. Why: docs/design/files/rendered-tabs.md. The safe ways tried: docs/develop/unsafe-code.md.
#![expect(unsafe_code, reason = "every call of objc2-web-kit is unsafe")]

mod delegate;
mod events;
mod image_request;
mod image_tasks;
mod navigation;

use std::cell::{Cell, OnceCell};
use std::mem::ManuallyDrop;
use std::ops::Range;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSColor, NSImage, NSView};
use objc2_foundation::{NSError, NSRect, NSString};
use objc2_web_kit::{
    WKContentWorld, WKSnapshotConfiguration, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

use delegate::PageDelegate;
pub use events::PageEvent;
pub use image_request::ImageRequest;
use image_tasks::ImageTasks;

const PAGE_SCRIPT: &str = include_str!("web_view/page_script.js");
/// The name `page_script.js` posts under.
const SCRIPT_MESSAGES: &str = "multishell";

thread_local! {
    /// Never freed, as a static is not: WebKit may be gone before a thread's values are.
    static DATA_STORE: OnceCell<ManuallyDrop<Retained<WKWebsiteDataStore>>> =
        const { OnceCell::new() };
}

enum EditCommand {
    Copy,
    SelectAll,
}

/// The view of one file's page. Dropped, it stops what it was loading and tells nothing more.
pub struct PageView {
    view: Retained<WKWebView>,
    delegate: Retained<PageDelegate>,
    images: Retained<ImageTasks>,
    scripts: Retained<WKUserContentController>,
    /// Where the app's script runs, out of the page's reach.
    world: Retained<WKContentWorld>,
}

impl PageView {
    /// For the page of the file at `page_path`, from the worktree's root. `on_image_request`
    /// gets each image to read. `None` off the main thread, the only one WebKit's views are made on.
    pub fn new(
        page_path: &str,
        on_event: impl Fn(PageEvent) + 'static,
        on_image_request: impl Fn(ImageRequest) + 'static,
    ) -> Option<PageView> {
        let main_thread = MainThreadMarker::new()?;
        let delegate = PageDelegate::new(page_path, Box::new(on_event), main_thread);
        // SAFETY: a shared world, asked for on the main thread.
        let world = unsafe { WKContentWorld::defaultClientWorld(main_thread) };
        // SAFETY: a plain initialiser, on the main thread.
        let configuration = unsafe { WKWebViewConfiguration::new(main_thread) };
        keep_in_memory(&configuration, main_thread);
        run_no_page_script(&configuration);
        let images = ImageTasks::new(Box::new(on_image_request), main_thread);
        images.answer_for(&configuration);
        // SAFETY: a plain getter of an object just made.
        let scripts = unsafe { configuration.userContentController() };
        run_app_script(&scripts, &delegate, &world);
        let view = WKWebView::alloc(main_thread);
        // SAFETY: the view copies the configuration, which is whole by now.
        let view =
            unsafe { WKWebView::initWithFrame_configuration(view, NSRect::ZERO, &configuration) };
        // SAFETY: the view holds it weakly, and `PageView` keeps it as long as the view.
        unsafe { view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
        // SAFETY: a plain setter. A swipe is for tabs, and a page has no history to go back in.
        unsafe { view.setAllowsBackForwardNavigationGestures(false) };
        // SAFETY: a plain setter. A force click's preview loads its link whatever we answer.
        unsafe { view.setAllowsLinkPreview(false) };
        // SAFETY: a plain setter.
        unsafe { view.setAllowsMagnification(true) };
        Some(PageView {
            view,
            delegate,
            images,
            scripts,
            world,
        })
    }

    /// The page shown stays up until the new one has something to draw, at its top.
    pub fn load(&self, html: &str) {
        self.delegate.load(html, &self.view);
    }

    pub fn scroll_to(&self, offset: f64) {
        self.run(&format!("scrollTo(0, {offset})"));
    }

    /// Marks a find's matches, places in the text the page told in UTF-16 units, and scrolls to
    /// the selected one where `reveals`.
    pub fn paint_find(&self, matches: &[Range<usize>], selected: Option<usize>, reveals: bool) {
        let matches: Vec<[usize; 2]> = matches.iter().map(|it| [it.start, it.end]).collect();
        let selected = selected.map_or("null".to_owned(), |index| index.to_string());
        self.run(&format!(
            "multishell.paintFind({matches:?}, {selected}, {reveals})"
        ));
    }

    fn run(&self, script: &str) {
        let script = NSString::from_str(script);
        // SAFETY: the script is ours, in our own world, and needs no answer.
        unsafe {
            self.view
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &script,
                    None,
                    None,
                    &self.world,
                    None,
                );
        }
    }

    /// What shows past the page's ends as a scroll overshoots them: red, green, blue and alpha,
    /// each up to 1.
    pub fn set_background(&self, channels: [f32; 4]) {
        let [red, green, blue, alpha] = channels.map(f64::from);
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha);
        // SAFETY: the view copies the colour.
        unsafe { self.view.setUnderPageBackgroundColor(Some(&color)) };
    }

    /// What the view shows now, as a TIFF, or `None` where WebKit gives none. `on_picture` is
    /// called later, or never while the page's process is stuck.
    pub fn take_picture(&self, on_picture: impl FnOnce(Option<Vec<u8>>) + 'static) {
        let on_picture = Cell::new(Some(on_picture));
        let taken = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit passes null or an image live for the call.
            let image = unsafe { image.as_ref() };
            let tiff = image.and_then(NSImage::TIFFRepresentation);
            if let Some(on_picture) = on_picture.take() {
                on_picture(tiff.map(|tiff| tiff.to_vec()));
            }
        });
        // SAFETY: a plain initialiser, on the main thread.
        let configuration = unsafe { WKSnapshotConfiguration::new(self.delegate.mtm()) };
        // SAFETY: a plain setter. A window out of sight has no screen update to wait for.
        unsafe { configuration.setAfterScreenUpdates(false) };
        // SAFETY: WebKit keeps its own hold on the block, and calls it on the main thread.
        unsafe {
            self.view
                .takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &taken);
        }
    }

    pub fn copy_selection(&self) {
        self.edit(EditCommand::Copy);
    }

    pub fn select_all(&self) {
        self.edit(EditCommand::SelectAll);
    }

    /// As the Edit menu sends it to a view with the keyboard.
    fn edit(&self, command: EditCommand) {
        let command = match command {
            EditCommand::Copy => sel!(copy:),
            EditCommand::SelectAll => sel!(selectAll:),
        };
        // SAFETY: both commands take a sender, which may be none, and answer nothing.
        let _is_known = unsafe { self.view.tryToPerform_with(command, None) };
    }

    pub fn as_view(&self) -> &NSView {
        &self.view
    }
}

impl Drop for PageView {
    fn drop(&mut self) {
        // SAFETY: a plain call. A view only let go of stops no image task.
        unsafe { self.view.stopLoading() };
        self.images.stop_all();
        // SAFETY: a plain setter, so a view something else still holds calls nothing here.
        unsafe { self.view.setNavigationDelegate(None) };
        let name = NSString::from_str(SCRIPT_MESSAGES);
        // SAFETY: it names the handler `new` added, in the same world.
        unsafe {
            self.scripts
                .removeScriptMessageHandlerForName_contentWorld(&name, &self.world);
        }
    }
}

/// One store for every page.
fn keep_in_memory(configuration: &WKWebViewConfiguration, main_thread: MainThreadMarker) {
    DATA_STORE.with(|store| {
        let store = store.get_or_init(|| {
            // SAFETY: a plain initialiser, on the main thread.
            let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(main_thread) };
            ManuallyDrop::new(store)
        });
        // SAFETY: the configuration keeps its own hold on the store.
        unsafe { configuration.setWebsiteDataStore(store) };
    });
}

fn run_no_page_script(configuration: &WKWebViewConfiguration) {
    // SAFETY: a plain getter, of the preferences the configuration starts with.
    let preferences = unsafe { configuration.defaultWebpagePreferences() };
    // SAFETY: a plain setter.
    unsafe { preferences.setAllowsContentJavaScript(false) };
}

fn run_app_script(
    scripts: &WKUserContentController,
    delegate: &PageDelegate,
    world: &WKContentWorld,
) {
    let source = NSString::from_str(PAGE_SCRIPT);
    let script = WKUserScript::alloc(delegate.mtm());
    // SAFETY: the script copies its source, and runs only once the page's body is there.
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            script,
            &source,
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            world,
        )
    };
    // SAFETY: the controller keeps its own hold on the script.
    unsafe { scripts.addUserScript(&script) };
    let handler = ProtocolObject::from_ref(delegate);
    let name = NSString::from_str(SCRIPT_MESSAGES);
    // SAFETY: the controller holds the handler until `PageView` drops, and it holds no view.
    unsafe { scripts.addScriptMessageHandler_contentWorld_name(handler, world, &name) };
}
