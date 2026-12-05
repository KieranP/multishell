import Foundation
import MultishellCore

/// Taking a worktree's record out of git, and making sure first that the
/// directory at its path is still its checkout.
extension WorktreeGit {
  /// Takes out one record whose directory has already gone, a lock included.
  /// Only after the trash: with the directory there it would unlink it.
  func removeRecord(of worktree: Worktree, in project: Project) async throws {
    do {
      // One --force for a tree git cannot inspect, the second for a lock,
      // which stays on the record until this moment rather than being unlocked.
      _ = try await runner.run(
        ["worktree", "remove", "--force", "--force", worktree.folder.path],
        in: project.folder,
      )
    } catch let refusal {
      // With the project's `.git` gone, prune would take an enclosing repository's records.
      guard await listsWorktree(at: worktree.folder, in: project) != nil else {
        throw WorktreeRecordRemovalFailure(checkout: worktree.folder, underlying: refusal)
      }
      // A record git cannot match to the path; see Docs/design/worktrees/creating-and-removing.md.
      do {
        _ = try await runner.run(["worktree", "prune"], in: project.folder)
      } catch {
        throw WorktreeRecordRemovalFailure(checkout: worktree.folder, underlying: error)
      }
      // prune exits 0 whether or not this record was one it took, and the
      // caller deletes the branch on a success; see Docs/design/worktrees/creating-and-removing.md.
      guard await !isListed(worktree.folder, in: project) else {
        throw WorktreeRecordRemovalFailure(checkout: worktree.folder, underlying: refusal)
      }
    }
  }

  /// Whether the directory at the record's path is still that worktree's
  /// checkout. Throws where the project's own git cannot answer.
  func isCheckout(of worktree: Worktree, in project: Project) async throws -> Bool {
    let common = try await commonGitDirectory(project)
    // Another worktree moved onto the path names its own record, not this one's.
    let ownRecord = try await recordDirectory(whoseGitdirNames: worktree.folder, in: project)
    let namedRecord = await runOnDispatch { Self.recordDirectoryFromGitFile(in: worktree.folder) }
    guard let ownRecord, let namedRecord, Self.sameComparablePath(ownRecord, namedRecord) else {
      return false
    }
    guard
      let output = await runner.output(
        ["rev-parse", Self.absolutePathsFlag, "--show-toplevel", "--git-common-dir"],
        in: worktree.folder,
      )
    else {
      // git refusing the directory, over ownership or a timeout, proves nothing
      // about whose it is; the `.git` file git wrote there does.
      return true
    }
    let paths = Self.absolutePaths(in: output)
    // The top level too: a plain directory inside the main checkout answers
    // with the main repository's common directory.
    return await runOnDispatch {
      paths.count == 2 && Self.sameComparablePath(paths[0], worktree.folder)
        && Self.sameComparablePath(paths[1], common)
    }
  }

  /// A record whose path is now someone else's directory. That record alone
  /// goes, not every one prune would take; see worktrees/creating-and-removing.md.
  func removeStaleRecord(_ worktree: Worktree, in project: Project) async throws {
    // A `.git` there is another repository's, which prune would keep too.
    let taken = await runOnDispatch {
      FileManager.default.fileExists(atPath: worktree.folder.appendingPathComponent(".git").path)
    }
    guard !taken,
      let record = try await recordDirectory(whoseGitdirNames: worktree.folder, in: project)
    else {
      throw WorktreePathTaken(checkout: worktree.folder)
    }
    try await record.removeFromDisk()
    guard await !isListed(worktree.folder, in: project) else {
      throw WorktreePathTaken(checkout: worktree.folder)
    }
  }

  /// The directory under `<common>/worktrees` whose `gitdir` names `checkout`,
  /// absolute or, as `worktree.useRelativePaths` writes it, relative to itself.
  private func recordDirectory(
    whoseGitdirNames checkout: URL,
    in project: Project,
  ) async throws -> URL? {
    let records = WorktreeRecords.worktreesDirectory(in: try await commonGitDirectory(project))
    return await runOnDispatch {
      let entries =
        (try? FileManager.default.contentsOfDirectory(
          at: records,
          includingPropertiesForKeys: nil,
        )) ?? []
      return entries.first { record in
        guard
          let target = Self.directoryNamed(
            inFile: record.appendingPathComponent("gitdir"),
            relativeTo: record,
          )
        else { return false }
        return Self.sameComparablePath(target.deletingLastPathComponent(), checkout)
      }
    }
  }

  /// What removing `worktree` would take that nothing else keeps: an inner worktree or
  /// a populated submodule's work. `nil` where it holds neither; a throw where git failed.
  func workHeld(
    by worktree: Worktree,
    in project: Project,
  ) async throws
    -> WorktreeHoldsOtherWork.Work?
  {
    let outer = worktree.folder.resolvingSymlinksInPath()
    let inner = try await list(project).first { other in
      other.folder.resolvingSymlinksInPath().pathComponents(under: outer)?.isEmpty == false
    }
    if let inner { return .worktree(inner.folder) }
    return try await submodulesHoldWork(in: worktree.folder) ? .submodules : nil
  }

  /// `worktree remove` with no `--force`, which refuses a tree holding anything
  /// git would lose. Quiet: a path git does not list is simply refused.
  func removeUnchanged(_ checkout: URL, in project: Project) async {
    _ = try? await runner.run(["worktree", "remove", checkout.path], in: project.folder)
  }
}
