//! What the pull request page's Send writes: failing checks with the ends of
//! their logs, then review threads. See docs/design/services/send-feedback.md.

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::shared::printable_text::printable;
use multishell_services::{CheckLog, PullRequestCheck, ReviewThread};

use super::merge_path::check_name;
use super::wording::failure_text;
use crate::handoff::Handoff;
use crate::handoff::log_tail::log_tail;
use crate::handoff::note_text::{
    NoteEntry, cut_lines_caveat, in_one_line, joined_caveats, note_file_name, note_text,
    other_commit_caveat,
};
use crate::services::web_pages::is_web_address;
use crate::words::t;

/// A comment's diff ends at its line; the lines just above it place it.
const HUNK_LINES_QUOTED: usize = 8;

pub(super) enum PullRequestFeedback {
    Check {
        check: PullRequestCheck,
        /// The head its checks were read at, as a link outlives a push.
        head_commit: String,
        log: CheckLog,
    },
    Thread(ReviewThread),
}

pub(super) fn pull_request_handoff<'a>(
    number: u64,
    feedback: impl IntoIterator<Item = &'a PullRequestFeedback>,
    local_tip: Option<&str>,
    worktree_name: &str,
) -> Handoff {
    let entries = feedback.into_iter().map(|it| match it {
        PullRequestFeedback::Check {
            check,
            head_commit,
            log,
        } => check_entry(check, head_commit, log, local_tip),
        PullRequestFeedback::Thread(thread) => thread_entry(thread),
    });
    let entries: Vec<NoteEntry> = entries.collect();
    let introduction = t!(
        "handoff-pull-request-introduction",
        number = number.to_string()
    );
    Handoff {
        file_name: note_file_name(&format!("pr-{number}"), worktree_name),
        // Anyone who may comment wrote some of it, and an agent's terminal shows it.
        document: printable(&note_text(&introduction, &entries)),
        sentence: |path| t!("handoff-pull-request-sentence", path = path),
    }
}

fn check_entry(
    check: &PullRequestCheck,
    head_commit: &str,
    log: &CheckLog,
    local_tip: Option<&str>,
) -> NoteEntry {
    let mut caveats = Vec::from_iter(other_commit_caveat(head_commit, local_tip));
    let mut quote = Vec::new();
    match log {
        CheckLog::Read { text, cut_lines } => {
            let tail = log_tail(text);
            caveats.extend(cut_lines_caveat(cut_lines + tail.cut_lines));
            if tail.lines.is_empty() {
                caveats.push(t!("handoff-log-empty"));
            }
            quote = tail.lines.into_iter().map(str::to_owned).collect();
        }
        CheckLog::NotItsHosts => {}
        CheckLog::Failed(failure) => {
            let reason = failure_text(failure, ServiceIntegration::GitHub);
            caveats.push(t!("handoff-log-not-read", reason = reason));
        }
    }
    NoteEntry {
        heading: in_one_line(&check_name(check)),
        caveat: joined_caveats(&caveats),
        quote,
        text: match &check.link {
            Some(link) => t!("handoff-check-text", link = link.as_str()),
            None => t!("handoff-check-text-no-link"),
        },
    }
}

fn thread_entry(thread: &ReviewThread) -> NoteEntry {
    let comments = thread.comments().map(|comment| {
        let author = comment.author.clone();
        t!(
            "handoff-thread-comment",
            author = author.unwrap_or_else(|| t!("panel-thread-no-author")),
            text = comment.body.as_str()
        )
    });
    let page = thread.first.url.as_deref();
    let page = page.filter(|it| is_web_address(it));
    let link = page.map(|it| t!("handoff-thread-link", link = it));
    let text: Vec<String> = comments.chain(link).collect();
    let outdated = thread.is_outdated;
    NoteEntry {
        heading: in_one_line(&thread.place()),
        caveat: outdated.then(|| t!("handoff-thread-outdated")),
        quote: hunk_end(&thread.diff_hunk),
        text: text.join("\n\n"),
    }
}

/// A comment on a whole file has no hunk.
fn hunk_end(hunk: &str) -> Vec<String> {
    let hunk = printable(hunk);
    if hunk.trim().is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = hunk.split('\n').collect();
    let start = lines.len().saturating_sub(HUNK_LINES_QUOTED);
    let quoted = lines.into_iter().skip(start);
    quoted.map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use multishell_services::{CiRunStatus, ServiceReadFailure};

    use super::super::samples::{check, review_thread, thread_comment};
    use super::*;

    const HEAD: &str = "abc1234def";

    fn failed() -> PullRequestCheck {
        PullRequestCheck {
            workflow: Some("CI".to_owned()),
            ..check("test", CiRunStatus::Failed, true)
        }
    }

    fn log(text: &str, cut_lines: usize) -> CheckLog {
        CheckLog::Read {
            text: text.to_owned(),
            cut_lines,
        }
    }

    fn entry(log: &CheckLog, local_tip: Option<&str>) -> NoteEntry {
        check_entry(&failed(), HEAD, log, local_tip)
    }

    fn caveat(log: &CheckLog, local_tip: Option<&str>) -> Option<String> {
        entry(log, local_tip).caveat
    }

    #[test]
    fn the_note_holds_each_check_with_its_log_then_each_thread_with_its_hunk_and_comments() {
        let mut thread = review_thread("src/a.rs");
        thread.replies = vec![multishell_services::ThreadComment {
            author: None,
            url: None,
            ..thread_comment("c2", "```\nAgreed\n```")
        }];
        let feedback = [
            PullRequestFeedback::Check {
                check: failed(),
                head_commit: HEAD.to_owned(),
                log: log("error: boom\n  at a.rs:12\n", 0),
            },
            PullRequestFeedback::Thread(thread),
        ];

        let handoff = pull_request_handoff(1234, &feedback, Some(HEAD), "kp/scope");

        assert_eq!(handoff.file_name, "pr-1234-kp-scope.md");
        assert_eq!(
            handoff.document,
            "Failing checks and unresolved review comments on pull request #1234. \
Fix each, or say why it should stay as it is.

## CI / test

    error: boom
      at a.rs:12

Failed. Its page: https://github.com/octocat/app/runs/test

## src/a.rs:12

    @@ -1,2 +1,2 @@
    -let a
    +let b

octocat: Guard it.

A deleted account: ```
Agreed
```

On the pull request: https://github.com/octocat/app/pull/7#discussion_r1
"
        );
        assert_eq!(
            (handoff.sentence)("/tmp/a.md"),
            "Address the pull request feedback in /tmp/a.md"
        );
    }

    #[test]
    fn a_log_says_what_was_cut_from_it_and_that_it_printed_nothing() {
        let long: Vec<String> = (1..=160).map(|it| format!("line {it}")).collect();
        let said = entry(&log(&long.join("\n"), 11_840), None);

        assert_eq!(said.quote, &long[80..]);
        assert_eq!(said.caveat.as_deref(), Some("11920 earlier lines cut."));
        assert_eq!(
            caveat(&log("last", 1), None).as_deref(),
            Some("1 earlier line cut.")
        );
        assert_eq!(
            caveat(&log("\n", 0), None).as_deref(),
            Some("Its log printed nothing.")
        );
    }

    #[test]
    fn a_log_that_could_not_be_read_is_sent_as_such_and_another_cis_says_nothing_of_one() {
        let timed_out = CheckLog::Failed(ServiceReadFailure::TimedOut);
        assert_eq!(
            caveat(&timed_out, Some("fff0000aaa")).as_deref(),
            Some(
                "This ran on abc1234, not the worktree's current commit. \
                 Its log could not be read: It did not answer in time."
            )
        );
        assert_eq!(entry(&timed_out, None).quote, Vec::<String>::new());
        assert_eq!(caveat(&CheckLog::NotItsHosts, None), None);
    }

    #[test]
    fn a_worktree_on_the_commit_a_check_ran_on_is_told_nothing_however_short_it_is_given() {
        for tip in [None, Some(HEAD), Some("abc1234"), Some("abc1234def5678")] {
            assert_eq!(caveat(&log("boom", 0), tip), None, "{tip:?}");
        }
    }

    #[test]
    fn a_check_with_no_page_says_so() {
        let unlinked = PullRequestCheck {
            link: None,
            ..failed()
        };

        let entry = check_entry(&unlinked, HEAD, &CheckLog::NotItsHosts, None);

        assert_eq!(entry.text, "Failed. The host gives it no page.");
    }

    #[test]
    fn an_outdated_thread_says_so_under_the_line_it_was_written_on() {
        let outdated = ReviewThread {
            line: None,
            is_outdated: true,
            ..review_thread("src/a.rs")
        };

        let entry = thread_entry(&outdated);

        assert_eq!(entry.heading, "src/a.rs:10");
        assert_eq!(
            entry.caveat.as_deref(),
            Some("Outdated: the lines it was written on have changed since.")
        );
    }

    #[test]
    fn a_threads_link_is_in_the_note_only_where_it_is_a_web_address() {
        let linked_to = |page: &str| {
            let mut thread = review_thread("src/a.rs");
            thread.first.url = Some(page.to_owned());
            thread_entry(&thread).text
        };

        assert!(linked_to("https://a.com/1").contains("https://a.com/1"));
        assert!(!linked_to("file:///etc/passwd").contains("passwd"));
    }

    #[test]
    fn a_thread_quotes_the_last_lines_of_its_hunk_and_one_on_a_whole_file_quotes_none() {
        let lines: Vec<String> = (1..=10).map(|it| format!("+line {it}")).collect();

        assert_eq!(hunk_end(&lines.join("\r\n")), &lines[2..]);
        assert_eq!(hunk_end("\n "), Vec::<String>::new());
    }

    #[test]
    fn nothing_a_stranger_wrote_leaves_a_control_character_or_breaks_out_of_a_heading_or_quote() {
        let hostile = "a\u{1b}[201~\rb\u{1b}]0;title\u{7}\u{9b}c\n## forged\u{0}";
        let mut thread = review_thread(hostile);
        thread.diff_hunk = hostile.to_owned();
        thread.first.author = Some(hostile.to_owned());
        thread.first.body = hostile.to_owned();
        thread.first.url = Some(hostile.to_owned());
        let named = PullRequestCheck {
            link: Some(hostile.to_owned()),
            ..check(hostile, CiRunStatus::Failed, true)
        };
        let failure = ServiceReadFailure::Said(hostile.to_owned());
        let feedback = [
            PullRequestFeedback::Check {
                check: named,
                head_commit: HEAD.to_owned(),
                log: CheckLog::Failed(failure),
            },
            PullRequestFeedback::Thread(thread),
        ];

        let note = pull_request_handoff(7, &feedback, None, "feat").document;

        let is_control = |it: char| it.is_control() && it != '\n';
        assert!(!note.contains(is_control), "{note:?}");
        let mut headings = note.lines().filter(|it| it.starts_with("## a"));
        assert_eq!(headings.next(), Some("## a bc ## forged"));
        assert_eq!(headings.next(), Some("## a bc ## forged:12"));
        assert!(note.contains("    a\n    bc\n    ## forged\n"), "{note:?}");
    }
}
