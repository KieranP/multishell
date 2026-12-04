import Testing

@testable import MultishellAppCore

@Suite
struct TextSearchFileRowTests {
  @Test func aPathSplitsIntoItsNameAndFolderAtTheLastSlash() {
    let row = TextSearchFileRow(path: "src/views/a.txt", matchCount: 1, isCollapsed: false)

    #expect(row.name == "a.txt")
    #expect(row.folder == "src/views/")
  }

  @Test func aNameStartingWithACombiningMarkStillSplitsFromItsFolder() {
    let row = TextSearchFileRow(path: "src/\u{301}x.txt", matchCount: 1, isCollapsed: false)

    #expect(row.name == "\u{301}x.txt")
    #expect(row.folder == "src/")
  }
}
