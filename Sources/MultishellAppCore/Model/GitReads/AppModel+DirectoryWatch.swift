import Foundation
import MultishellCore
import MultishellGitKit

extension AppModel {
  /// Every project's git directory, every worktree's and the themes folder,
  /// armed again wherever a list changes them, so a saved theme draws at once.
  func rearmWatcher(evenIfUnchanged: Bool = false) async {
    watcherRearms += 1
    let rearm = watcherRearms
    // A re-arm begun after this one makes it arm nothing; forgetting what is
    // armed makes that later one arm its list, even one with no project.
    if evenIfUnchanged { armedDirectories = nil }
    var directories = [themesDirectory]
    for project in workspace.projects {
      if let common = await commonGitDirectory(of: project) { directories.append(common) }
      directories += workspace.worktrees(of: project.id).map(\.folder)
    }
    guard evenIfUnchanged || directories != armedDirectories else { return }
    let worktrees = workspace.worktrees.map { (id: $0.id, path: $0.folder) }
    let isOnLocalVolume = isOnLocalVolume
    let themesDirectory = themesDirectory
    let onNetworkVolumes = await runOnDispatch {
      // Made here, as the watcher skips a folder not there yet and re-arms
      // only when the list changes, which a new folder does not.
      try? FileManager.default.createDirectory(
        at: themesDirectory,
        withIntermediateDirectories: true,
      )
      return Set(worktrees.filter { !isOnLocalVolume($0.path) }.map(\.id))
    }
    // A later re-arm read a newer list; arming this one would undo it.
    guard rearm == watcherRearms else { return }
    armedDirectories = directories
    worktreesOnNetworkVolumes = onNetworkVolumes
    await watcher.watch(directories)
  }

  func commonGitDirectory(of project: Project) async -> URL? {
    if let cached = commonGitDirectories[project.id] { return cached }
    guard let coordinator, let common = try? await coordinator.git.commonGitDirectory(project)
    else {
      return nil
    }
    if workspace.project(project.id) != nil { commonGitDirectories[project.id] = common }
    return common
  }
}
