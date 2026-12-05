import Foundation
import MultishellCore
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit
@testable import MultishellServices

/// The merged badge: what each worktree is measured against, and what a
/// pass that finds nothing moved costs.
@Suite(.serialized) @MainActor
struct AppModelBranchScansTests {
  @Test func aBranchThatLandsGetsItsBadgeAndTheMainWorktreeNeverDoes() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feat = try await harness.createWorktree(onBranch: "feat")
    let main = try #require(harness.worktree(onBranch: "main"))

    // Cut from the trunk's own tip and not yet written in: an ancestor of
    // main from the moment it existed, and not merged.
    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .unmerged, "a worktree just made is not merged")

    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "work"],
      in: feat.folder,
    )
    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .unmerged)
    #expect(
      harness.model.defaultBranch(of: harness.project)?.shortName == "main",
      "no remote, so the local branch",
    )

    _ = try await harness.git.run(
      ["merge", "-q", "--no-ff", "-m", "merge", "feat"],
      in: harness.project.folder,
    )
    await harness.model.refreshBranchScans()

    #expect(harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"))
    #expect(harness.model.mergeState(of: main) == .unknown, "the trunk is not merged into itself")
    #expect(harness.model.presentedError == nil)
  }

  @Test func aLoneProjectsRefreshLeavesTheRoundsBudgetAsItFoundIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.mergeReadLog.budget = .seconds(2)
    harness.model.mergeReadLog.remember(["a": .seconds(1), "b": .seconds(1), "c": .seconds(1)])
    harness.model.mergeReadLog.remember(["d": .seconds(1)])
    harness.model.mergeReadLog.beginRound()
    #expect(harness.model.mergeReadLog.admit(["a", "b"], sharingRound: true).count == 2)

    await harness.model.refreshBranchScan(of: harness.project)

    #expect(harness.model.mergeReadLog.admit(["c", "d"], sharingRound: true).count == 1)
  }

  @Test func aTrunkThatMovedUnderEveryBranchIsReAskedOverSeveralRounds() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    var trees: [Worktree] = []
    for branch in ["one", "two", "three"] {
      trees.append(try await harness.createWorktree(onBranch: branch))
    }
    for tree in trees {
      _ = try await harness.git.run(
        ["commit", "-q", "--allow-empty", "-m", "work"],
        in: tree.folder,
      )
    }
    await harness.model.refreshBranchScans()
    #expect(trees.allSatisfy { harness.model.mergeState(of: $0) == .unmerged })
    harness.model.mergeReadLog.budget = .zero

    for tree in trees {
      _ = try await harness.git.run(
        ["merge", "-q", "--no-ff", "-m", "merge", tree.name],
        in: harness.project.folder,
      )
    }
    let mergedCount = { trees.filter { harness.model.mergeState(of: $0) != .unmerged }.count }
    await harness.model.refreshBranchScans()
    #expect(mergedCount() == 1, "one read a round where the budget allows none")
    await harness.model.refreshBranchScans()
    #expect(mergedCount() == 2)
    await harness.model.refreshBranchScans()
    #expect(mergedCount() == 3, "and none left behind")
  }

  /// The badge reads "safe to remove", so a claimed path or a running stage hides it; a
  /// removal's own badge stands while its hook runs.
  @Test func aWorktreeStillBeingBuiltDoesNotWearTheMergedBadge() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feat = try await harness.createWorktree(onBranch: "feat")
    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "work"],
      in: feat.folder,
    )
    _ = try await harness.git.run(
      ["merge", "-q", "--no-ff", "-m", "merge", "feat"],
      in: harness.project.folder,
    )
    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"))

    harness.model.pathClaims.claim(feat.id)
    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .unknown, "a claimed path forgets")

    harness.model.pathClaims.release(feat.id)
    harness.model.worktreeOperations.begin(.postCreateHook, on: feat.id)
    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .unknown, "and a stage computes nothing new")

    harness.model.worktreeOperations.finish(.postCreateHook, on: feat.id)
    await harness.model.refreshBranchScans()
    #expect(
      harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"),
      "and back after",
    )

    harness.model.worktreeOperations.begin(.preDeleteHook, on: feat.id)
    await harness.model.refreshBranchScans()
    #expect(
      harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"),
      "a removal keeps the badge it is asking about",
    )
  }

  /// Writing a dictionary entry back unchanged still redraws every view watching it, and the
  /// status poll would do that to the whole sidebar every minute.
  @Test func aPassThatChangesNothingDoesNotDisturbTheViews() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    _ = try await harness.createWorktree(onBranch: "feat")
    await harness.model.refreshBranchScans()

    let model = harness.model
    let fired = AtomicFlag()
    withObservationTracking {
      _ = model.mergeStates
      _ = model.defaultBranchScans
    } onChange: {
      fired.raise()
    }
    await harness.model.refreshBranchScans()

    #expect(!fired.isRaised, "nothing moved, so nothing to redraw")
  }

  /// A verdict recorded from a failed call would be pinned to the new tip and never asked
  /// about again.
  @Test func aFailedReadLeavesTheBranchToBeAskedAboutAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feat = try await harness.createWorktree(onBranch: "feat")

    // Tip AAA, then BBB, and `branch --merged` fails on every pass after
    // the first: the branch moved, and nothing can say where it stands.
    let model = try harness.modelOnFakeGit(
      """
      SEEN="$SCRATCH/passes"
      printf x >> "$SEEN"
      PASS=$(wc -c < "$SEEN" | tr -d ' ')
      case "$*" in
        for-each-ref*)
          if [ "$PASS" -le 2 ]; then TIP=AAA; else TIP=BBB; fi
          printf 'refs/heads/main\\tMMM\\t\\t\\nrefs/heads/feat\\t%s\\t\\t\\n' "$TIP" ;;
        branch\\ --merged*)
          if [ "$PASS" -le 2 ]; then echo main; else exit 128; fi ;;
        cherry*) echo '+ AAA' ;;
        *) exit 0 ;;
      esac
      """
    )

    await model.refreshBranchScans()
    #expect(model.mergeState(of: feat) == .unmerged, "a first answer, from a working git")

    await model.refreshBranchScans()
    let afterFailure = harness.gitCallCount(startingWith: "branch --merged")

    await model.refreshBranchScans()
    let afterRetry = harness.gitCallCount(startingWith: "branch --merged")
    #expect(afterRetry > afterFailure, "the failed pass must not settle the question")
  }

  @Test func aBranchWhoseReadKeepsFailingWaitsItsTurnBehindOneNeverRead() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    _ = try await harness.createWorktree(onBranch: "bad")
    let good = try await harness.createWorktree(onBranch: "good")
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        for-each-ref*)
          printf 'refs/heads/main\\tMMM\\t\\t\\nrefs/heads/bad\\tBBB\\t\\t\\nrefs/heads/good\\tGGG\\t\\t\\n' ;;
        branch\\ --merged*) echo main ;;
        cherry*bad*) exit 128 ;;
        cherry*) echo '+ AAA' ;;
        *) exit 0 ;;
      esac
      """
    )
    model.mergeReadLog.budget = .zero

    await model.refreshBranchScans()
    await model.refreshBranchScans()

    #expect(model.mergeState(of: good) == .unmerged)
  }

  /// The ref read answers two questions, so a failure taken as an answer drops every badge,
  /// the base, and every commit date the rows are ordered by.
  @Test func aFailedRefReadLeavesTheBaseWhereItWas() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        for-each-ref*)
          if [ -f "$SCRATCH/read-once" ]; then exit 128; fi
          : > "$SCRATCH/read-once"
          printf 'refs/heads/main\\tMMM\\t\\t\\n' ;;
        branch\\ --merged*) echo main ;;
        *) exit 0 ;;
      esac
      """
    )

    await model.refreshBranchScans()
    #expect(model.defaultBranch(of: harness.project)?.shortName == "main")

    await model.refreshBranchScans()

    #expect(
      model.defaultBranch(of: harness.project)?.shortName == "main",
      "a failed read settles nothing",
    )
  }

  /// The badge is on the status poll, so what it costs when nothing has
  /// moved is the ceiling on how often it may run.
  @Test func projectsAreScannedForBranchesSeveralAtATime() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let other = harness.root.appendingPathComponent("other", isDirectory: true)
    try FileManager.default.createDirectory(at: other, withIntermediateDirectories: true)
    harness.store.addProject(at: other)
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        for-each-ref*)
          touch "$SCRATCH/scan-$$"; sleep 0.5
          ls "$SCRATCH" | grep -c '^scan-' >> "$SCRATCH/overlap"; rm -f "$SCRATCH/scan-$$" ;;
      esac
      """
    )

    await model.refreshBranchScans()

    let overlap = try String(
      contentsOf: harness.root.appendingPathComponent("overlap"),
      encoding: .utf8,
    )
    #expect(
      overlap.split(separator: "\n").contains { line in
        Int(line.trimmingCharacters(in: .whitespaces)) ?? 0 >= 2
      },
      "\(overlap)",
    )
  }

  @Test func aSlowProjectHoldsOnlyItsOwnSlotWhileTheOthersAreScanned() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    try "".write(
      to: harness.project.folder.appendingPathComponent(".slow"),
      atomically: true,
      encoding: .utf8,
    )
    for name in ["p1", "p2", "p3", "p4"] {
      let other = harness.root.appendingPathComponent(name, isDirectory: true)
      try FileManager.default.createDirectory(at: other, withIntermediateDirectories: true)
      harness.store.addProject(at: other)
    }
    let release = harness.root.appendingPathComponent("release")
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        for-each-ref*)
          if [ -e .slow ]; then
            \(harness.holdLine(until: release))
          else
            echo "$PWD" >> "$SCRATCH/scanned"
          fi ;;
      esac
      """
    )
    let scanned = {
      ((try? String(
        contentsOf: harness.root.appendingPathComponent("scanned"),
        encoding: .utf8,
      )) ?? "")
      .split(separator: "\n").count
    }

    let round = Task { await model.refreshBranchScans() }
    try await waitUntil { scanned() == 4 }
    let scannedWhileHeld = scanned()
    try "".write(to: release, atomically: true, encoding: .utf8)
    await round.value

    #expect(scannedWhileHeld == 4)
  }

  @Test func aSecondPassAsksGitNothingAboutABranchThatHasNotMoved() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feat = try await harness.createWorktree(onBranch: "feat")

    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        for-each-ref*) printf 'refs/heads/main\\tAAA\\t\\t\\nrefs/heads/feat\\tBBB\\t\\t\\n' ;;
        branch\\ --merged*) echo main ;;
        cherry*) echo '+ BBB' ;;
      esac
      """
    )

    await model.refreshBranchScans()
    let first = harness.gitCalls()
    #expect(first.filter { $0.hasPrefix("branch --merged") }.count == 1)
    #expect(first.contains { $0.hasPrefix("cherry") })
    #expect(model.mergeState(of: feat) == .unmerged)

    await model.refreshBranchScans()
    let second = harness.gitCalls().dropFirst(first.count)

    #expect(!second.contains { $0.hasPrefix("branch --merged") || $0.hasPrefix("cherry") })
    #expect(second.count == 1, "the one read that says nothing moved, and nothing else")
    #expect(model.mergeState(of: feat) == .unmerged)
  }

  /// The verdict is memoised on its inputs, the gone upstream included: a first push puts one
  /// back without moving either tip.
  @Test func aBadgeFromAGoneUpstreamGoesWhenAPushPutsTheUpstreamBack() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let path = harness.project.folder
    try await harness.addOrigin()

    let feat = try await harness.createWorktree(onBranch: "feat")
    // Two real commits: the squash shares a patch id with neither, so only the gone
    // upstream answers for the branch.
    try await TestRepository.commit(
      "work",
      files: ["feat.txt": "a\n"],
      in: feat.folder,
      using: harness.git,
    )
    try await TestRepository.commit(
      "more work",
      files: ["feat-too.txt": "b\n"],
      in: feat.folder,
      using: harness.git,
    )
    _ = try await harness.git.run(["push", "-q", "-u", "origin", "feat"], in: feat.folder)
    // One commit of the branch's whole tree; two mirroring its own would be a
    // cherry-pick, which `git cherry` answers for first.
    try await TestRepository.squashMergeOnTheRemote(
      "feat",
      files: ["feat.txt": "a\n", "feat-too.txt": "b\n"],
      in: path,
      using: harness.git,
    )

    await harness.model.refreshBranchScans()
    #expect(harness.model.mergeState(of: feat) == .merged(.upstreamGone, into: "origin/main"))

    _ = try await harness.git.run(["push", "-q", "-u", "origin", "feat"], in: feat.folder)
    await harness.model.refreshBranchScans()

    #expect(harness.model.mergeState(of: feat) == .unmerged, "the sign it was badged on is gone")
    #expect(harness.model.presentedError == nil)
  }

  /// The same call forgets the merge badges; losing the dates too would leave a trunk-less
  /// repository with nothing to order by.
  @Test func forgettingAProjectsMergeStatesKeepsItsCommitDates() {
    let harness = Harness()
    harness.model.lastCommitDates[harness.feature.id] = Date(timeIntervalSince1970: 2000)
    harness.model.mergeStates[harness.feature.id] = .unmerged

    harness.model.forgetMergeStates(ofProject: harness.project.id)
    #expect(harness.model.mergeStates.isEmpty, "the badges go")
    #expect(harness.model.lastCommitDates.count == 1, "the dates stay")
  }

  @Test func aMergedPullRequestHeadedByTheTipIsProofTheBranchLanded() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, _) = harness.connectServices()
    try await harness.addOrigin()
    let feat = try await harness.createWorktree(onBranch: "feat")
    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "work"],
      in: feat.folder,
    )
    try await harness.pushToGitHubOrigin(feat)
    let tip = try await harness.tip(of: feat)
    host.answer(
      .success([.sample(number: 9, state: .merged, headBranch: "feat", headCommit: tip)])
    )

    await harness.model.refreshBranchScan(of: harness.project)
    await harness.model.refreshServices(ofProject: harness.project.id)

    let state = harness.model.mergeState(of: feat)
    #expect(state == .merged(.pullRequest(number: 9), into: "origin/main"), "named as git's are")
    #expect(state.isCertain, "the removal dialog leads with deleting the branch")
  }

  @Test func anOlderScanLandingLastLeavesTheNewerOnesUpstreams() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    let project = harness.project.folder
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/release"],
      in: project,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: project)
    _ = try await harness.git.run(
      ["branch", "-q", "--track", "side", "origin/release"],
      in: project,
    )
    let sidePath = harness.model.effectiveWorktreeSettings(for: harness.project)
      .worktreePath(forBranch: "side", in: harness.project)
    _ = try await harness.git.run(["worktree", "add", "-q", sidePath.path, "side"], in: project)
    let feat = try await harness.createWorktree(onBranch: "feat")
    _ = try await harness.git.run(["push", "-q", "-u", "origin", "feat"], in: feat.folder)
    await harness.model.refreshWorktrees(of: harness.project)
    let slow = harness.root.appendingPathComponent("reflog-slow")
    let started = harness.root.appendingPathComponent("reflog-started")
    let gate = harness.root.appendingPathComponent("reflog-gate")
    try Data().write(to: slow)
    try harness.wrapGit(
      in: """
        case "$*" in *reflog*) [ -e '\(slow.path)' ] && /usr/bin/touch '\(started.path)' && \(harness.holdLine(until: gate)) ;; esac
        """
    )
    harness.model.remoteState.branchStartPoints = [:]
    let older = Task { await harness.model.refreshBranchScan(of: harness.project) }
    try await waitUntil { FileManager.default.fileExists(atPath: started.path) }
    #expect(
      FileManager.default.fileExists(atPath: started.path),
      "the older scan reads the reflog",
    )

    try FileManager.default.removeItem(at: slow)
    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "more"],
      in: feat.folder,
    )
    _ = try await harness.git.run(["push", "-q", "origin", "feat"], in: feat.folder)
    await harness.model.refreshBranchScan(of: harness.project)
    try Data().write(to: gate)
    await older.value

    #expect(harness.model.remoteState.upstreams[feat.id]?.tip == (try await harness.tip(of: feat)))
  }

  @Test func anOlderScanLandingLastLeavesTheNewerOnesMergeVerdict() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feat = try await harness.createWorktree(onBranch: "feat")
    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "work"],
      in: feat.folder,
    )
    let slow = harness.root.appendingPathComponent("cherry-slow")
    let started = harness.root.appendingPathComponent("cherry-started")
    let gate = harness.root.appendingPathComponent("cherry-gate")
    try Data().write(to: slow)
    try harness.wrapGit(
      in: """
        case "$*" in *"cherry refs/heads/main"*) [ -e '\(slow.path)' ] && /usr/bin/touch '\(started.path)' && \(harness.holdLine(until: gate)) ;; esac
        """
    )
    let older = Task { await harness.model.refreshBranchScan(of: harness.project) }
    try await waitUntil { FileManager.default.fileExists(atPath: started.path) }
    #expect(FileManager.default.fileExists(atPath: started.path), "the older scan reads cherry")

    try FileManager.default.removeItem(at: slow)
    _ = try await harness.git.run(
      ["merge", "-q", "--no-ff", "-m", "merge", "feat"],
      in: harness.project.folder,
    )
    await harness.model.refreshBranchScan(of: harness.project)
    #expect(harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"))
    try Data().write(to: gate)
    await older.value

    #expect(harness.model.mergeState(of: feat) == .merged(.ancestor, into: "main"))
  }

  @Test func gitsOwnProofStandsOverAMergedPullRequest() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, _) = harness.connectServices()
    try await harness.addOrigin()
    let feat = try await harness.createWorktree(onBranch: "feat")
    _ = try await harness.git.run(
      ["commit", "-q", "--allow-empty", "-m", "work"],
      in: feat.folder,
    )
    _ = try await harness.git.run(
      ["merge", "-q", "--no-ff", "-m", "merge", "feat"],
      in: harness.project.folder,
    )
    _ = try await harness.git.run(["push", "-q", "origin", "main"], in: harness.project.folder)
    try await harness.pushToGitHubOrigin(feat)
    host.answer(
      .success([
        .sample(
          number: 9,
          state: .merged,
          headBranch: "feat",
          headCommit: try await harness.tip(of: feat),
        )
      ])
    )

    await harness.model.refreshBranchScans()
    await harness.model.refreshServices(ofProject: harness.project.id)

    #expect(harness.model.mergeState(of: feat) == .merged(.ancestor, into: "origin/main"))
  }

  @Test func aMergedPullRequestNeverCallsTheTrunkMerged() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, _) = harness.connectServices()
    try await harness.addOrigin()
    let main = try #require(harness.worktree(onBranch: "main"))
    try await harness.pushToGitHubOrigin(main)
    host.answer(
      .success([
        .sample(
          number: 3,
          state: .merged,
          headBranch: "main",
          headCommit: try await harness.tip(of: main),
        )
      ])
    )

    await harness.model.refreshBranchScan(of: harness.project)
    await harness.model.refreshServices(ofProject: harness.project.id)

    #expect(
      harness.model.services(of: main).pullRequest?.number == 3,
      "its row may show the pull request",
    )
    #expect(harness.model.mergeState(of: main) == .unknown, "but the trunk is never merged")
  }
}
