import MultishellCore

extension SplitMath {
  /// What a double click on a divider gives its split, `nil` where the panes
  /// are already even and there is nothing to write.
  public static func equalShares(replacing weights: [Double]) -> [Double]? {
    guard weights.contains(where: { $0 != weights.first }) else { return nil }
    return LayoutWeight.equalShares(count: weights.count)
  }
}
