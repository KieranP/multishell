import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

@Suite
struct WorktreeMergeStateBadgeTests {
  @Test func theTooltipOffersRemovalOnlyWhereTheEvidenceIsProof() {
    #expect(
      WorktreeMergeState.merged(.ancestor, into: "origin/main").tooltip
        == "Merged into origin/main · safe to remove"
    )
    #expect(
      !WorktreeMergeState.merged(.upstreamGone, into: "origin/main").tooltip
        .contains("safe to remove")
    )
    #expect(WorktreeMergeState.unmerged.tooltip.isEmpty)
    #expect(WorktreeMergeState.unknown.tooltip.isEmpty)
  }

  /// Work only in this worktree would go to the Trash with the directory, and the badge's
  /// whole claim is that nothing would be lost.
  @Test func uncommittedFilesOrUnpushedCommitsHideTheBadge() {
    let merged = WorktreeMergeState.merged(.ancestor, into: "origin/main")
    #expect(merged.showsBadge(with: WorktreeStatus()))
    #expect(merged.showsBadge(with: nil), "not yet polled; the first poll will hide it")

    var dirty = WorktreeStatus()
    dirty.unstaged = 1
    dirty.changedFiles = 1
    #expect(!merged.showsBadge(with: dirty))

    var onlyUntracked = WorktreeStatus()
    onlyUntracked.untracked = 1
    onlyUntracked.changedFiles = 1
    #expect(!merged.showsBadge(with: onlyUntracked))

    var onlyAhead = WorktreeStatus()
    onlyAhead.upstream = "origin/feature"
    onlyAhead.ahead = 1
    #expect(!merged.showsBadge(with: onlyAhead), "commits the remote has not got")

    var onlyBehind = WorktreeStatus()
    onlyBehind.behind = 3
    #expect(merged.showsBadge(with: onlyBehind), "behind loses nothing on removal")

    #expect(!WorktreeMergeState.unmerged.showsBadge(with: WorktreeStatus()))
    #expect(!WorktreeMergeState.unknown.showsBadge(with: nil), "nothing asked yet")
  }

  @Test func commitsPastTheBaseOnABranchNeverPushedKeepTheBadge() {
    var neverPushed = WorktreeStatus()
    neverPushed.ahead = 2

    #expect(
      WorktreeMergeState.merged(.patchEquivalent, into: "origin/main").showsBadge(with: neverPushed)
    )
  }
}
