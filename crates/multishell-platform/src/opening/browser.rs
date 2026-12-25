//! Linux's default browser, asked for by what opens a web address: what opens an `.html` file
//! may be an editor.

use std::path::Path;

use gpui::{App, Task};

use super::OpenFailure;
#[cfg(not(feature = "test-support"))]
use super::desktop_entry::{default_entry, open_in_entry};
#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Opens the page at `target`. A browser may read the file after this ends. A test only records
/// it.
pub fn open_in_browser(target: &Path, cx: &mut App) -> Task<Result<(), OpenFailure>> {
    #[cfg(feature = "test-support")]
    {
        if let Some(refusal) = cx.try_global::<BrowserRefusal>() {
            return Task::ready(Err(refusal.0.clone()));
        }
        note_desktop_ask(DesktopAsk::OpenInBrowser(target.to_path_buf()), cx);
        Task::ready(Ok(()))
    }
    #[cfg(not(feature = "test-support"))]
    {
        let target = target.to_path_buf();
        cx.background_executor().spawn(async move {
            let entry =
                default_entry("x-scheme-handler/https")?.ok_or(OpenFailure::NoApplication)?;
            Ok(open_in_entry(&entry, &target)?)
        })
    }
}

#[cfg(feature = "test-support")]
struct BrowserRefusal(OpenFailure);

#[cfg(feature = "test-support")]
impl gpui::Global for BrowserRefusal {}

#[cfg(feature = "test-support")]
pub fn refuse_browser_for_test(failure: OpenFailure, cx: &mut App) {
    cx.set_global(BrowserRefusal(failure));
}
