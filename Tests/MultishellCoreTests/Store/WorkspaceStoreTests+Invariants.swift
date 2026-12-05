import Foundation
import TestScratch
import Testing

@testable import MultishellCore

/// Random sequences of the operations views can trigger. A failure prints the
/// seed and the step so it can be replayed.
extension WorkspaceStoreTests {
  @Test(arguments: [1, 2, 3, 5, 8, 13, 21, 34, 55, 89] as [UInt64])
  func anyOperationSequenceKeepsTheWorkspaceConsistent(seed: UInt64) throws {
    var rng = SeededGenerator(seed: seed)
    let store = WorkspaceStore()
    let projects = ["/repos/a", "/repos/b"].map { store.addProject(at: URL(fileURLWithPath: $0)) }
    var worktrees: [Worktree] = []
    for project in projects {
      for name in ["main", "feat", "spike"] {
        worktrees.append(
          Worktree(
            folder: project.folder.appendingPathComponent(name),
            projectID: project.id,
            head: name,
            branch: name,
          )
        )
      }
      store.replaceWorktrees(
        worktrees.filter { $0.projectID == project.id },
        forProject: project.id,
      )
    }

    for step in 0..<400 {
      let workspace = store.workspace
      let tabIDs =
        workspace.tabs.map(\.id) + workspace.fileTabs.map(\.id)
        + workspace.allChangesTabs.map(\.id)
      let anyTabID = tabIDs.randomElement(using: &rng)
      switch Int.random(in: 0..<22, using: &rng) {
      case 0, 1:
        if let worktree = worktrees.randomElement(using: &rng) {
          store.openTab(in: worktree.id)
        }

      case 2:
        if let tab = workspace.tabs.randomElement(using: &rng) { store.closeTab(tab.id) }

      case 3, 4:
        if let tab = workspace.tabs.randomElement(using: &rng) {
          store.splitFocusedPane(
            of: tab.id,
            axis: Bool.random(using: &rng) ? .horizontal : .vertical,
          )
        }

      case 5:
        if let session = workspace.sessions.randomElement(using: &rng) {
          store.closeSession(session.id)
        }

      case 6:
        if let session = workspace.sessions.randomElement(using: &rng) {
          store.focusSession(session.id)
        }

      case 7:
        let anchor = tabIDs.randomElement(using: &rng)
        if let anyTabID, let anchor {
          store.moveTab(anyTabID, Bool.random(using: &rng) ? .before : .after, anchor: anchor)
        }

      case 8:
        if let tab = workspace.tabs.randomElement(using: &rng) {
          store.setSplitWeights(
            [Double.random(in: 0.1...3, using: &rng), Double.random(in: 0.1...3, using: &rng)],
            at: [],
            ofTab: tab.id,
          )
        }

      case 9:
        // Naming a worktree, blanking a name, and naming one a refresh may
        // already have dropped.
        if let worktree = worktrees.randomElement(using: &rng) {
          store.setCustomName(
            ["Checkout flow", "  ", "", "Spike"].randomElement(using: &rng),
            forWorktree: worktree.id,
          )
        }

      case 10:
        if let tab = workspace.tabs.randomElement(using: &rng),
          let worktree = worktrees.randomElement(using: &rng)
        {
          store.moveTab(tab.id, toWorktree: worktree.id)
        }

      case 11:
        // The project settings forms, where whitespace opts out of a global. A blank
        // override must come back as an override, which the round-trip check proves.
        let project = projects.randomElement(using: &rng)!
        var settings = workspace.project(project.id)?.settings ?? ProjectSettings()
        let value = ["team/", "", "  ", "../trees"].randomElement(using: &rng)!
        switch Int.random(in: 0..<3, using: &rng) {
        case 0: settings.branchPrefix = Bool.random(using: &rng) ? value : nil
        case 1: settings.worktreeDirectory = Bool.random(using: &rng) ? value : nil
        default: settings.defaultBranch = Bool.random(using: &rng) ? value : nil
        }
        store.setSettings(settings, forProject: project.id)

      case 12:
        if let anyTabID, let group = workspace.tabGroups.randomElement(using: &rng) {
          store.moveTab(
            anyTabID,
            Bool.random(using: &rng) ? .before : .after,
            toNewGroupOf: group.id,
          )
        }

      case 13:
        if let anyTabID, let group = workspace.tabGroups.randomElement(using: &rng) {
          store.moveTab(anyTabID, toEndOf: group.id)
        }

      case 14:
        if let group = workspace.tabGroups.randomElement(using: &rng) { store.focusGroup(group.id) }

      case 15:
        // The divider between two groups, dragged; a count that does not
        // line up with the groups is refused.
        if let worktree = worktrees.randomElement(using: &rng) {
          store.setGroupWeights(
            (0..<Int.random(in: 1...3, using: &rng)).map { _ in
              Double.random(in: 0.1...3, using: &rng)
            },
            in: worktree.id,
          )
        }

      case 16:
        if let worktree = worktrees.randomElement(using: &rng) {
          store.openAllChangesTab(in: worktree.id)
        }

      case 17:
        if let worktree = worktrees.randomElement(using: &rng) {
          store.openFileTab(
            path: ["README.md", "src/a.swift", "lib/a.swift", "../out", ""].randomElement(
              using: &rng
            )!,
            in: worktree.id,
          )
        }

      case 18:
        if let anyTabID {
          Bool.random(using: &rng) ? store.closeTab(anyTabID) : store.activateTab(anyTabID)
        }

      case 19:
        if Bool.random(using: &rng) {
          store.setPortBlockStart([80, 3000, 65_520, 65_535].randomElement(using: &rng)!)
        } else {
          store.setPortBlockSize([0, 1, 10, 30_000].randomElement(using: &rng)!)
        }

      case 20:
        if let worktree = worktrees.randomElement(using: &rng) {
          store.setHidden(Bool.random(using: &rng), forWorktree: worktree.id)
        }

      default:
        let project = projects.randomElement(using: &rng)!
        let kept = worktrees.filter { $0.projectID == project.id && Bool.random(using: &rng) }
        store.replaceWorktrees(kept, forProject: project.id)
        store.selectWorktree(worktrees.randomElement(using: &rng)?.id)
      }
      WorkspaceInvariants.check(store.workspace, "seed \(seed) step \(step)")
    }

    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys]
    let data = try encoder.encode(store.workspace)
    var restored = try JSONDecoder().decode(Workspace.self, from: data)
    #expect(restored == store.workspace, "seed \(seed): the file does not say what the store did")
    restored.repair()
    #expect(restored == store.workspace, "seed \(seed): repair changed a consistent workspace")
  }
}
