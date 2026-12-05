import MultishellCore

extension AppModel {
  /// A scan soon where the project's effective default branch moved: the badges,
  /// ahead counts and Branch list all measure against it, and the round is a minute.
  func scanBranchesIfDefaultBranchChanged(of id: Project.ID, from previous: String?) {
    guard let project = workspace.project(id),
      effectiveSettings(for: project).defaultBranch != previous
    else { return }
    scheduleBranchScan(of: id)
  }
}
