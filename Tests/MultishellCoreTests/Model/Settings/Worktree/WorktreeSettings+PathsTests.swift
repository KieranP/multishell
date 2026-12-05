import Foundation
import Testing

@testable import MultishellCore

@Suite
struct WorktreeSettingsPathsTests {
  private let project = Project(folder: URL(fileURLWithPath: "/Users/dev/Work/multishell"))

  @Test func theDefaultContainerIsASiblingNamedAfterTheProject() {
    #expect(
      WorktreeSettings().worktreeContainer(for: project).path
        == "/Users/dev/Work/multishell-worktrees"
    )
  }

  @Test func anAbsoluteContainerIgnoresTheRepositoryPath() {
    let settings = WorktreeSettings(worktreeDirectory: "/tmp/trees")
    #expect(settings.worktreeContainer(for: project).path == "/tmp/trees")
  }

  @Test func aRelativeContainerResolvesAgainstTheRepository() {
    let settings = WorktreeSettings(worktreeDirectory: ".worktrees")
    #expect(
      settings.worktreeContainer(for: project).path == "/Users/dev/Work/multishell/.worktrees"
    )
  }

  @Test func aBlankContainerMeansTheDefaultNotTheRepository() {
    // An override cleared to nothing, or the global field emptied, would
    // otherwise put worktrees inside the main checkout as untracked files.
    for text in ["", " ", "\t"] {
      let settings = WorktreeSettings(worktreeDirectory: text)
      #expect(
        settings.worktreeContainer(for: project).path == "/Users/dev/Work/multishell-worktrees",
        "\(text.debugDescription)",
      )
    }
    let overridden = ProjectSettings(worktreeDirectory: " ").effectiveWorktreeSettings(
      defaults: WorktreeSettings(worktreeDirectory: "/global/trees")
    )
    #expect(
      overridden.worktreeContainer(for: project).path == "/Users/dev/Work/multishell-worktrees"
    )
  }

  @Test func slashesInBranchNamesBecomeOneDirectory() {
    let checkout = WorktreeSettings().worktreePath(forBranch: "feat/tabs", in: project)
    #expect(checkout.path == "/Users/dev/Work/multishell-worktrees/feat-tabs")
  }

  @Test func aSlashBeforeACombiningMarkStillBecomesADash() {
    let checkout = WorktreeSettings().worktreePath(forBranch: "feature/\u{0301}x", in: project)
    #expect(checkout.lastPathComponent == "feature-\u{0301}x")
  }

  @Test func noBranchNameCanPutAWorktreeOutsideTheContainer() {
    // git rejects most of these as branch names, but the path is computed
    // and shown, and its parent created, before git is asked.
    let container = WorktreeSettings().worktreeContainer(for: project).path
    for name in ["..", ".", "", " ", "../..", "/", "//", "a/../../b", "...", "./x", "-"] {
      let checkout = WorktreeSettings().worktreePath(forBranch: name, in: project)
        .standardizedFileURL
        .path
      #expect(checkout.hasPrefix(container + "/"), "\(name) -> \(checkout)")
      #expect(checkout.count > container.count + 1, "\(name) must name something")
    }
  }
}
