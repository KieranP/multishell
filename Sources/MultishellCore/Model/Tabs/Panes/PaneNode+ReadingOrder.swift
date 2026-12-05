extension PaneNode {
  /// Top to bottom, then left to right, by each pane's top-left corner: the
  /// tree's own order puts a column's lower pane before the next column's top.
  public var sessionIDsInReadingOrder: [TerminalSession.ID] {
    var corners: [(id: TerminalSession.ID, x: Double, y: Double)] = []
    collectCorners(x: 0, y: 0, width: 1, height: 1, into: &corners)
    // Rounded: one column's thirds and another's halves sum differently in the last bits.
    let rounded = { (value: Double) in (value * 1_000_000).rounded() }
    return corners.sorted { (rounded($0.y), rounded($0.x)) < (rounded($1.y), rounded($1.x)) }
      .map(\.id)
  }

  private func collectCorners(
    x: Double,
    y: Double,
    width: Double,
    height: Double,
    into corners: inout [(id: TerminalSession.ID, x: Double, y: Double)],
  ) {
    switch self {
    case .terminal(let id):
      corners.append((id, x, y))

    case .split(let axis, let children, let weights):
      let total = weights.count == children.count ? weights.reduce(0, +) : 0
      var offset = 0.0
      for (index, child) in children.enumerated() {
        let share = total > 0 ? weights[index] / total : 1 / Double(children.count)
        if axis == .horizontal {
          child.collectCorners(
            x: x + offset * width,
            y: y,
            width: share * width,
            height: height,
            into: &corners,
          )
        } else {
          child.collectCorners(
            x: x,
            y: y + offset * height,
            width: width,
            height: share * height,
            into: &corners,
          )
        }
        offset += share
      }
    }
  }
}
