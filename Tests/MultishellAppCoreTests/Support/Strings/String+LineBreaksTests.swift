import Testing

@testable import MultishellAppCore

@Suite
struct StringLineBreaksTests {
  @Test func aBranchIsJoinedAtItsSlashesAndHyphensAndReadsTheSame() {
    let joined = "feature/sidebar-polish".unbrokenAtSlashesAndHyphens

    #expect(joined == "feature/\u{2060}sidebar-\u{2060}polish")
    #expect(joined.replacing("\u{2060}", with: "") == "feature/sidebar-polish")
  }

  @Test func aBranchWithNoSlashOrHyphenIsLeftAlone() {
    #expect("main".unbrokenAtSlashesAndHyphens == "main")
  }

  @Test func aJoinedNameIsTheOnlyWordListedAndItsBreaksCanBeAllowedAgain() {
    let title = "No terminals in " + "fix/login-v2".unbrokenAtSlashesAndHyphens

    #expect(title.unbrokenNames == ["fix/\u{2060}login-\u{2060}v2"])
    #expect(title.allowingBreaksInNames == "No terminals in fix/login-v2")
  }

  @Test func aPathInACaptionMayBreakAfterASlashAndNeverAfterAHyphen() {
    #expect(
      "Resolves to /a-b/c.".wrappingPathsAtSlashes
        == "Resolves to /\u{200B}a-\u{2060}b/\u{200B}c."
    )
  }

  @Test func aCaptionWithNoPathIsLeftAsItIs() {
    #expect(
      "Merges are measured against main.".wrappingPathsAtSlashes
        == "Merges are measured against main."
    )
  }
}
