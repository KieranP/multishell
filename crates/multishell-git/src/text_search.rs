//! `git grep` over the files git tracks or would add, then those forced in
//! despite the ignore rules. See docs/design/files/project-search.md.

mod hit;
mod output_parser;
mod query;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::pin::pin;

use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::ProgramOutput;
use multishell_subprocess::running_program::stop_sent;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::git_run::{PATHS_PER_COMMAND, StreamEnd, stream_unless_stopped};
use super::output_text::nul_records;
use super::{GitRefusal, run_unless_stopped};
use output_parser::OutputParser;

pub use hit::{TextSearchFileHits, TextSearchHit};
pub use query::TextSearchQuery;

/// A minified file git tracks could otherwise hold the list for seconds.
const MATCH_LIMIT: usize = 5_000;

/// Only a match coloured, so the parser finds each range; the user's settings
/// kept from adding a column or full names, or refusing `--untracked`.
const SEARCH_CONFIGURATION: [(&str, &str); 11] = [
    ("color.grep.column", ""),
    ("color.grep.context", ""),
    ("color.grep.filename", ""),
    ("color.grep.function", ""),
    ("color.grep.linenumber", ""),
    ("color.grep.match", "reverse"),
    ("color.grep.selected", ""),
    ("color.grep.separator", ""),
    ("grep.column", "false"),
    ("grep.fullName", "false"),
    ("submodule.recurse", "false"),
];

/// In C, git folds no case past ASCII. macOS lacks `C.UTF-8`; glibc has it from
/// 2.35, and no `en_US.UTF-8` until generated.
#[cfg(target_os = "macos")]
const SEARCH_LOCALE: &str = "en_US.UTF-8";
#[cfg(not(target_os = "macos"))]
const SEARCH_LOCALE: &str = "C.UTF-8";

/// What one search has found, files in path order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSearchResults {
    pub files: Vec<TextSearchFileHits>,
    pub match_count: usize,
    /// Stopped at `MATCH_LIMIT`, the rest of the worktree unsearched.
    pub is_capped: bool,
}

impl TextSearchResults {
    /// Adds one line, never split at the limit; `true` once full.
    fn add(&mut self, path: String, hit: TextSearchHit) -> bool {
        if self.is_capped {
            return true;
        }
        let room = MATCH_LIMIT - self.match_count;
        if hit.match_count > room {
            self.is_capped = true;
            // A first line past the limit, a minified file's, is kept rather
            // than show nothing.
            if self.match_count > 0 {
                return true;
            }
        }
        self.add_file(TextSearchFileHits {
            path,
            hits: vec![hit],
        });
        self.is_capped
    }

    /// Joins files found since to those found before.
    pub fn add_files(&mut self, files: Vec<TextSearchFileHits>) {
        for file in files {
            self.add_file(file);
        }
    }

    fn add_file(&mut self, file: TextSearchFileHits) {
        self.match_count += file.match_count();
        // Each grep lists files in path order; the one for files forced in runs second.
        let index = self
            .files
            .partition_point(|listed| listed.path <= file.path);
        let before = index.checked_sub(1);
        match before.and_then(|before| self.files.get_mut(before)) {
            Some(listed) if listed.path == file.path => listed.hits.extend(file.hits),
            _ => self.files.insert(index, file),
        }
    }
}

/// How a search git finished, or was stopped in at the limit, ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSearchEnd {
    /// Stopped at `MATCH_LIMIT`, the rest of the worktree unsearched.
    pub is_capped: bool,
}

/// git's refusal: an expression it cannot read, or a path outside the worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{}", words_or_exit(message, *exit))]
pub struct TextSearchFailure {
    /// git's standard error, trimmed; empty where it said nothing.
    pub message: String,
    pub exit: ProgramExit,
}

fn words_or_exit(message: &str, exit: ProgramExit) -> String {
    match message {
        "" => format!("git grep ended with {exit}"),
        message => message.to_owned(),
    }
}

pub type TextSearchAnswer = Result<TextSearchEnd, TextSearchFailure>;

#[derive(Debug, PartialEq, Eq)]
pub enum TextSearchOutcome {
    Ended(TextSearchEnd),
    Failed(TextSearchFailure),
    Stopped,
}

const ENDED_WHOLE: TextSearchOutcome = TextSearchOutcome::Ended(TextSearchEnd { is_capped: false });

/// Every file git tracks or would add, then those forced in, until `MATCH_LIMIT` or `stop`. `found`
/// gets each piece's files as git prints it; one in two pieces comes twice, with the lines of each.
pub async fn search_text(
    git: &Path,
    folder: &Path,
    query: &TextSearchQuery,
    stop: &mut oneshot::Receiver<()>,
    mut found: impl FnMut(Vec<TextSearchFileHits>),
) -> Result<TextSearchOutcome, GitRefusal> {
    let mut results = TextSearchResults::default();
    // git splits a pattern at each newline and finds either part; no line holds one.
    if query.text.contains('\n') || query.is_empty() {
        return Ok(ENDED_WHOLE);
    }
    let options = query.grep_options();
    let pathspecs = query.pathspecs();
    let mut arguments = vec!["--no-optional-locks".to_owned()];
    arguments.extend(["grep".to_owned(), "--untracked".to_owned()]);
    arguments.extend(options.iter().cloned());
    arguments.extend(pathspecs.iter().cloned());
    let (stop_listing, mut listing_stop) = oneshot::channel();
    let mut listing = pin!(forced_in_files(git, folder, &pathspecs, &mut listing_stop));
    let mut listed = None;
    let first = {
        let mut searching = pin!(grep(
            git,
            folder,
            &arguments,
            query,
            stop,
            &mut results,
            &mut found,
        ));
        loop {
            tokio::select! {
                ended = &mut searching => break ended,
                files = &mut listing, if listed.is_none() => listed = Some(files),
            }
        }
    };
    if first != Ok(ENDED_WHOLE) {
        if listed.is_none() {
            let _stopped = stop_listing.send(());
            let _unwanted = listing.await;
        }
        return first;
    }
    let forced_in = match listed {
        Some(files) => files,
        None => tokio::select! {
            files = &mut listing => files,
            () = stop_sent(stop) => {
                let _stopped = stop_listing.send(());
                let _unwanted = listing.await;
                return Ok(TextSearchOutcome::Stopped);
            }
        },
    }?;
    for paths in forced_in.chunks(PATHS_PER_COMMAND) {
        let mut arguments = vec!["--no-optional-locks", "--literal-pathspecs", "grep"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        arguments.extend(options.iter().cloned());
        arguments.extend(paths.iter().cloned());
        let outcome = grep(
            git,
            folder,
            &arguments,
            query,
            stop,
            &mut results,
            &mut found,
        )
        .await?;
        if outcome != ENDED_WHOLE {
            return Ok(outcome);
        }
    }
    Ok(ENDED_WHOLE)
}

/// One grep's files handed to `found`, git stopped once `results`, which keeps
/// the count alone, is full.
async fn grep(
    git: &Path,
    folder: &Path,
    arguments: &[String],
    query: &TextSearchQuery,
    stop: &mut oneshot::Receiver<()>,
    results: &mut TextSearchResults,
    found: &mut impl FnMut(Vec<TextSearchFileHits>),
) -> Result<TextSearchOutcome, GitRefusal> {
    let mut configured: Vec<String> = SEARCH_CONFIGURATION
        .iter()
        .flat_map(|(key, value)| ["-c".to_owned(), format!("{key}={value}")])
        .collect();
    configured.extend(arguments.iter().cloned());
    let mut parser = OutputParser::new(query.matches_whole_word);
    let end = stream_unless_stopped(git, folder, &configured, SEARCH_LOCALE, stop, |chunk| {
        let mut is_full = false;
        for (path, hit) in parser.feed(chunk) {
            is_full = results.add(path, hit);
            if is_full {
                break;
            }
        }
        let files = std::mem::take(&mut results.files);
        if !files.is_empty() {
            found(files);
        }
        !is_full
    })
    .await?;
    Ok(match end {
        // Exit 1 is "nothing matched", an answer like any other.
        StreamEnd::Exited {
            exit: ProgramExit::Code(0 | 1),
            ..
        }
        | StreamEnd::CutShort => TextSearchOutcome::Ended(TextSearchEnd {
            is_capped: results.is_capped,
        }),
        StreamEnd::Exited {
            exit,
            standard_error,
        } => TextSearchOutcome::Failed(TextSearchFailure {
            message: String::from_utf8_lossy(&standard_error).trim().to_owned(),
            exit,
        }),
        StreamEnd::Stopped => TextSearchOutcome::Stopped,
    })
}

/// Tracked files the ignore rules match, which `--untracked` leaves out. A
/// refused pathspec fails the main grep, which says why. None once `stop` is sent.
async fn forced_in_files(
    git: &Path,
    folder: &Path,
    pathspecs: &[String],
    stop: &mut oneshot::Receiver<()>,
) -> Result<Vec<String>, GitRefusal> {
    let mut arguments: Vec<String> = [
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
        "--",
    ]
    .map(str::to_owned)
    .to_vec();
    arguments.extend(pathspecs.iter().cloned());
    let output = run_unless_stopped(git, folder, &arguments, stop).await?;
    let Some(output) = output.filter(ProgramOutput::succeeded) else {
        return Ok(Vec::new());
    };
    Ok(nul_records(&output.standard_output)
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}
