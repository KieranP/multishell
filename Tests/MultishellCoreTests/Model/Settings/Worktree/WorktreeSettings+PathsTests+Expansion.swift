import Foundation
import Testing

@testable import MultishellCore

extension WorktreeSettingsPathsTests {
  @Test func tildeExpandsToTheHomeDirectory() {
    let project = Project(folder: URL(fileURLWithPath: "/w/repo"))
    let home = FileManager.default.homeDirectoryForCurrentUser.path
    #expect(
      WorktreeSettings(worktreeDirectory: "~/trees").worktreeContainer(for: project).path
        == "\(home)/trees"
    )
    #expect(WorktreeSettings(worktreeDirectory: "~").worktreeContainer(for: project).path == home)
  }

  @Test func theProjectPlaceholderIsFilledInAnAbsoluteDirectoryToo() {
    let project = Project(folder: URL(fileURLWithPath: "/w/repo"))
    let settings = WorktreeSettings(worktreeDirectory: "/srv/trees/{project}")
    #expect(settings.worktreeContainer(for: project).path == "/srv/trees/repo")
  }

  @Test func aTildeInTheMiddleIsNotExpanded() {
    let project = Project(folder: URL(fileURLWithPath: "/w/repo"))
    let settings = WorktreeSettings(worktreeDirectory: "odd~name")
    #expect(settings.worktreeContainer(for: project).path == "/w/repo/odd~name")
  }
}
