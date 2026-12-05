import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite
struct PaneSplitIdentityTests {
  private let first = TerminalSession.ID()
  private let second = TerminalSession.ID()
  private let third = TerminalSession.ID()

  @Test func theSplitLeftWhenAPaneClosesIsAnotherSplit() {
    let inner = PaneNode.split(
      axis: .horizontal,
      children: [.terminal(second), .terminal(third)],
      weights: [1, 1],
    )

    let root = PaneNode.split(
      axis: .horizontal,
      children: [.terminal(first), inner],
      weights: [1, 1],
    )

    guard case .split(let axis, let children, _) = root.removing(first) else {
      Issue.record("closing one of three panes left no split")
      return
    }
    let before = PaneSplitIdentity(axis: .horizontal, children: [.terminal(first), inner])
    #expect(before != PaneSplitIdentity(axis: axis, children: children))
  }

  @Test func theSamePanesAcrossTheOtherAxisAreAnotherSplit() {
    let children: [PaneNode] = [.terminal(first), .terminal(second)]

    #expect(
      PaneSplitIdentity(axis: .horizontal, children: children)
        != PaneSplitIdentity(axis: .vertical, children: children)
    )
  }
}
