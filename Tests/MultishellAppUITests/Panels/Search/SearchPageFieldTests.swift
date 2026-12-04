import AppKit
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite @MainActor
struct SearchPageFieldTests {
  @Test func aFieldAskedForBeforeItAppearsTakesTheKeyboardFromTheViewHoldingIt() async throws {
    let harness = ModelHarness()
    let worktree = harness.addPrimaryWorktree()
    harness.model.textSearchFieldRequests.insert(worktree.id)

    let field = try searchField(harness, worktree)

    #expect(try await AppearingField.takesKeyboard(appearing: field, within: 100))
  }

  @Test func aFieldNobodyAskedForLeavesTheKeyboardWhereItIs() async throws {
    let harness = ModelHarness()
    let worktree = harness.addPrimaryWorktree()

    let field = try searchField(harness, worktree)

    #expect(try await !AppearingField.takesKeyboard(appearing: field, within: 30))
  }

  private func searchField(_ harness: ModelHarness, _ worktree: Worktree) throws -> SearchPageField
  {
    let theme = try FocusedFieldEditor.theme(.filesPanel, caretKey: .text)
    return SearchPageField(model: harness.model, worktreeID: worktree.id, theme: theme)
  }
}
