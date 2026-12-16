//! Where a branch left another, or whether git could say.

use std::path::Path;

use super::{GitRefusal, output_of, run};
use crate::protocol::SessionExit;

/// `None` where git finds no common ancestor in a full clone, or `HEAD` is
/// unborn; a shallow clone may lack the ancestor past its cut, no verdict.
pub(crate) async fn merge_base(
    git: &Path,
    worktree: &Path,
    base: &str,
) -> Result<Option<String>, GitRefusal> {
    let arguments = ["merge-base", "HEAD", base];
    let output = run(git, worktree, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if output.succeeded() {
        let found = String::from_utf8_lossy(&output.standard_output)
            .trim()
            .to_owned();
        return Ok(Some(found));
    }
    let refusal = GitRefusal::of(&output, &arguments);
    if output.exit == SessionExit::Code(1) {
        let shallow = output_of(git, worktree, &["rev-parse", "--is-shallow-repository"]).await;
        let is_full = shallow.is_ok_and(|output| {
            String::from_utf8_lossy(&output.standard_output).starts_with("false")
        });
        return if is_full { Ok(None) } else { Err(refusal) };
    }
    let head = run(git, worktree, &["rev-parse", "--verify", "--quiet", "HEAD"]).await;
    match head {
        Ok(output) if output.exit == SessionExit::Code(1) => Ok(None),
        _ => Err(refusal),
    }
}
