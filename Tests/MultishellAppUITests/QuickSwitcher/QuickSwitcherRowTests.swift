import AppKit
import Foundation
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite @MainActor
struct QuickSwitcherRowTests {
  private static let now = Date()
  private static let metrics = UIMetrics(fontSize: 13, fontFamily: nil)
  private static let width: CGFloat = 520

  private static func row(branch: String, theme: Theme) -> QuickSwitcherRow {
    let item = QuickSwitcherItem(
      target: .project("demo"),
      kind: .agent(id: AgentCatalogue.claudeID),
      title: QuickSwitcherItem.path(["demo", branch, "Claude Code"]),
      location: "Shell",
      branchSpan: QuickSwitcherItem.branchSpan(of: branch, after: "demo"),
      state: .attention,
      since: now.addingTimeInterval(-21),
    )
    return QuickSwitcherRow(
      item: item,
      isSelected: false,
      now: now,
      theme: theme,
      metrics: metrics,
      choose: {},
      point: {},
    )
  }

  private static func stateColumns(branch: String) throws -> Int {
    let theme = try MagentaTheme.with([.states: [.waiting]])
    let bitmap = try #require(
      OffscreenWindow.pixels(
        ofHosted: row(branch: branch, theme: theme),
        size: CGSize(width: width, height: metrics.rowHeight),
      )
    )
    let half = bitmap.pixelsWide / 2
    return MagentaTheme.inkedColumns(in: bitmap).count { $0 >= half }
  }

  @Test func aLongPathTruncatesItsTitleAndKeepsTheStateWhole() throws {
    let short = try Self.stateColumns(branch: "main")
    let long = try Self.stateColumns(
      branch: "refactor-long-branch-name-that-might-truncate-in-the-sidebar"
    )
    let prefixed = try Self.stateColumns(
      branch: "feature/refactor-long-branch-name-that-might-truncate-in-the-sidebar"
    )

    #expect(short > 0)
    #expect(long == short)
    #expect(prefixed == short)
  }
}
