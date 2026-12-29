//! Which paths git ignores.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::ProgramOutput;

use super::git_run::PATHS_PER_COMMAND;
use super::{GitRefusal, run};

/// Whether git ignores the path; `Err` where it could not say.
pub async fn is_ignored(git: &Path, folder: &Path, path: &str) -> Result<bool, GitRefusal> {
    let output = check_ignore(git, folder, &["check-ignore", "-q"], &[plain_path(path)]).await?;
    Ok(output.succeeded())
}

/// Which of `paths` git ignores; a directory holding a tracked file is not
/// one.
pub async fn ignored_paths(
    git: &Path,
    folder: &Path,
    paths: &[PathBuf],
) -> Result<HashSet<PathBuf>, GitRefusal> {
    let mut ignored = HashSet::new();
    for paths in paths.chunks(PATHS_PER_COMMAND) {
        let asked: Vec<String> = paths
            .iter()
            .map(|path| plain_path(path.display()))
            .collect();
        let unquoted = ["-c", "core.quotePath=false", "check-ignore"];
        let output = check_ignore(git, folder, &unquoted, &asked).await?;
        let answered = String::from_utf8_lossy(&output.standard_output);
        let by_answer: HashMap<&str, &PathBuf> =
            asked.iter().map(String::as_str).zip(paths).collect();
        let named = answered.lines().filter_map(|line| by_answer.get(line));
        ignored.extend(named.map(|path| (*path).clone()));
    }
    Ok(ignored)
}

/// `check-ignore` reads pathspec magic after `--` and refuses
/// `--literal-pathspecs`; `./` makes any path a plain one, echoed back.
fn plain_path(path: impl std::fmt::Display) -> String {
    format!("./{path}")
}

async fn check_ignore(
    git: &Path,
    folder: &Path,
    command: &[&str],
    plain_paths: &[String],
) -> Result<ProgramOutput, GitRefusal> {
    let mut arguments = command.to_vec();
    arguments.push("--");
    arguments.extend(plain_paths.iter().map(String::as_str));
    let output = run(git, folder, &arguments).await?;
    match output.exit {
        // 1 is "none ignored", an answer like any other.
        ProgramExit::Code(0 | 1) => Ok(output),
        ProgramExit::Code(_) | ProgramExit::Signal(_) => Err(GitRefusal::of(&output, &arguments)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{git_for_tests, repository};

    #[tokio::test]
    async fn a_path_that_looks_like_pathspec_magic_is_asked_as_a_plain_path() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "build/\n").unwrap();
        std::fs::create_dir_all(top.join(":!notes")).unwrap();
        std::fs::create_dir_all(top.join("build")).unwrap();
        let git = git_for_tests();

        let asked = [":!notes", "build"].map(PathBuf::from);
        let ignored = ignored_paths(&git, &top, &asked).await;

        assert_eq!(ignored, Ok(HashSet::from([PathBuf::from("build")])));
        assert_eq!(is_ignored(&git, &top, ":!notes").await, Ok(false));
        assert_eq!(is_ignored(&git, &top, "build").await, Ok(true));
    }

    #[tokio::test]
    async fn more_paths_than_one_command_line_takes_are_each_answered() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "*.log\n").unwrap();
        let folders = ["f".repeat(200), "g".repeat(200), "h".repeat(200)].join("/");
        let named = |extension: &str| {
            let path = |index| PathBuf::from(format!("{folders}/{index}.{extension}"));
            (0..2_500).map(path).collect::<Vec<PathBuf>>()
        };
        let (logs, sources) = (named("log"), named("rs"));

        let asked = [logs.clone(), sources].concat();
        let ignored = ignored_paths(&git_for_tests(), &top, &asked).await;

        assert_eq!(ignored, Ok(HashSet::from_iter(logs)));
    }

    #[tokio::test]
    async fn a_folder_in_no_repository_is_a_refusal_and_not_nothing_ignored() {
        let (scratch, _top) = repository();
        let git = git_for_tests();

        assert!(is_ignored(&git, scratch.path(), "a.txt").await.is_err());
        let asked = [PathBuf::from("a.txt")];
        assert!(ignored_paths(&git, scratch.path(), &asked).await.is_err());
    }
}
