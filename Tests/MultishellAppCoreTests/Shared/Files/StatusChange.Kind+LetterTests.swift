import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite
struct StatusChangeKindLetterTests {
  @Test func eachChangeIsLetteredAsGitStatusLettersIt() {
    #expect(StatusChange.Kind.added.letter == "A")
    #expect(StatusChange.Kind.deleted.letter == "D")
    #expect(StatusChange.Kind.modified.letter == "M")
  }
}
