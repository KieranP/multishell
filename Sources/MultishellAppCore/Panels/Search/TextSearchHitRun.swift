/// A stretch of a Search page row's text, marked where git matched it.
public struct TextSearchHitRun: Equatable, Sendable {
  public let text: String
  public let isMatch: Bool
}
