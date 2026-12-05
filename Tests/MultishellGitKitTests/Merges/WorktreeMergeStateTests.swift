import Foundation
import MultishellCore
import Testing

@testable import MultishellGitKit

/// What the screen reader and the removal dialog say, and which evidence
/// is strong enough to lead with deleting a branch.
@Suite
struct WorktreeMergeStateTests {
  @Test func onlyAncestryAndPatchEquivalenceAreProof() {
    #expect(WorktreeMergeState.merged(.ancestor, into: "origin/main").isCertain)
    #expect(WorktreeMergeState.merged(.patchEquivalent, into: "origin/main").isCertain)
    // A pull request closed without merging leaves the same trace.
    #expect(!WorktreeMergeState.merged(.upstreamGone, into: "origin/main").isCertain)
    #expect(!WorktreeMergeState.unmerged.isCertain)
  }

  @Test func aRebasedBranchSaysSoSoTheAbsentMergeCommitIsNotAPuzzle() {
    #expect(
      WorktreeMergeState.merged(.patchEquivalent, into: "origin/main").summary
        == "Merged into origin/main, rebased"
    )
  }

  @Test func theRemovalNoteWarnsWhereTheEvidenceIsOnlyAnUpstreamThatHasGone() {
    let certain = WorktreeMergeState.merged(.ancestor, into: "origin/main")
    #expect(certain.removalNote(branch: "feat") == "feat is merged into origin/main.")

    let note = WorktreeMergeState.merged(.upstreamGone, into: "origin/main")
      .removalNote(branch: "feat")
    #expect(note?.contains("squash-merged") == true)
    #expect(note?.contains("closed pull request") == true)

    #expect(WorktreeMergeState.unmerged.removalNote(branch: "feat") == nil)
    #expect(WorktreeMergeState.unknown.removalNote(branch: "feat") == nil)
  }

  @Test func onlyALinkedWorktreeOnABranchOfItsOwnCanBeBadged() {
    let main = Worktree(
      folder: URL(fileURLWithPath: "/r"),
      projectID: "/r",
      head: "a",
      branch: "main",
      isPrimary: true,
    )
    let trunk = Worktree(
      folder: URL(fileURLWithPath: "/t/main"),
      projectID: "/r",
      head: "a",
      branch: "main",
    )
    let feat = Worktree(
      folder: URL(fileURLWithPath: "/t/feat"),
      projectID: "/r",
      head: "a",
      branch: "feat",
    )
    let detached = Worktree(folder: URL(fileURLWithPath: "/t/d"), projectID: "/r", head: "abc1234")
    let bare = Worktree(
      folder: URL(fileURLWithPath: "/r.git"),
      projectID: "/r",
      head: "a",
      isBare: true,
    )

    #expect(WorktreeMergeState.applies(to: feat, defaultBranchName: "main"))
    // The main worktree cannot be removed, so "safe to remove" cannot apply.
    #expect(!WorktreeMergeState.applies(to: main, defaultBranchName: "main"))
    // The trunk's own checkout in a bare layout: not merged into itself.
    #expect(!WorktreeMergeState.applies(to: trunk, defaultBranchName: "main"))
    #expect(!WorktreeMergeState.applies(to: detached, defaultBranchName: "main"))
    #expect(!WorktreeMergeState.applies(to: bare, defaultBranchName: "main"))
  }
}
