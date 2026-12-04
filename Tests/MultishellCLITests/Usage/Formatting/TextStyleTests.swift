import Testing

@testable import MultishellCLI

struct TextStyleTests {
  @Test func boldOnlyOnATerminalThatHasNotAskedForPlainText() {
    #expect(TextStyle(isTerminal: true, environment: [:]).isBold)
    #expect(!TextStyle(isTerminal: false, environment: [:]).isBold)
    #expect(!TextStyle(isTerminal: true, environment: ["NO_COLOR": "1"]).isBold)
    #expect(!TextStyle(isTerminal: true, environment: ["TERM": "dumb"]).isBold)
    #expect(TextStyle(isTerminal: true, environment: ["NO_COLOR": ""]).isBold)
  }
}
