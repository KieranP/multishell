import MultishellCore

extension WorktreeCoordinator {
  /// Only an override taken as `<remote>/<branch>` names a remote other than origin,
  /// and with one slash its remote is the part before it.
  private static func mayNameASlashedRemote(_ override: String?, among refs: [BranchRef]) -> Bool {
    guard let name = override?.trimmedOrNil, name.count(where: { $0 == "/" }) > 1 else {
      return false
    }
    return DefaultBranch.resolve(from: refs, override: name)?.fullName == RefName.remote(name)
  }

  /// The default branch, every local branch and each last commit, in one
  /// process. `nil` is a failed read, not a repository with no branches.
  public func scanBranches(
    of project: Project,
    defaultBranchOverride override: String?,
  ) async
    -> BranchScan?
  {
    guard let refs = await git.branchRefs(project) else { return nil }
    var remoteNames: [String] = []
    if Self.mayNameASlashedRemote(override, among: refs) {
      // Read as none, the base's name would flip for one scan and count as a move.
      guard let names = await git.remoteNames(in: project.folder) else { return nil }
      remoteNames = names
    }
    return BranchScan(refs, defaultBranchOverride: override, remoteNames: remoteNames)
  }

  func deleteBranch(_ branch: String, in project: Project, force: Bool) async throws {
    do {
      try await git.deleteBranch(branch, in: project, force: force)
    } catch {
      let tip = await git.tip(ofBranch: branch, in: project)
      throw BranchDeletionFailure(branch: branch, tip: tip, underlying: error)
    }
  }

  /// `-D` only while the branch is at `tip`, what the refusal showed; moved since,
  /// it holds commits nobody was asked about, so `-d` judges it again.
  public func deleteBranch(
    _ branch: String,
    in project: Project,
    forcingAtTip tip: String?,
  )
    async throws
  {
    var isWhereItWas = false
    if let tip { isWhereItWas = await git.tip(ofBranch: branch, in: project) == tip }
    try await deleteBranch(branch, in: project, force: isWhereItWas)
  }
}
