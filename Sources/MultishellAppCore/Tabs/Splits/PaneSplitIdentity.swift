import MultishellCore

/// Which pane split a divider drag is over: its axis and the panes it holds. A
/// pane closing can hand a split's view to another of as many children.
public struct PaneSplitIdentity: Hashable, Sendable {
  private let axis: SplitAxis
  private let panes: [TerminalSession.ID]

  public init(axis: SplitAxis, children: [PaneNode]) {
    self.axis = axis
    panes = children.flatMap(\.sessionIDs)
  }
}
