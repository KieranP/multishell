//! Links clicked in the window's panes. One that names a file is judged by the
//! pane's host and acted on after. docs/design/terminals/links.md says why.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, Global, WeakEntity};
use multishell_core::model::project::HostName;
use multishell_daemon::{ClientError, LinkOpening, names_a_kind_links_open};
use multishell_highlight::Language;
use multishell_platform::{beep, open_in_default_application};
use multishell_terminal::links::{LinkDestination, LinkTarget, destination};

use super::terminal_pane::TerminalPane;
use crate::app::log_error;
use crate::dialogs::alerts::open_link;
use crate::workspace::{ClickedFile, open_clicked_file};

/// Where a click was made, and where its path is looked for.
pub(super) struct ClickedPane {
    pub(super) pane: WeakEntity<TerminalPane>,
    pub(super) host: Option<HostName>,
    pub(super) directory: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ClickedLink {
    host: Option<HostName>,
    directory: PathBuf,
    link: String,
}

#[derive(Default)]
struct LinkClicks {
    made: u64,
    being_judged: HashMap<ClickedLink, LatestClick>,
}

impl Global for LinkClicks {}

struct LatestClick {
    number: u64,
    pane: WeakEntity<TerminalPane>,
}

pub(super) fn follow_click(target: &LinkTarget, clicked: ClickedPane, cx: &mut App) {
    let clicks = cx.default_global::<LinkClicks>();
    clicks.made += 1;
    let click = LatestClick {
        number: clicks.made,
        pane: clicked.pane,
    };
    match destination(target) {
        Some(LinkDestination::WebOrMail(url)) => {
            open_link(url.as_str(), cx);
        }
        Some(LinkDestination::OnHost(link)) => {
            let link = ClickedLink {
                host: clicked.host,
                directory: clicked.directory,
                link,
            };
            judge(link, click, cx);
        }
        None => beep(cx),
    }
}

/// Text files with no grammar here to know them by.
const PLAIN_FILE_NAMES: [&str; 10] = [
    ".containerignore",
    ".dockerignore",
    ".eslintignore",
    ".gitconfig",
    ".gitignore",
    ".gitmodules",
    ".npmignore",
    ".prettierignore",
    ".rgignore",
    ".stylelintignore",
];

/// Kept as text, though macOS types most as something else. No `url`, which
/// made `request.url` a link.
const PLAIN_FILE_EXTENSIONS: [&str; 8] = [
    "cer",
    "containerignore",
    "crt",
    "dockerignore",
    "eml",
    "pem",
    "stringsdict",
    "webloc",
];

/// One the highlighter reads, a known plain file, or of a kind a link may
/// open; `e.g` and `1.2.3` are prose.
pub(super) fn names_a_file(word: &str) -> bool {
    Language::for_path(word, None).is_some()
        || names_a_plain_file(word)
        || names_a_kind_links_open(word)
}

fn names_a_plain_file(word: &str) -> bool {
    let extension = Path::new(word)
        .extension()
        .map(|it| it.to_string_lossy().to_lowercase());
    PLAIN_FILE_NAMES.contains(&word)
        || extension.is_some_and(|it| PLAIN_FILE_EXTENSIONS.contains(&it.as_str()))
}

/// A link still being judged is not asked again, as each ask of one on a
/// share that stopped answering would park another of the host's threads.
fn judge(link: ClickedLink, click: LatestClick, cx: &mut App) {
    let clicks = cx.default_global::<LinkClicks>();
    if clicks.being_judged.insert(link.clone(), click).is_some() {
        return;
    }
    let Some(answering) = ask_host(&link, cx) else {
        cx.default_global::<LinkClicks>().being_judged.remove(&link);
        return beep(cx);
    };
    cx.spawn(async move |cx| {
        let answer = answering.await;
        cx.update(|cx| act(&link, answer, cx));
    })
    .detach();
}

/// Beeps where nothing may open. A slow answer does neither once another link
/// is clicked or the pane closed.
fn act(link: &ClickedLink, answer: Result<LinkOpening, ClientError>, cx: &mut App) {
    let clicks = cx.default_global::<LinkClicks>();
    let made = clicks.made;
    let Some(latest) = clicks.being_judged.remove(link) else {
        return;
    };
    let Some(pane) = latest.pane.upgrade().filter(|_| latest.number == made) else {
        return;
    };
    let has_opened = match answer {
        Ok(LinkOpening::TextFile {
            path,
            resolved_path,
            line,
            column,
        }) => {
            let file = ClickedFile {
                pane: pane.read(cx).id(),
                host: link.host.clone(),
                path,
                resolved_path,
                line,
                column,
            };
            open_clicked_file(file, cx)
        }
        Ok(LinkOpening::DefaultApplication { target }) if link.host.is_none() => {
            open_in_default_application(&target, cx);
            true
        }
        Ok(LinkOpening::DefaultApplication { .. } | LinkOpening::Refused) => false,
        Err(error) => {
            log_error("opening a link", &error);
            false
        }
    };
    if !has_opened {
        beep(cx);
    }
}

/// `None` where the host is not connected.
#[cfg(not(test))]
fn ask_host(
    link: &ClickedLink,
    cx: &mut App,
) -> Option<impl Future<Output = Result<LinkOpening, ClientError>> + use<>> {
    let client = crate::hosts::Hosts::client(link.host.as_deref(), cx)?;
    Some(client.open_link(link.directory.clone(), link.link.clone()))
}

/// A test answers for the host, when it likes.
#[cfg(test)]
fn ask_host(
    link: &ClickedLink,
    cx: &mut App,
) -> Option<impl Future<Output = Result<LinkOpening, ClientError>> + use<>> {
    let (answer, answering) = tokio::sync::oneshot::channel();
    cx.default_global::<AskedLinks>().0.push(AskedLink {
        link: link.link.clone(),
        directory: link.directory.clone(),
        answer,
    });
    Some(async move { answering.await.map_err(|_| ClientError::UnexpectedReply) })
}

#[cfg(test)]
pub(crate) struct AskedLink {
    pub(super) link: String,
    pub(super) directory: PathBuf,
    pub(crate) answer: tokio::sync::oneshot::Sender<LinkOpening>,
}

#[cfg(test)]
#[derive(Default)]
struct AskedLinks(Vec<AskedLink>);

#[cfg(test)]
impl Global for AskedLinks {}

/// Those asked since the last call, oldest first.
#[cfg(test)]
pub(crate) fn take_asked_links_for_test(cx: &mut App) -> Vec<AskedLink> {
    std::mem::take(&mut cx.default_global::<AskedLinks>().0)
}

#[cfg(test)]
mod tests {
    use multishell_platform::REFUSED_HOST_FOR_TEST;

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn a_word_an_editor_or_an_application_could_open_names_a_file() {
        for word in [
            "README.md",
            "main.rs",
            "main.go",
            "Cargo.lock",
            "App.jsx",
            "Makefile",
            "icon.png",
            "Widget.swift",
        ] {
            assert!(names_a_file(word), "{word}");
        }
    }

    #[test]
    fn an_ignore_file_a_git_config_and_a_certificate_name_a_file() {
        for word in [
            ".gitignore",
            ".gitconfig",
            ".gitmodules",
            ".dockerignore",
            ".prettierignore",
            "Dockerfile.dockerignore",
            "server.pem",
            "ca.CRT",
            "Localizable.stringsdict",
        ] {
            assert!(names_a_file(word), "{word}");
        }
    }

    #[test]
    fn prose_and_member_access_name_no_file() {
        for word in [
            "changed",
            "e.g",
            "1.2.3",
            "12",
            "self.window",
            "user.id",
            "process.env",
            "request.url",
            ".pem",
            ".ignore",
            "dockerfile.Parse",
            "Keynote.app",
        ] {
            assert!(!names_a_file(word), "{word}");
        }
    }

    #[test]
    fn a_page_no_application_opened_is_alerted_and_one_that_opened_is_not() {
        let (_folder, store) = store_with_one_project();
        let (mut cx, window) = window_over(store);
        let mut alert_after_click = |host: &str| {
            let target = LinkTarget::Printed(format!("https://{host}/page"));
            let clicked = ClickedPane {
                pane: WeakEntity::new_invalid(),
                host: None,
                directory: PathBuf::from("/"),
            };
            window
                .update(&mut cx, |_, _, cx| follow_click(&target, clicked, cx))
                .unwrap();
            cx.run_until_parked();
            cx.pending_prompt().map(|(_, message)| message)
        };

        assert_eq!(alert_after_click("example.com"), None);
        assert_eq!(
            alert_after_click(REFUSED_HOST_FOR_TEST).as_deref(),
            Some("No application opened https://refused.invalid/page.")
        );
    }
}
