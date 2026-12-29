//! An Actions job's log, from the one endpoint that has it before its whole run
//! ends. See docs/design/services/send-feedback.md.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use multishell_core::shared::printable_text::printable;
use multishell_core::shared::text::without_byte_order_mark;
use multishell_subprocess::program_output::OutputTo;

use crate::check_logs::CheckLog;
use crate::page_address::page_as_written;
use crate::pull_request_address::PullRequestAddress;
use crate::pull_request_checks::PullRequestCheck;
use crate::tool_runner::InstalledTool;

/// Twice what a note quotes, as the blank lines and fold marks among them go.
const LINES_READ: usize = 160;
/// A single line can be a whole minified file.
const BYTES_READ: usize = 256 * 1024;
const ERROR_MARK: &[u8] = b"##[error]";
const FOLD_START: &str = "##[group]";
const FOLD_END: &str = "##[endgroup]";

pub(crate) fn stood_in_log(log: Option<&str>) -> CheckLog {
    match log {
        Some(log) => CheckLog::Read {
            text: plain(&log.replace("\r\n", "\n")),
            cut_lines: 0,
        },
        None => CheckLog::NotItsHosts,
    }
}

pub(crate) async fn failed_log(gh: &InstalledTool, runs_in: &Path, job: &Job) -> CheckLog {
    let reader = Arc::new(Mutex::new(LogReader::default()));
    let reading = Arc::clone(&reader);
    let output = OutputTo::Taker(Box::new(move |piece| {
        let mut reader = reading.lock().unwrap_or_else(PoisonError::into_inner);
        reader.take(piece);
    }));
    let endpoint = job.logs_endpoint();
    let asked = [
        "api",
        "--hostname",
        &job.host,
        "--allow-escape-sequences",
        &endpoint,
    ];
    match gh.read_to(&asked, runs_in, output).await {
        Ok(_) => {
            let mut reader = reader.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *reader).finish()
        }
        Err(failure) => CheckLog::Failed(failure),
    }
}

/// An Actions job on the pull request's own host, by its page,
/// `https://host/owner/name/actions/runs/1/job/2`.
pub(crate) struct Job {
    host: String,
    owner: String,
    name: String,
    number: String,
}

impl Job {
    /// `None` for a check of another service, or with no link.
    pub(crate) fn of(check: &PullRequestCheck, pull_request: &PullRequestAddress) -> Option<Job> {
        Job::at(check.link.as_deref()?, &pull_request.host)
    }

    /// `link` is whatever the check's poster wrote, and `gh` sends the host it is
    /// given the login's token, so no other host is ever asked.
    pub(super) fn at(link: &str, own_host: &str) -> Option<Job> {
        let link = page_as_written(link)?;
        let is_own_host = link.host_str()?.eq_ignore_ascii_case(own_host);
        let mut parts = link.path_segments()?.filter(|it| !it.is_empty());
        let (owner, name) = (parts.next()?, parts.next()?);
        let is_job = parts.next() == Some("actions")
            && parts.next() == Some("runs")
            && parts.next().is_some()
            && parts.next() == Some("job");
        let number = parts.next()?;
        let is_number = number.bytes().all(|it| it.is_ascii_digit());
        (is_own_host
            && is_job
            && is_number
            && is_repository_part(owner)
            && is_repository_part(name))
        .then(|| Job {
            host: own_host.to_owned(),
            owner: owner.to_owned(),
            name: name.to_owned(),
            number: number.to_owned(),
        })
    }

    fn logs_endpoint(&self) -> String {
        let Job {
            owner,
            name,
            number,
            ..
        } = self;
        format!("repos/{owner}/{name}/actions/jobs/{number}/logs")
    }
}

/// In GitHub's own characters, so a link cannot name another endpoint.
fn is_repository_part(part: &str) -> bool {
    let is_in_its_characters = part
        .bytes()
        .all(|it| it.is_ascii_alphanumeric() || matches!(it, b'-' | b'_' | b'.'));
    is_in_its_characters && !matches!(part, "." | "..")
}

#[derive(Default)]
struct Line {
    bytes: Vec<u8>,
    is_cut: bool,
}

impl Line {
    fn keep_its_end(&mut self) {
        if let Some(over) = self
            .bytes
            .len()
            .checked_sub(BYTES_READ)
            .filter(|it| *it > 0)
        {
            self.bytes.drain(..over);
            self.is_cut = true;
        }
    }
}

/// The last lines given to it, within both bounds.
#[derive(Default)]
struct LastLines {
    lines: VecDeque<Line>,
    bytes: usize,
    left_out: usize,
}

impl LastLines {
    fn push(&mut self, line: Line) {
        self.bytes += line.bytes.len();
        self.lines.push_back(line);
        while self.lines.len() > LINES_READ || (self.bytes > BYTES_READ && self.lines.len() > 1) {
            let Some(first) = self.lines.pop_front() else {
                return;
            };
            self.bytes -= first.bytes.len();
            self.left_out += 1;
        }
    }

    fn append(&mut self, later: LastLines) {
        if later.left_out > 0 {
            self.left_out += self.lines.len() + later.left_out;
            self.lines.clear();
            self.bytes = 0;
        }
        for line in later.lines {
            self.push(line);
        }
    }
}

/// The end of a log up to its last error, read as it comes: the runner's
/// cleanup follows the failure, and a log can be far past what is kept.
#[derive(Default)]
struct LogReader {
    up_to_error: LastLines,
    after_error: LastLines,
    has_error: bool,
    unfinished: Line,
    unfinished_has_error: bool,
}

impl LogReader {
    /// A line ends at `\n` alone, so a progress bar's `\r` stays in its line.
    fn take(&mut self, piece: &[u8]) {
        for part in piece.split_inclusive(|it| *it == b'\n') {
            let ended = part.strip_suffix(b"\n");
            self.unfinished
                .bytes
                .extend_from_slice(ended.unwrap_or(part));
            if ended.is_some() {
                self.end_line();
            } else if self.unfinished.bytes.len() > 2 * BYTES_READ {
                self.unfinished_has_error |= names_an_error(&self.unfinished.bytes);
                self.unfinished.keep_its_end();
            }
        }
    }

    fn end_line(&mut self) {
        let mut line = std::mem::take(&mut self.unfinished);
        let seen = std::mem::take(&mut self.unfinished_has_error);
        let is_error = seen || names_an_error(&line.bytes);
        line.keep_its_end();
        if is_error {
            let before = std::mem::take(&mut self.after_error);
            self.up_to_error.append(before);
            self.up_to_error.push(line);
            self.has_error = true;
        } else if self.has_error {
            self.after_error.push(line);
        } else {
            self.up_to_error.push(line);
        }
    }

    fn finish(mut self) -> CheckLog {
        if !self.unfinished.bytes.is_empty() {
            self.end_line();
        }
        let LastLines {
            lines, left_out, ..
        } = self.up_to_error;
        let read = lines.len();
        let cut = lines.iter().filter(|it| it.is_cut).count();
        let said: Vec<String> = lines.iter().filter_map(|it| said_in(&it.bytes)).collect();
        CheckLog::Read {
            cut_lines: left_out + cut + read - said.len(),
            text: said.join("\n"),
        }
    }
}

fn names_an_error(line: &[u8]) -> bool {
    line.windows(ERROR_MARK.len()).any(|it| it == ERROR_MARK)
}

/// `None` for a fold's end, which says nothing; its start names the step.
fn said_in(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    let line = plain(without_timestamp(line.strip_suffix('\r').unwrap_or(&line)));
    match line.strip_prefix(FOLD_START) {
        Some(step) => Some(step.to_owned()),
        None => (line != FOLD_END).then_some(line),
    }
}

/// A bare `\r` ends a Markdown line, which would let the rest of one out of the
/// note's quote.
fn plain(text: &str) -> String {
    printable(&text.replace('\r', " "))
}

/// Without `2026-11-19T01:02:03.4567890Z ` and the byte-order mark a step's first
/// line opens with before it.
fn without_timestamp(line: &str) -> &str {
    let unmarked = without_byte_order_mark(line);
    let is_date = |date: &str| {
        date.bytes().enumerate().all(|(place, it)| match place {
            4 | 7 => it == b'-',
            _ => it.is_ascii_digit(),
        })
    };
    let Some((date, rest)) = unmarked.split_once('T') else {
        return line;
    };
    let Some((time, said)) = rest.split_once('Z') else {
        return line;
    };
    let is_time = !time.is_empty()
        && time
            .bytes()
            .all(|it| it.is_ascii_digit() || matches!(it, b':' | b'.'));
    if date.len() != 10 || !is_date(date) || !is_time {
        return line;
    }
    said.strip_prefix(' ').unwrap_or(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_HOST: &str = "git.example.com";

    fn read_in_pieces_of(size: usize, output: &[u8]) -> (String, usize) {
        let mut reader = LogReader::default();
        for piece in output.chunks(size) {
            reader.take(piece);
        }
        match reader.finish() {
            CheckLog::Read { text, cut_lines } => (text, cut_lines),
            other => panic!("{other:?}"),
        }
    }

    fn read(output: &str) -> (String, usize) {
        let whole = read_in_pieces_of(8192, output.as_bytes());
        assert_eq!(read_in_pieces_of(7, output.as_bytes()), whole);
        whole
    }

    fn stamped(lines: impl IntoIterator<Item = String>) -> String {
        let lines = lines.into_iter();
        let lines: Vec<String> = lines
            .map(|it| format!("2026-11-19T01:02:03.4567890Z {it}"))
            .collect();
        lines.join("\n")
    }

    fn numbered(count: usize) -> impl Iterator<Item = String> {
        (1..=count).map(|it| format!("line {it}"))
    }

    #[test]
    fn each_line_loses_its_timestamp_its_byte_order_mark_and_its_styling() {
        let output = "\u{feff}2026-11-19T01:02:03.4567890Z ##[group]Run tests\r\n\
            2026-11-19T01:02:03.4Z \u{1b}[31merror:\u{1b}[0m boom\r\n\
            2026-11-19T01:02:04.0Z   at app.rs:12\n\
            2026-11-19T01:02:04.0Z ##[endgroup]\n\
            2026-11-19 is no timestamp\tnor is TZ";

        assert_eq!(
            read(output),
            (
                "Run tests\nerror: boom\n  at app.rs:12\n2026-11-19 is no timestamp\tnor is TZ"
                    .to_owned(),
                1
            )
        );
    }

    #[test]
    fn no_escape_or_control_character_is_left_to_end_a_paste_or_a_quote() {
        let output = "2026-11-19T01:02:03.4Z a\u{1b}[201~b\u{1b}]8;;http://x\u{7}c\u{9b}d\u{0}\n\
            2026-11-19T01:02:03.4Z 10%\r50%\r\u{1b}[200~## 100%";

        assert_eq!(read(output), ("abcd\n10% 50% ## 100%".to_owned(), 0));
    }

    #[test]
    fn a_long_log_keeps_its_last_lines_and_counts_those_before_them() {
        let (text, cut_lines) = read(&stamped(numbered(12_000)));

        assert_eq!(text.lines().next(), Some("line 11841"));
        assert_eq!(text.lines().last(), Some("line 12000"));
        assert_eq!(cut_lines, 11_840);
    }

    #[test]
    fn the_runners_cleanup_after_the_last_error_is_left_out_however_long_it_is() {
        for cleanup in [2, 3 * LINES_READ] {
            let failing = ["##[error]first", "make: Error 2", "##[error]exit code 2"];
            let lines = failing.map(str::to_owned).into_iter();

            let (text, cut_lines) = read(&stamped(lines.chain(numbered(cleanup))));

            assert_eq!(text, failing.join("\n"), "{cleanup}");
            assert_eq!(cut_lines, 0, "{cleanup}");
        }
    }

    #[test]
    fn the_lines_between_two_errors_are_counted_where_there_are_too_many_to_keep() {
        let error = || std::iter::once("##[error]failed".to_owned());
        let between = 3 * LINES_READ;

        let (text, cut_lines) = read(&stamped(error().chain(numbered(between)).chain(error())));

        assert_eq!(text.lines().count(), LINES_READ);
        assert!(text.starts_with("line 322\n") && text.ends_with("\n##[error]failed"));
        assert_eq!(cut_lines, between + 2 - LINES_READ);
    }

    #[test]
    fn one_line_past_the_bound_keeps_its_end_and_is_counted_as_cut() {
        let long = format!("##[error]{}the end", "x".repeat(3 * BYTES_READ));
        let output = format!("before\n{long}\nafter");

        let (text, cut_lines) = read_in_pieces_of(8192, output.as_bytes());

        assert_eq!(text.len(), BYTES_READ);
        assert!(text.ends_with("xthe end"));
        assert_eq!(cut_lines, 2);
    }

    #[test]
    fn a_log_that_printed_nothing_is_read_as_nothing() {
        assert_eq!(read(""), (String::new(), 0));
    }

    #[test]
    fn a_job_is_read_by_its_page_on_the_pull_requests_own_host() {
        let link = "https://GIT.example.com/octo-org/app.js/actions/runs/44/job/135?pr=7";
        let job = Job::at(link, OWN_HOST).unwrap();

        assert_eq!(job.host, "git.example.com");
        assert_eq!(
            job.logs_endpoint(),
            "repos/octo-org/app.js/actions/jobs/135/logs"
        );
    }

    #[test]
    fn a_link_to_another_host_or_to_no_job_is_never_asked_about() {
        for link in [
            "https://evil.example/octocat/app/actions/runs/1/job/2",
            "https://git.example.com@evil.example/octocat/app/actions/runs/1/job/2",
            "https://git.example.com/octocat/app/actions/runs/1",
            "https://git.example.com/octocat/app/actions/runs/1/job/2x",
            "https://git.example.com/octocat/app/actions/runs/1/job/\u{bd}",
            "https://git.example.com/../user/actions/runs/1/job/2",
            "https://git.example.com/{owner}/app/actions/runs/1/job/2",
            "https://app.circleci.com/pipelines/gh/octocat/app/12",
            "",
        ] {
            assert!(Job::at(link, OWN_HOST).is_none(), "{link}");
        }
    }

    #[test]
    fn a_login_a_port_an_empty_part_and_a_fragment_leave_a_job_its_own() {
        for link in [
            "https://me:pw@git.example.com/octocat/app/actions/runs/1/job/2",
            "https://git.example.com:8443/octocat/app/actions/runs/1/job/2/",
            "https://git.example.com//octocat/app/actions/runs/1/job/2#step:3:4",
        ] {
            let job = Job::at(link, OWN_HOST).unwrap();
            let endpoint = "repos/octocat/app/actions/jobs/2/logs";
            assert_eq!(job.logs_endpoint(), endpoint, "{link}");
        }
        let on = |host: &str| format!("https://{host}:8443/octocat/app/actions/runs/1/job/2");
        assert!(Job::at(&on("[2001:db8::1]"), "[2001:db8::1]").is_some());
        assert!(Job::at(&on("[2001:db8::2]"), "[2001:db8::1]").is_none());
    }

    #[test]
    fn a_link_that_is_a_jobs_page_only_once_repaired_is_never_asked_about() {
        for link in [
            "https://git.example.com/../octocat/app/actions/runs/1/job/2",
            "https://git.example.com/other/app/../../octocat/app/actions/runs/1/job/2",
            "https://git.example.com/%2e%2E/octocat/app/actions/runs/1/job/2",
            "https://git.exa\tmple.com/octocat/app/actions/runs/1/job/2",
            "https://git.example.com/octo\ncat/app/actions/runs/1/job/2",
            "https://git.example.com/octocat/app/actions/runs/1/job/2 ",
            "https://git.example.com\\octocat/app/actions/runs/1/job/2",
            "https://evil.example\\@git.example.com/octocat/app/actions/runs/1/job/2",
            "https:git.example.com/octocat/app/actions/runs/1/job/2",
            "https:/git.example.com/octocat/app/actions/runs/1/job/2",
            "https://git%2Eexample.com/octocat/app/actions/runs/1/job/2",
            "https://\u{ff47}it.example.com/octocat/app/actions/runs/1/job/2",
            "git.example.com/octocat/app/actions/runs/1/job/2",
        ] {
            assert!(Job::at(link, OWN_HOST).is_none(), "{link:?}");
        }
    }
}
