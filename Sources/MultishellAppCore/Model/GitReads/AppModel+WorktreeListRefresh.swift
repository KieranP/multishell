import Foundation
import MultishellCore
import MultishellGitKit

extension AppModel {
  /// A watcher tick, the round or a return to the front: the worktree list where git's
  /// records changed, else the shared settings file. `nil` is every project.
  func refreshProjectsIfChanged(withGitDirectoryChanges changed: Set<Project.ID>? = nil) async {
    for project in workspace.projects {
      // A change names a watched folder, and only a known git directory is
      // watched; asking git here spawned it on every save for a broken project.
      let common: URL?
      if let changed {
        guard changed.contains(project.id), let known = commonGitDirectories[project.id]
        else { continue }
        common = known
      } else {
        common = await commonGitDirectory(of: project)
      }
      if let common, let known = worktreeRecords[project.id],
        await runOnDispatch({ WorktreeRecords.read(in: common) }) == known
      {
        await refreshSharedSettingsIfChanged(project)
        continue
      }
      await refreshWorktrees(of: project)
    }
  }

  /// Refresh chosen by the user. A failure already shown for this project is
  /// shown again: the click asked for an answer.
  public func refreshWorktreesOnRequest(of project: Project) async {
    missingProjects.remove(project.id)
    await refreshWorktrees(of: project)
    await rearmWatcher(evenIfUnchanged: true)
    await refreshBadges(ofProject: project.id)
  }

  func refreshWorktrees(of project: Project) async {
    guard let coordinator else { return }
    let serial = worktreeListReads.begin()
    let folder = project.folder
    guard await runOnDispatch({ FileManager.default.fileExists(atPath: folder.path) }) else {
      if workspace.project(project.id) != nil { missingProjects.insert(project.id) }
      // Back again, its records would read as unchanged and leave it dimmed.
      worktreeRecords[project.id] = nil
      return
    }
    // Read before the list so a change landing in between is caught by the
    // next tick rather than lost.
    var records: WorktreeRecords?
    if let common = await commonGitDirectory(of: project) {
      records = await runOnDispatch { WorktreeRecords.read(in: common) }
    }
    let sharedSerial = sharedSettingsReads.begin()
    let shared = await runOnDispatch { SharedSettingsReading.read(from: project) }
    do {
      let discovered = try await coordinator.git.list(project)
      guard forgetCacheUnlessListed(project.id) else { return }
      // Landing over a newer list would discard a worktree it lists, tabs and shells too.
      guard worktreeListReads.lands(serial, for: project.id) else { return }
      let branchesBefore = Dictionary(
        keepingFirst: workspace.worktrees(of: project.id).map { ($0.id, $0.branch) }
      )
      forgetWorktrees(
        store.replaceWorktrees(
          discovered,
          forProject: project.id,
          keeping: worktreeOperations.removalsOutlivingTheirRecord,
        )
      )
      readReviewFilesOfNewWorktrees()
      let checkedOutElsewhere = workspace.worktrees(of: project.id).filter { worktree in
        branchesBefore[worktree.id].map { $0 != worktree.branch } ?? false
      }
      forgetBranchServices(of: Set(checkedOutElsewhere.map(\.id)))
      worktreeRecords[project.id] = records
      let wasMissing = missingProjects.remove(project.id) != nil
      if sharedSettingsReads.lands(sharedSerial, for: project.id) {
        applySharedSettingsReading(shared, for: project)
      }
      // A worktree removed outside the app loses its tabs and sessions here,
      // and without this the host keeps their surfaces and the shells run on.
      reconcileSessions(takingFocus: false)
      // A folder that was away when last armed was skipped by the watcher.
      await rearmWatcher(evenIfUnchanged: wasMissing)
    } catch {
      // Nothing to dim for a project removed meanwhile.
      guard forgetCacheUnlessListed(project.id),
        !worktreeListReads.isOvertaken(serial, for: project.id)
      else { return }
      // Every tick and every return to the front refreshes a project git
      // cannot read, so the alert goes up once; the row stays dimmed.
      if missingProjects.insert(project.id).inserted { present(error) }
    }
  }

  /// Whether the project is still listed. One removed while git ran has its list
  /// ignored by the store, and its cached directory dropped here as well.
  private func forgetCacheUnlessListed(_ id: Project.ID) -> Bool {
    guard workspace.project(id) == nil else { return true }
    commonGitDirectories[id] = nil
    return false
  }

  func refreshWorktrees(ofProjects ids: some Sequence<Project.ID>) async {
    for id in ids {
      if let project = workspace.project(id) { await refreshWorktrees(of: project) }
    }
  }
}
