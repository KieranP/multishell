import MultishellCore
import Testing

@testable import MultishellAppCore

@Suite
struct DiffDisplayTextUncutTextTests {
  @Test func aLineCutJustAfterAPrependCharacterComesBackWhole() {
    let line = String(repeating: "a", count: 9_999) + "\u{0600}xyz"
    let text = DiffDisplayText(
      [DiffLine(kind: .context, oldNumber: 1, newNumber: 1, text: line)],
      marksStaging: true,
    )

    #expect(text.uncutText(ofRow: 0) == line)
  }
}
