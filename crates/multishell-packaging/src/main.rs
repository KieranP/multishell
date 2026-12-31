//! Prints the licence texts of the crates in the app and its helper here, and in the helper for
//! each Rust target named. See docs/develop/dependencies.md.

mod licence_texts;
mod linked_crates;

use std::path::PathBuf;
use std::process::ExitCode;

use licence_texts::licence_texts;
use linked_crates::linked_crates;

#[derive(Debug, thiserror::Error)]
enum LicenceError {
    #[error("{0}: {1}")]
    CommandFailed(&'static str, String),
    #[error("reading what `cargo metadata` said: {0}")]
    Metadata(#[from] serde_json::Error),
    #[error("{}: {}", .0.display(), .1)]
    UnreadableFile(PathBuf, std::io::Error),
    #[error(
        "no licence text ships with {}. Add each one's as licenses/crates/NAME.txt",
        .0.join(", ")
    )]
    CratesWithoutText(Vec<String>),
}

#[expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "the texts are what the build script reads"
)]
fn main() -> ExitCode {
    let helper_targets: Vec<String> = std::env::args().skip(1).collect();
    match every_linked_crates_texts(&helper_targets) {
        Ok(texts) => {
            print!("{texts}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn every_linked_crates_texts(helper_targets: &[String]) -> Result<String, LicenceError> {
    let (workspace, crates) = linked_crates(helper_targets)?;
    licence_texts(&crates, &workspace.join("licenses"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_crate_the_app_and_its_helper_link_has_a_text() {
        let texts = every_linked_crates_texts(&[]).unwrap();

        for linked in ["gpui 0.", "libghostty-vt 0.", "tree-sitter-json 0."] {
            assert!(texts.contains(&format!("\n{linked}")), "{linked}");
        }
        assert!(!texts.contains("\nmultishell-core "));
        assert!(!texts.contains("\nthiserror-impl "));
    }
}
