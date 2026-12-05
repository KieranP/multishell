import Foundation
import MultishellCore
import MultishellProcess

extension WorktreeGit {
  private static let refQueryAtoms = [
    "%(refname)", "%(objectname)", "%(upstream)", "%(upstream:track)", "%(symref)",
    "%(committerdate:unix)", "%(upstream:remotename)", "%(upstream:remoteref)",
    "%(push:remotename)",
  ]

  /// Every branch with its tip, upstream and date, in one process. `nil` is a
  /// failed read, not no branches.
  func branchRefs(_ project: Project) async -> [BranchRef]? {
    let query = [
      "for-each-ref", "--format=" + Self.refQueryAtoms.joined(separator: "%09"),
      "refs/heads", "refs/remotes",
    ]
    return await runner.output(query, in: project.folder).map(BranchRefParser.parse)
  }

  /// The names a new worktree can start from, symbolic refs such as
  /// `origin/HEAD` dropped. `nil` is a failed read.
  public func branchNames(_ project: Project) async -> (local: [String], remote: [String])? {
    guard let refs = await branchRefs(project)?.filter({ $0.symref == nil }) else {
      return nil
    }
    return (refs.filter(\.isLocal).map(\.shortName), refs.filter(\.isRemote).map(\.shortName))
  }

  /// HEAD's branch abbreviated as git can resolve it, `heads/main` beside a tag `main`.
  public func currentBranch(_ project: Project) async throws -> String {
    try await runner.run(["rev-parse", "--abbrev-ref", "HEAD"], in: project.folder)
      .trimmingCharacters(in: .whitespacesAndNewlines)
  }

  /// HEAD's branch as a full refname, `refs/heads/main`; `nil` only for the
  /// detached HEAD `-q`'s exit 1 says, and a throw where git failed.
  func headRef(_ project: Project) async throws -> String? {
    do {
      return try await runner.run(["symbolic-ref", "-q", "HEAD"], in: project.folder)
        .trimmingCharacters(in: .whitespacesAndNewlines)
    } catch let failure as ProcessFailure where failure.status == 1 && failure.stopReason == nil {
      return nil
    }
  }

  /// The local branch leaving no room for a new `branch`: the same name, or one git
  /// keeps as a folder of it or it of. `nil` where none does, or git cannot say.
  func branchBlocking(_ branch: String, in project: Project) async -> String? {
    // Loose ref files on a case-blind disk: `Taken` is the file `taken` already is.
    let common = try? await commonGitDirectory(project)
    let foldsCase = await runOnDispatch {
      let reftable = common?.appendingPathComponent("reftable", isDirectory: true)
      return (common ?? project.folder).isOnCaseBlindVolume
        && !(reftable.map { FileManager.default.fileExists(atPath: $0.path) } ?? false)
    }
    let spelling = { (name: String) in foldsCase ? name.caseFolded : name }
    let wanted = spelling(branch)
    return await branchNames(project)?.local.first { existing in
      let held = spelling(existing)
      return held == wanted || held.hasPrefix(wanted + "/") || wanted.hasPrefix(held + "/")
    }
  }

  /// Only `--verify --quiet`'s exit 1 says missing: a git that failed any other
  /// way says nothing, and the caller would `branch -D` on the answer.
  func lacksBranch(_ branch: String, in project: Project) async -> Bool {
    await runner.exitStatus(
      ["rev-parse", "--verify", "--quiet", RefName.local(branch)],
      in: project.folder,
    ) == 1
  }

  /// What the branch was made from, `origin/release`, as its first reflog entry
  /// says; `nil` where git keeps no reflog for it, and a throw where git failed.
  public func startPoint(ofBranch branch: String, in project: Project) async throws -> String? {
    let prefix = "branch: Created from "
    let output = try await runner.run(
      ["reflog", "show", "--format=%gs", RefName.local(branch), "--"],
      in: project.folder,
    )
    guard let creationEntry = output.gitLines.last,
      let madeFrom = creationEntry.removingPrefix(prefix)
    else { return nil }
    // The app names a remote branch by its full ref, which the reflog repeats.
    return madeFrom.removingPrefix("refs/remotes/") ?? madeFrom
  }

  /// Every commit the branch has pointed at, as its reflog keeps them; empty
  /// where git keeps none for it, and a throw where git failed.
  public func tipsHeld(byBranch branch: String, in project: Project) async throws -> Set<String> {
    let output = try await runner.run(
      ["reflog", "show", "--format=%H", RefName.local(branch), "--"],
      in: project.folder,
    )
    return Set(output.gitLines)
  }

  /// `nil` where the branch is gone or git failed.
  func tip(ofBranch branch: String, in project: Project) async -> String? {
    await runner.output(
      ["rev-parse", "--verify", "--quiet", RefName.local(branch)],
      in: project.folder,
    )?
    .trimmingCharacters(in: .whitespacesAndNewlines)
  }

  /// `-D`, a branch cut from another start point being unmerged into HEAD.
  /// Kept where a worktree still lists it, as a SIGKILL can leave the record.
  func deleteBranchIfUnlisted(_ branch: String, in project: Project) async {
    guard let listed = try? await list(project), !listed.contains(where: { $0.branch == branch })
    else { return }
    try? await deleteBranch(branch, in: project, force: true)
  }

  /// `git branch -d`, which refuses a branch with commits no other branch
  /// has; `force` is `-D`.
  func deleteBranch(_ branch: String, in project: Project, force: Bool) async throws {
    _ = try await runner.run(["branch", force ? "-D" : "-d", branch], in: project.folder)
  }
}
