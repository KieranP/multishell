/// A Search page row's identity, which the list scrolls to.
public enum TextSearchRowID: Hashable, Sendable {
  case file(String)
  case hit(TextSearchHitID)
}
