//! What the agent is asked. English whatever the app's language: a model
//! reads it, nobody sees it; see docs/design/translation.md.

use multishell_git::RenameMaterial;

const INSTRUCTION: &str = "Name the work on the git branch below in two to five words, for a list \
of branches in a sidebar. Say what the work does, not how. Reply with the name alone on one \
line: no quotes, no markdown, no full stop, nothing else. Do not use any tool.";

/// A subject's head is all a name needs, and Linux caps one argument, the
/// whole prompt, at 128 KiB where git puts no bound on a subject.
const SUBJECT_BYTES_KEPT: usize = 300;

/// The branch is the read's own, the app's listing lagging a checkout.
pub(super) fn prompt(material: &RenameMaterial) -> String {
    let branch = material
        .branch
        .as_deref()
        .unwrap_or("none, HEAD is detached");
    let mut sections = vec![INSTRUCTION.to_owned(), format!("Branch: {branch}")];
    if !material.subjects.is_empty() {
        let subjects: Vec<String> = material
            .subjects
            .iter()
            .map(|subject| format!("- {}", head_of(subject, SUBJECT_BYTES_KEPT)))
            .collect();
        sections.push(format!(
            "Commit subjects, newest first:\n{}",
            subjects.join("\n")
        ));
    }
    if !material.diffstat.is_empty() {
        sections.push(format!("Files changed:\n{}", material.diffstat));
    }
    if !material.diff.is_empty() {
        let heading = if material.is_diff_cut {
            "The diff, cut short:"
        } else {
            "The diff:"
        };
        sections.push(format!("{heading}\n{}", material.diff));
    }
    sections.join("\n\n")
}

/// At most `limit` bytes of `text`, cut at a character.
fn head_of(text: &str, limit: usize) -> &str {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material() -> RenameMaterial {
        RenameMaterial {
            branch: Some("kp/billing-export".to_owned()),
            subjects: vec!["Add CSV export".to_owned(), "Seed billing".to_owned()],
            diffstat: "export.swift | 4 ++++".to_owned(),
            diff: "+let csv = true\n".to_owned(),
            is_diff_cut: false,
        }
    }

    #[test]
    fn the_prompt_carries_the_branch_its_subjects_stat_and_diff() {
        let text = prompt(&material());
        assert!(text.contains("Branch: kp/billing-export"));
        assert!(text.contains("- Add CSV export\n- Seed billing"));
        assert!(text.contains("export.swift | 4 ++++"));
        assert!(text.contains("The diff:\n+let csv = true"));
    }

    #[test]
    fn a_cut_diff_is_said_to_be_cut_and_a_detached_head_is_named() {
        let cut = RenameMaterial {
            branch: None,
            is_diff_cut: true,
            ..material()
        };
        let text = prompt(&cut);
        assert!(text.contains("The diff, cut short:"));
        assert!(text.contains("Branch: none, HEAD is detached"));
    }

    #[test]
    fn only_staged_work_leaves_out_the_subjects() {
        let staged = RenameMaterial {
            subjects: Vec::new(),
            ..material()
        };
        assert!(!prompt(&staged).contains("Commit subjects"));
    }

    #[test]
    fn a_prompt_from_the_longest_subjects_is_still_one_argument_linux_takes() {
        const LINUX_ARGUMENT_LIMIT: usize = 128 * 1024;
        let long = RenameMaterial {
            subjects: vec!["word ".repeat(2_000); 50],
            diff: "+".repeat(multishell_git::DIFF_BYTE_LIMIT),
            ..material()
        };

        let text = prompt(&long);

        assert!(text.len() < LINUX_ARGUMENT_LIMIT, "{} bytes", text.len());
        assert!(text.contains("- word word"));
    }
}
