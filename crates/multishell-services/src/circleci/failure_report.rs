//! What `circleci run get --failure-report` prints: a `## workflow:` heading over
//! a `### job:` one per failed job, whose heading ends in its execution.

use multishell_core::shared::printable_text::printable;
use multishell_subprocess::bounded_run::OUTPUT_KEPT;

use crate::ci_failure_report::CiFailureReport;

pub(crate) const WORKFLOW_HEADING: &str = "## workflow: ";
pub(crate) const JOB_HEADING: &str = "### job: ";
pub(crate) const EXECUTION_NOTE: &str = " (execution ";

/// Text under no heading is one excerpt naming no job.
pub(super) fn report_in(printed: &[u8]) -> CiFailureReport {
    let text = printable(&String::from_utf8_lossy(printed));
    let mut report = CiFailureReport {
        is_cut_short: printed.len() >= OUTPUT_KEPT,
        ..CiFailureReport::default()
    };
    let (mut workflow, mut job) = (None, None);
    let mut body = String::new();
    for line in text.split('\n') {
        let workflow_heading = line.strip_prefix(WORKFLOW_HEADING);
        let job_heading = line.strip_prefix(JOB_HEADING);
        if workflow_heading.is_none() && job_heading.is_none() {
            body.push_str(line);
            body.push('\n');
            continue;
        }
        report.add(workflow, job, &body);
        body.clear();
        workflow = workflow_heading.or(workflow);
        job = job_heading.map(without_execution);
    }
    report.add(workflow, job, &body);
    report
}

/// `playwright (execution 0, 1 of 2 failed)` is the job `playwright`; a bracket
/// of the job's own name, `build (arm64)`, stays.
fn without_execution(heading: &str) -> &str {
    match heading.rsplit_once(EXECUTION_NOTE) {
        Some((name, _)) if heading.ends_with(')') => name,
        _ => heading,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINTED: &str = "\
## workflow: prep_and_test

### job: playwright (execution 0, 1 of 2 failed)

#### step 104: Playwright [exit: 1]
  1 failed

### job: vitest (execution 0)

#### step 12: Vitest [exit: 1]
FAIL src/theme.test.ts

## workflow: nightly

### job: build (arm64) (execution 0, 1 of 1 failed)
error: linker failed
";

    fn filed(printed: &str) -> Vec<(Option<String>, Option<String>, String)> {
        let excerpts = report_in(printed.as_bytes()).excerpts.into_iter();
        excerpts.map(|it| (it.workflow, it.job, it.text)).collect()
    }

    fn section(workflow: &str, job: &str, text: &str) -> (Option<String>, Option<String>, String) {
        (
            Some(workflow.to_owned()),
            Some(job.to_owned()),
            text.to_owned(),
        )
    }

    #[test]
    fn each_jobs_steps_are_filed_under_its_workflow_and_its_name_without_the_execution() {
        let sections = [
            section(
                "prep_and_test",
                "playwright",
                "#### step 104: Playwright [exit: 1]\n  1 failed",
            ),
            section(
                "prep_and_test",
                "vitest",
                "#### step 12: Vitest [exit: 1]\nFAIL src/theme.test.ts",
            ),
            section("nightly", "build (arm64)", "error: linker failed"),
        ];

        assert_eq!(filed(PRINTED), sections);
        assert_eq!(filed(&PRINTED.replace('\n', "\r\n")), sections);
    }

    #[test]
    fn text_straight_under_a_workflow_names_no_job_and_not_the_one_before() {
        let printed = "## workflow: a\n### job: one\nfailed\n## workflow: b\nstopped";

        assert_eq!(
            filed(printed),
            [
                section("a", "one", "failed"),
                (Some("b".to_owned()), None, "stopped".to_owned()),
            ]
        );
    }

    #[test]
    fn text_with_no_heading_is_one_excerpt_of_no_job_and_a_blank_report_is_none() {
        let said = "Error calling workflow: 'ci'\nUnknown variable(s)";

        assert_eq!(filed(said), [(None, None, said.to_owned())]);
        assert_eq!(filed("\n \n"), []);
        assert_eq!(filed("## workflow: ci\n### job: test\n\n"), []);
    }

    #[test]
    fn terminal_styling_and_control_characters_are_left_out_of_what_is_drawn_and_copied() {
        let printed = "### job: test\n\u{1b}[31mred\u{1b}[0m\u{1b}[201~ rm\u{8}\tend";

        let sections = filed(printed);

        assert_eq!(sections[0].2, "red rm\tend");
    }

    #[test]
    fn a_report_read_to_its_bound_says_it_is_cut_short() {
        let mut printed = b"### job: test\n".to_vec();
        printed.resize(OUTPUT_KEPT - 1, b'x');
        assert!(!report_in(&printed).is_cut_short);

        printed.push(b'x');
        assert!(report_in(&printed).is_cut_short);
    }
}
