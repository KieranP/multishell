//! What a service reports of a failed run, filed under the workflow and job each
//! part names, and held to what a page can draw and an agent can read.

use serde::{Deserialize, Serialize};

use super::ci_run::CiWorkflow;

/// Where a build fails is at the end, so it is the end that is kept. Sending a
/// job to an agent takes the last 80 of them.
const LINES_KEPT: usize = 200;
/// Of one part, as a single line can be a whole minified file.
const BYTES_KEPT: usize = 16 * 1024;
/// Each is a box of text the page draws again at every redraw.
const MOST_EXCERPTS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiFailureReport {
    pub excerpts: Vec<CiFailureExcerpt>,
    /// The service said more than was read or kept, past these excerpts.
    pub is_cut_short: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiFailureExcerpt {
    pub workflow: Option<String>,
    pub job: Option<String>,
    pub text: String,
    /// How many lines before the text were left out, whole or in part.
    pub cut_lines: usize,
}

impl CiFailureReport {
    /// Text that is blank is no excerpt.
    pub(super) fn add(&mut self, workflow: Option<&str>, job: Option<&str>, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.excerpts.len() == MOST_EXCERPTS {
            self.is_cut_short = true;
            return;
        }
        let (kept, cut_lines) = end_of(text);
        self.excerpts.push(CiFailureExcerpt {
            workflow: workflow.map(str::to_owned),
            job: job.map(str::to_owned),
            text: kept.to_owned(),
            cut_lines,
        });
    }

    /// A job run twice, as parallel executions are, has its excerpts joined.
    pub fn excerpt_of(&self, workflow: &str, job: &str) -> Option<CiFailureExcerpt> {
        let excerpts = self.excerpts.iter().filter(|it| it.is_of(workflow, job));
        excerpts.cloned().reduce(|joined, next| CiFailureExcerpt {
            text: format!("{}\n\n{}", joined.text, next.text),
            cut_lines: joined.cut_lines + next.cut_lines,
            ..joined
        })
    }

    /// Those no listed job holds, a configuration error before any ran say.
    pub fn unplaced_among(&self, workflows: &[CiWorkflow]) -> Vec<&CiFailureExcerpt> {
        let is_placed = |excerpt: &CiFailureExcerpt| {
            workflows.iter().any(|workflow| {
                let mut jobs = workflow.jobs.iter();
                jobs.any(|job| excerpt.is_of(&workflow.name, &job.name))
            })
        };
        self.excerpts.iter().filter(|it| !is_placed(it)).collect()
    }
}

impl CiFailureExcerpt {
    /// One naming no workflow is its job's in any.
    fn is_of(&self, workflow: &str, job: &str) -> bool {
        self.job.as_deref() == Some(job) && self.workflow.as_deref().is_none_or(|it| it == workflow)
    }
}

/// The last whole lines within both bounds, or the end of the last line where
/// it alone is past them, and how many lines were not kept whole.
fn end_of(text: &str) -> (&str, usize) {
    let mut start = text.len();
    let mut kept = 0;
    for line in text.rsplit('\n').take(LINES_KEPT) {
        let line_break = usize::from(kept > 0);
        let line_start = start - line_break - line.len();
        if text.len() - line_start > BYTES_KEPT {
            break;
        }
        start = line_start;
        kept += 1;
    }
    if kept == 0 {
        start = text.ceil_char_boundary(text.len() - BYTES_KEPT);
    }
    (&text[start..], text.split('\n').count() - kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{CiJob, CiRunStatus};

    fn report(sections: &[(Option<&str>, Option<&str>, &str)]) -> CiFailureReport {
        let mut report = CiFailureReport::default();
        for (workflow, job, text) in sections {
            report.add(*workflow, *job, text);
        }
        report
    }

    fn workflow(name: &str, jobs: &[&str]) -> CiWorkflow {
        let job = |name: &&str| CiJob {
            id: None,
            name: (*name).to_owned(),
            status: CiRunStatus::Failed,
        };
        CiWorkflow {
            name: name.to_owned(),
            status: CiRunStatus::Failed,
            jobs: jobs.iter().map(job).collect(),
        }
    }

    fn kept(text: &str) -> (String, usize) {
        let report = report(&[(None, None, text)]);
        (
            report.excerpts[0].text.clone(),
            report.excerpts[0].cut_lines,
        )
    }

    #[test]
    fn a_job_holds_the_text_of_each_of_its_executions_and_no_other_workflows() {
        let report = report(&[
            (Some("ci"), Some("test"), "first"),
            (Some("nightly"), Some("test"), "elsewhere"),
            (Some("ci"), Some("test"), "second"),
            (None, Some("lint"), "anywhere"),
        ]);
        let text = |workflow, job| report.excerpt_of(workflow, job).map(|it| it.text);

        assert_eq!(text("ci", "test").as_deref(), Some("first\n\nsecond"));
        assert_eq!(text("nightly", "test").as_deref(), Some("elsewhere"));
        assert_eq!(text("ci", "lint").as_deref(), Some("anywhere"));
        assert_eq!(text("ci", "build"), None);
    }

    #[test]
    fn text_no_listed_job_holds_is_unplaced() {
        let report = report(&[
            (None, None, "config error"),
            (Some("ci"), Some("test"), "placed"),
            (Some("ci"), Some("gone"), "no such job"),
            (Some("other"), Some("test"), "no such workflow"),
            (None, Some("test"), "placed in any"),
        ]);
        let texts = |workflows: &[CiWorkflow]| -> Vec<String> {
            let unplaced = report.unplaced_among(workflows).into_iter();
            unplaced.map(|it| it.text.clone()).collect()
        };

        assert_eq!(
            texts(&[workflow("ci", &["test", "lint"])]),
            ["config error", "no such job", "no such workflow"]
        );
        assert_eq!(texts(&[]).len(), 5);
    }

    #[test]
    fn a_long_excerpt_keeps_its_last_lines_and_counts_those_before_them() {
        let lines: Vec<String> = (1..=LINES_KEPT + 3)
            .map(|it| format!("line {it}"))
            .collect();

        assert_eq!(kept(&lines.join("\n")), (lines[3..].join("\n"), 3));
        assert_eq!(kept(&lines[3..].join("\n")), (lines[3..].join("\n"), 0));
    }

    #[test]
    fn long_lines_are_kept_whole_while_they_fit_and_a_longer_last_one_keeps_its_end() {
        let half = "x".repeat(BYTES_KEPT / 2);
        let [first, second, third] = ["a", "b", "c"].map(|it| format!("{it}{}", &half[2..]));
        let all = [first, second.clone(), third.clone()].join("\n");
        assert_eq!(kept(&all), (format!("{second}\n{third}"), 1));

        let (text, cut_lines) = kept(&format!("before\n{}end", "\u{20ac}".repeat(BYTES_KEPT)));
        assert_eq!(cut_lines, 2);
        assert!(text.len() <= BYTES_KEPT && text.len() > BYTES_KEPT - 3);
        assert!(text.starts_with('\u{20ac}') && text.ends_with("end"));
    }

    #[test]
    fn a_report_of_more_jobs_than_a_page_draws_says_it_is_cut_short() {
        let names: Vec<String> = (0..=MOST_EXCERPTS).map(|it| format!("job {it}")).collect();
        let sections: Vec<_> = names
            .iter()
            .map(|name| (Some("ci"), Some(name.as_str()), "failed"))
            .collect();

        let full = report(&sections[..MOST_EXCERPTS]);
        let over = report(&sections);

        assert_eq!((full.excerpts.len(), full.is_cut_short), (40, false));
        assert_eq!((over.excerpts.len(), over.is_cut_short), (40, true));
    }
}
