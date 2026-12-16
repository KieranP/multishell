//! Linux's default browser, asked for by what opens a web address: what opens an `.html` file
//! may be an editor.

use std::path::Path;

use gpui::{App, Task};

#[cfg(not(test))]
use super::desktop_entry::{default_entry, open_in_entry};
#[cfg(not(test))]
use crate::words::t;

/// Opens the page at `target`, answering with the system's words where it cannot. A browser may
/// read the file after this ends. A test only records it.
pub(crate) fn open_in_browser(target: &Path, cx: &mut App) -> Task<Result<(), String>> {
    #[cfg(test)]
    {
        let opens = cx.default_global::<BrowserOpens>();
        if let Some(words) = opens.refusal.clone() {
            return Task::ready(Err(words));
        }
        opens.opened.push(target.to_path_buf());
        Task::ready(Ok(()))
    }
    #[cfg(not(test))]
    {
        let target = target.to_path_buf();
        cx.background_executor().spawn(async move {
            let entry =
                default_entry("x-scheme-handler/https")?.ok_or_else(|| t!("error-no-browser"))?;
            open_in_entry(&entry, &target)
        })
    }
}

#[cfg(test)]
#[derive(Default)]
struct BrowserOpens {
    opened: Vec<std::path::PathBuf>,
    refusal: Option<String>,
}

#[cfg(test)]
impl gpui::Global for BrowserOpens {}

#[cfg(test)]
pub(crate) fn browser_opens_for_test(cx: &App) -> Vec<std::path::PathBuf> {
    cx.try_global::<BrowserOpens>()
        .map(|opens| opens.opened.clone())
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn refuse_browser_for_test(words: &str, cx: &mut App) {
    cx.default_global::<BrowserOpens>().refusal = Some(words.to_owned());
}
