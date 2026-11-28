import Testing

@testable import MultishellAppCore

@Suite
struct PullRequestPageWordingTests {
  @Test func aBranchWithoutAPullRequestSaysWhetherTheRemoteHasIt() {
    let pushed = PullRequestPage.noPullRequest(isPushed: true)
    let unpushed = PullRequestPage.noPullRequest(isPushed: false)

    #expect(pushed.emptyText?.title == "No pull request for this branch")
    #expect(pushed.emptyText?.detail == "This branch is pushed and has no pull request yet.")
    #expect(
      unpushed.emptyText?.detail?.hasPrefix("The remote has no copy of this branch yet.") == true
    )
  }

  @Test func anUnreadListSaysWhyWhereAReadFailedAndAShownPullRequestSaysNothing() {
    #expect(PullRequestPage.notRead(problem: "offline").emptyText?.detail == "offline")
    #expect(PullRequestPage.pullRequest(.sample()).emptyText == nil)
  }
}
