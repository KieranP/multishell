//! What the CI page's Send writes: failed jobs of the newest run with the ends of
//! what its report says of each. See docs/design/services/send-feedback.md.

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::shared::printable_text::printable;
use multishell_services::{CiFailureExcerpt, CiJob, CiWorkflow};

use super::ci_failures::{CiFailurePlace, NewestRun};
use super::service_name;
use crate::handoff::Handoff;
use crate::handoff::log_tail::log_tail;
use crate::handoff::note_text::{
    NoteEntry, cut_lines_caveat, in_one_line, note_file_name, note_text, other_commit_caveat,
};
use crate::words::t;

const SERVICE: ServiceIntegration = ServiceIntegration::CircleCi;

pub(super) fn ci_handoff(
    newest: &NewestRun,
    places: impl IntoIterator<Item = CiFailurePlace>,
    local_tip: Option<&str>,
    worktree_name: &str,
) -> Handoff {
    let other_commit = other_commit_caveat(&newest.run.commit, local_tip);
    let entries = places.into_iter().filter_map(|place| match place {
        CiFailurePlace::Job {
            workflow_index,
            job_index,
        } => {
            let workflow = newest.workflows.get(workflow_index)?;
            let job = workflow.jobs.get(job_index)?;
            Some(job_entry(newest, workflow, job, other_commit.clone()))
        }
        CiFailurePlace::RunOutput => Some(run_output_entry(newest, other_commit.clone())),
    });
    let entries: Vec<NoteEntry> = entries.collect();
    let introduction = t!("handoff-ci-introduction", service = service_name(SERVICE));
    Handoff {
        file_name: note_file_name("ci", worktree_name),
        // Tests print what they like, and an agent's terminal shows it.
        document: printable(&note_text(&introduction, &entries)),
        sentence: |path| t!("handoff-ci-sentence", path = path),
    }
}

fn job_entry(
    newest: &NewestRun,
    workflow: &CiWorkflow,
    job: &CiJob,
    other_commit: Option<String>,
) -> NoteEntry {
    let excerpt = newest
        .report
        .and_then(|it| it.excerpt_of(&workflow.name, &job.name));
    let missing = excerpt.is_none().then(|| missing_excerpt_caveat(newest));
    let quoted = excerpt.iter().collect::<Vec<_>>();
    let service = service_name(SERVICE);
    let text = match &job.id {
        Some(id) => t!(
            "handoff-ci-job-text-with-id",
            service = service,
            id = id.as_str()
        ),
        None => t!("handoff-ci-job-text", service = service),
    };
    let heading = in_one_line(&format!("{} / {}", workflow.name, job.name));
    quoting(heading, &quoted, [other_commit, missing], text)
}

fn run_output_entry(newest: &NewestRun, other_commit: Option<String>) -> NoteEntry {
    let report = newest.report;
    let unplaced = report.map(|it| it.unplaced_among(newest.workflows));
    let is_cut_short = report.is_some_and(|it| it.is_cut_short);
    let cut_short = is_cut_short.then(|| t!("handoff-ci-report-cut"));
    quoting(
        t!("handoff-run-output"),
        &unplaced.unwrap_or_default(),
        [other_commit, cut_short],
        t!(
            "handoff-ci-run-output-text",
            service = service_name(SERVICE)
        ),
    )
}

fn quoting(
    heading: String,
    excerpts: &[&CiFailureExcerpt],
    caveats: [Option<String>; 2],
    text: String,
) -> NoteEntry {
    let texts: Vec<&str> = excerpts.iter().map(|it| it.text.as_str()).collect();
    let joined = texts.join("\n\n");
    let tail = log_tail(&joined);
    let cut_lines: usize = excerpts.iter().map(|it| it.cut_lines).sum();
    let cut = cut_lines_caveat(cut_lines + tail.cut_lines);
    let caveats: Vec<String> = caveats.into_iter().flatten().chain(cut).collect();
    NoteEntry {
        heading,
        caveat: (!caveats.is_empty()).then(|| caveats.join(" ")),
        quote: tail.lines.into_iter().map(str::to_owned).collect(),
        text,
    }
}

/// A report is read once its run ends, and keeps only so much of a long one.
fn missing_excerpt_caveat(newest: &NewestRun) -> String {
    match newest.report {
        Some(report) if report.is_cut_short => t!("handoff-ci-report-cut-silent"),
        Some(_) => t!("handoff-ci-report-silent"),
        None if !newest.run.is_finished => t!("handoff-ci-report-unread"),
        None => t!("handoff-ci-report-not-read"),
    }
}

#[cfg(test)]
mod tests {
    use multishell_services::{CiFailureReport, CiRun, CiRunStatus};

    use super::super::samples::{ci_job, ci_run};
    use super::*;

    const RAN_ON: &str = "abc1234";

    fn excerpt(job: Option<&str>, text: &str, cut_lines: usize) -> CiFailureExcerpt {
        CiFailureExcerpt {
            workflow: None,
            job: job.map(str::to_owned),
            text: text.to_owned(),
            cut_lines,
        }
    }

    struct Read {
        run: CiRun,
        workflows: Vec<CiWorkflow>,
        report: Option<CiFailureReport>,
    }

    /// A run that has ended, with `lint` and `test` failed.
    fn read(report: Option<Vec<CiFailureExcerpt>>) -> Read {
        Read {
            run: CiRun {
                is_finished: true,
                ..ci_run(RAN_ON, CiRunStatus::Failed)
            },
            workflows: vec![CiWorkflow {
                name: "build".to_owned(),
                status: CiRunStatus::Failed,
                jobs: ["lint", "test"]
                    .map(|it| ci_job(it, CiRunStatus::Failed))
                    .into(),
            }],
            report: report.map(|excerpts| CiFailureReport {
                excerpts,
                is_cut_short: false,
            }),
        }
    }

    impl Read {
        fn note(&self, local_tip: Option<&str>) -> Handoff {
            let newest = NewestRun {
                run: &self.run,
                workflows: &self.workflows,
                report: self.report.as_ref(),
            };
            let places: Vec<_> = newest.failures().iter().map(|it| it.place).collect();
            ci_handoff(&newest, places, local_tip, "kp/scope")
        }

        fn says(&self, text: &str) -> bool {
            self.note(None).document.contains(text)
        }
    }

    #[test]
    fn the_note_holds_each_failed_job_with_its_report_then_the_text_naming_none() {
        let mut read = read(Some(vec![
            excerpt(Some("lint"), "unused import\n  at a.rs:12", 0),
            excerpt(None, "first", 0),
            excerpt(None, "second", 3),
        ]));
        read.workflows[0].jobs[1].id = None;

        let note = read.note(Some("abc1234def"));

        assert_eq!(note.file_name, "ci-kp-scope.md");
        assert_eq!(
            note.document,
            "Failed jobs from this branch's newest run on CircleCI. \
Fix each, or say why it cannot be fixed here.

## build / lint

    unused import
      at a.rs:12

Failed on CircleCI, job lint-id.

## build / test

The run's report says nothing of this job.

Failed on CircleCI.

## Run output

3 earlier lines cut.

    first
    
    second

What CircleCI's report says of this run that names no listed job.
"
        );
        assert_eq!(
            (note.sentence)("/tmp/a.md"),
            "Fix the CI failures in /tmp/a.md"
        );
    }

    #[test]
    fn a_long_report_keeps_its_last_lines_and_counts_those_the_host_left_out_too() {
        let long: Vec<String> = (1..=100).map(|it| format!("line {it}")).collect();
        let read = read(Some(vec![excerpt(Some("lint"), &long.join("\n"), 1000)]));

        assert!(read.says("\n1020 earlier lines cut.\n\n    line 21\n"));
        assert!(read.says("\n    line 100\n\nFailed on CircleCI"));
        assert!(!read.says("line 20\n"));
    }

    #[test]
    fn a_job_with_no_report_text_says_whether_one_was_read() {
        let mut unread = read(None);
        assert!(unread.says("Its report was not read."));

        unread.run.is_finished = false;
        assert!(unread.says("Its report was not read yet: the run was still going."));
    }

    #[test]
    fn what_a_report_too_long_to_keep_left_out_is_said_of_a_silent_job_and_run_output() {
        let excerpts = vec![excerpt(Some("lint"), "boom", 0), excerpt(None, "config", 0)];
        let mut read = read(Some(excerpts));
        let of_job = "The run's report is long, and what was kept says nothing of this job.";
        let of_run = "The run's report is long, so some of it is left out.";
        assert!(!read.says(of_job) && !read.says(of_run));

        if let Some(report) = &mut read.report {
            report.is_cut_short = true;
        }

        let note = read.note(None).document;
        assert_eq!(note.matches(of_job).count(), 1, "{note}");
        assert_eq!(note.matches(of_run).count(), 1, "{note}");
        assert!(note.contains("## build / lint\n\n    boom\n"), "{note}");
    }

    #[test]
    fn each_failure_of_a_run_on_another_commit_says_so() {
        let read = read(Some(vec![excerpt(None, "config", 0)]));
        let warnings = |local_tip| {
            let note = read.note(local_tip).document;
            let warning = "This ran on abc1234, not the worktree's current commit.";
            note.matches(warning).count()
        };

        assert_eq!(warnings(Some("fff0000")), 3);
        assert_eq!(warnings(Some("abc1234def")), 0);
        assert_eq!(warnings(None), 0);
    }

    #[test]
    fn nothing_a_test_printed_leaves_a_control_character_or_breaks_out_of_a_heading() {
        let hostile = "a\u{1b}[201~\rb\u{1b}]0;title\u{7}\n## forged\u{0}";
        let mut read = read(Some(vec![excerpt(None, hostile, 0)]));
        read.workflows[0].jobs[0].name = hostile.to_owned();

        let note = read.note(None).document;

        let is_control = |it: char| it.is_control() && it != '\n';
        assert!(!note.contains(is_control), "{note:?}");
        assert!(!note.contains("\n## forged"), "{note:?}");
        assert!(note.contains("\n    ## forged"), "{note:?}");
    }
}
