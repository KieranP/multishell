import Testing

@testable import MultishellGitKit

/// The pure choice of which ref a merge check measures against. No git.
@Suite
struct DefaultBranchTests {
  @Test func aBaseWithASlashInItsBranchNameIsNotTheLocalBranchOfItsLastPart() throws {
    let refs = [BranchRef(fullName: "refs/remotes/origin/team/main", tip: "a")]

    let base = try #require(DefaultBranch.resolve(from: refs, override: "team/main"))

    #expect(base.isSameBranch(as: "team/main"))
    #expect(!base.isSameBranch(as: "main"))
  }

  @Test func theRemoteIsPreferredOverALocalBranchOfTheSameName() {
    let refs = DefaultBranch.candidateRefs(
      override: nil,
      originHeadTarget: "refs/remotes/origin/main",
    )
    #expect(refs.first == "refs/remotes/origin/main")
    #expect(refs.contains("refs/heads/main"))
    #expect(
      refs.firstIndex(of: "refs/remotes/origin/main")! < refs.firstIndex(of: "refs/heads/main")!
    )
  }

  @Test func withoutAnOriginHeadTheUsualNamesAreTriedInOrder() {
    #expect(
      DefaultBranch.candidateRefs(override: nil, originHeadTarget: nil) == [
        "refs/remotes/origin/main", "refs/remotes/origin/master",
        "refs/heads/main", "refs/heads/master",
      ]
    )
  }

  @Test func anOverrideIsTriedOnTheRemoteThenLocallyAndNothingFallsBackAfterIt() {
    #expect(
      DefaultBranch.candidateRefs(override: " develop ", originHeadTarget: "origin/main") == [
        "refs/remotes/origin/develop", "refs/heads/develop", "refs/remotes/develop",
      ]
    )
    // Typed in full, as the caption shows it.
    #expect(
      DefaultBranch.candidateRefs(override: "upstream/trunk", originHeadTarget: nil).contains(
        "refs/remotes/upstream/trunk"
      )
    )
  }

  @Test func theClonesOwnDefaultIsReadFromTheSymbolicRefInTheSameScan() {
    let refs = [
      BranchRef(fullName: "refs/remotes/origin/main", tip: "a"),
      BranchRef(fullName: "refs/remotes/origin/trunk", tip: "b"),
      BranchRef(
        fullName: RefName.originHead,
        tip: "b",
        symref: "refs/remotes/origin/trunk",
      ),
    ]
    #expect(
      DefaultBranch.resolve(from: refs, override: nil)?.shortName == "origin/trunk",
      "origin/HEAD wins over the origin/main guess that follows it",
    )
  }

  @Test func resolvingTakesTheFirstCandidateTheRepositoryActuallyHas() {
    let refs = [
      BranchRef(fullName: "refs/heads/main", tip: "local"),
      BranchRef(fullName: "refs/remotes/origin/main", tip: "remote"),
    ]
    let resolved = DefaultBranch.resolve(from: refs, override: nil)
    #expect(
      resolved
        == DefaultBranch(
          shortName: "origin/main",
          nameWithoutRemote: "main",
          tip: "remote",
          fullName: "refs/remotes/origin/main",
        )
    )

    let localOnly = DefaultBranch.resolve(from: [refs[0]], override: nil)
    #expect(localOnly?.shortName == "main")
  }

  @Test func aWorktreeOnARemoteBaseIsToldByItsBranchPastTheRemote() {
    func base(_ fullName: String, short: String, withoutRemote: String) -> DefaultBranch {
      DefaultBranch(
        shortName: short,
        nameWithoutRemote: withoutRemote,
        tip: "a",
        fullName: fullName,
      )
    }
    let slashed = base(
      "refs/remotes/team/origin/main",
      short: "team/origin/main",
      withoutRemote: "main",
    )
    let local = base("refs/heads/main", short: "main", withoutRemote: "main")

    #expect(slashed.isSameBranch(as: "main"))
    #expect(!slashed.isSameBranch(as: "feature"))
    #expect(local.isSameBranch(as: "main"))
    #expect(!local.isSameBranch(as: "heads/main"))
  }

  @Test func aBaseOnARemoteNamedWithASlashIsNamedPastTheWholeRemote() {
    let refs = [BranchRef(fullName: "refs/remotes/team/origin/main", tip: "a")]

    let resolved = DefaultBranch.resolve(
      from: refs,
      override: "team/origin/main",
      remoteNames: ["team", "team/origin"],
    )

    #expect(resolved?.nameWithoutRemote == "main")
  }

  @Test func anOverrideNamingNothingLeavesNoDefaultBranchRatherThanAGuess() {
    let refs = [BranchRef(fullName: "refs/remotes/origin/main", tip: "a")]
    #expect(DefaultBranch.resolve(from: refs, override: "trunk") == nil)
    #expect(DefaultBranch.resolve(from: [], override: nil) == nil)
  }
}
