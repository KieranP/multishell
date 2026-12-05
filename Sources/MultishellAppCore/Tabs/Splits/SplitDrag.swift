/// One divider drag over a split: the weights it began from, and the weights
/// it shows until it ends and hands them to the model.
public struct SplitDrag<Split: Hashable & Sendable>: Equatable, Sendable {
  private var startSplit: Split?
  private var startWeights: [Double]?
  /// Handed to the model once, at the end: each frame written through
  /// re-rendered every reader and re-armed autosave.
  private var shownWeights: [Double]?

  public init() {}

  /// A drag whose divider went with its split never ends, so another split shows its own.
  public func shown(over weights: [Double], of split: Split) -> [Double] {
    startSplit == split ? shownWeights ?? weights : weights
  }

  /// Measured from the weights the drag began on, unless a pane came or went
  /// since, or another split took the view over: either way, those weights fit no longer.
  public mutating func move(
    dividerAfter index: Int,
    by translation: Double,
    over weights: [Double],
    of split: Split,
    available: Double,
    minimumPane: Double,
  ) {
    if startSplit != split || startWeights?.count != weights.count {
      startSplit = split
      startWeights = weights
      shownWeights = nil
    }
    let start = startWeights ?? weights
    let updated = SplitMath.transferring(
      translation,
      acrossDividerAfter: index,
      in: start,
      available: available,
      minimumPane: minimumPane,
    )
    if updated != (shownWeights ?? start) { shownWeights = updated }
  }

  /// The model's weights changed under the drag, so they are what shows.
  public mutating func forgetShownWeights() { shownWeights = nil }

  /// The weights to hand the model, `nil` where the drag changed nothing.
  public mutating func end(over weights: [Double]) -> [Double]? {
    defer { self = Self() }
    guard let shownWeights, shownWeights != weights else { return nil }
    return shownWeights
  }
}
