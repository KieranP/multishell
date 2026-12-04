import Testing

@testable import MultishellCore

struct StringSlashSeparatedPartsTests {
  @Test func theLastSlashSplitsAPathWithTheSlashKeptBeforeTheLeaf() {
    #expect("src/app/main.swift".splitAtLastSlash == ("src/app/", "main.swift"))
    #expect("main.swift".splitAtLastSlash == ("", "main.swift"))
  }

  @Test func aLeafStartingWithACombiningMarkKeepsTheSlashOnTheFolderSide() {
    let (prefix, leaf) = "feature/\u{301}x".splitAtLastSlash
    #expect(prefix == "feature/")
    #expect(leaf == "\u{301}x")
  }
}
