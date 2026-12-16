//! Prints the licence texts of the crates compiled into the app and its helper
//! on this machine's platform, and into the helper for each Rust target named
//! as an argument; Docs/develop/dependencies.md.

mod linked_crates;
mod texts;

use std::path::PathBuf;
use std::process::ExitCode;

use linked_crates::linked_crates;
use texts::licence_texts;

#[derive(Debug, thiserror::Error)]
pub(crate) enum LicenceError {
    #[error("{0}: {1}")]
    Command(&'static str, String),
    #[error("reading what `cargo metadata` said: {0}")]
    Metadata(#[from] serde_json::Error),
    #[error("{}: {}", .0.display(), .1)]
    Text(PathBuf, std::io::Error),
    #[error(
        "no licence text ships with {}. Add each one's to Licenses/crates/ and name it in crates/multishell-packaging/src/texts.rs",
        .0.join(", ")
    )]
    NoText(Vec<String>),
}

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
    licence_texts(&crates, &workspace.join("Licenses"))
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
