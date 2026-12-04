/// A switcher row's title in one of the forms it gives way through, with the
/// typed letters' offsets moved to match.
public struct QuickSwitcherTitle: Equatable, Sendable {
  public let text: String
  public let matchedOffsets: Set<Int>
}
