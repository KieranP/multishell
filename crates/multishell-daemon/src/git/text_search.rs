//! `git grep` over the files git tracks or would add, then those forced in
//! despite the ignore rules. See Docs/design/files/project-search.md.

mod hit;
mod output_parser;
mod query;
#[cfg(test)]
mod tests;

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::{StreamEnd, run_unless_stopped, stream_unless_stopped};
use crate::protocol::SessionExit;
use output_parser::OutputParser;

pub use hit::{TextSearchFileHits, TextSearchHit};
pub use query::TextSearchQuery;

/// A minified file git tracks could otherwise hold the list for seconds.
pub const MATCH_LIMIT: usize = 5_000;
/// As many paths as one command line takes on every system.
const PATHS_PER_COMMAND: usize = 500;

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

/// What one search found, files in path order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSearchResults {
    pub files: Vec<TextSearchFileHits>,
    pub match_count: usize,
    /// Stopped at `MATCH_LIMIT`, the rest of the worktree unsearched.
    pub is_capped: bool,
}

impl TextSearchResults {
    /// Adds one line, never split at the limit; `true` once full.
    pub(crate) fn add(&mut self, path: String, hit: TextSearchHit) -> bool {
        if self.is_capped {
            return true;
        }
        let room = MATCH_LIMIT - self.match_count;
        if hit.match_count > room {
            self.is_capped = true;
            // A first line past the limit, a minified file's, is kept rather
            // than show nothing.
            if !self.files.is_empty() {
                return true;
            }
        }
        self.match_count += hit.match_count;
        // Each grep lists files in path order; the one for files forced in runs second.
        let index = self
            .files
            .partition_point(|file| file.path.as_str() <= path.as_str());
        match index.checked_sub(1).map(|before| &mut self.files[before]) {
            Some(file) if file.path == path => file.hits.push(hit),
            _ => self.files.insert(
                index,
                TextSearchFileHits {
                    path,
                    hits: vec![hit],
                },
            ),
        }
        self.is_capped
    }
}

/// git's refusal: an expression it cannot read, or a path outside the worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSearchFailure {
    /// git's standard error, trimmed; empty where it said nothing.
    pub message: String,
    pub exit: SessionExit,
}

#[derive(Debug)]
pub(crate) enum SearchOutcome {
    Found(TextSearchResults),
    Failed(TextSearchFailure),
    Stopped,
}

/// Every file git tracks or would add, then those forced in, until
/// `MATCH_LIMIT` or `stop`.
pub(crate) async fn search_text(
    git: &Path,
    folder: &Path,
    query: &TextSearchQuery,
    stop: &mut oneshot::Receiver<()>,
) -> io::Result<SearchOutcome> {
    let mut results = TextSearchResults::default();
    // git splits a pattern at each newline and finds either part; no line holds one.
    if query.text.contains('\n') || query.is_empty() {
        return Ok(SearchOutcome::Found(results));
    }
    let options = query.grep_options();
    let pathspecs = query.pathspecs();
    let mut arguments = vec!["--no-optional-locks".to_owned()];
    arguments.extend(["grep".to_owned(), "--untracked".to_owned()]);
    arguments.extend(options.iter().cloned());
    arguments.extend(pathspecs.iter().cloned());
    let first = grep(git, folder, &arguments, query, stop, &mut results).await?;
    if !matches!(first, SearchOutcome::Found(_)) || results.is_capped {
        return Ok(finished(first, results));
    }
    let Some(forced_in) = forced_in_files(git, folder, &pathspecs, stop).await? else {
        return Ok(SearchOutcome::Stopped);
    };
    for paths in forced_in.chunks(PATHS_PER_COMMAND) {
        let mut arguments = vec!["--no-optional-locks", "--literal-pathspecs", "grep"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        arguments.extend(options.iter().cloned());
        arguments.extend(paths.iter().cloned());
        let outcome = grep(git, folder, &arguments, query, stop, &mut results).await?;
        if !matches!(outcome, SearchOutcome::Found(_)) || results.is_capped {
            return Ok(finished(outcome, results));
        }
    }
    Ok(SearchOutcome::Found(results))
}

fn finished(outcome: SearchOutcome, results: TextSearchResults) -> SearchOutcome {
    match outcome {
        SearchOutcome::Found(_) => SearchOutcome::Found(results),
        other => other,
    }
}

/// One grep's lines added to `results`, git stopped once they are full.
/// `Found` carries nothing: the lines are in `results`.
async fn grep(
    git: &Path,
    folder: &Path,
    arguments: &[String],
    query: &TextSearchQuery,
    stop: &mut oneshot::Receiver<()>,
    results: &mut TextSearchResults,
) -> io::Result<SearchOutcome> {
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
        !is_full
    })
    .await?;
    Ok(match end {
        // Exit 1 is "nothing matched", an answer like any other.
        StreamEnd::Exited {
            exit: SessionExit::Code(0 | 1),
            ..
        }
        | StreamEnd::CutShort => SearchOutcome::Found(TextSearchResults::default()),
        StreamEnd::Exited {
            exit,
            standard_error,
        } => SearchOutcome::Failed(TextSearchFailure {
            message: String::from_utf8_lossy(&standard_error).trim().to_owned(),
            exit,
        }),
        StreamEnd::Stopped => SearchOutcome::Stopped,
    })
}

/// Tracked files the ignore rules match, which `--untracked` leaves out; `None`
/// where `stop` came first. A refused pathspec fails the main grep, which says why.
async fn forced_in_files(
    git: &Path,
    folder: &Path,
    pathspecs: &[String],
    stop: &mut oneshot::Receiver<()>,
) -> io::Result<Option<Vec<String>>> {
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
    let Some(output) = run_unless_stopped(git, folder, &arguments, stop).await? else {
        return Ok(None);
    };
    if !output.succeeded() {
        return Ok(Some(Vec::new()));
    }
    Ok(Some(
        output
            .standard_output
            .split(|byte| *byte == 0)
            .filter(|it| !it.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect(),
    ))
}
