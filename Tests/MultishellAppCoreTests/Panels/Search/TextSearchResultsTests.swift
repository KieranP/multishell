import MultishellCore
import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite
struct TextSearchResultsTests {
  private static func file(_ path: String, lines: Int) -> TextSearchFileHits {
    TextSearchFileHits(
      path: path,
      hits: (1...lines).map { TextSearchHit(line: $0, text: "x", matches: [0..<1]) },
    )
  }

  @Test func aFileGitListsLateIsPutInPathOrder() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))

    _ = results.add([Self.file("b.txt", lines: 1), Self.file("d.txt", lines: 1)])
    _ = results.add([Self.file("a.txt", lines: 1), Self.file("c.txt", lines: 1)])

    #expect(results.files.map(\.path) == ["a.txt", "b.txt", "c.txt", "d.txt"])
  }

  @Test func theLimitCutsTheFileReachingItAndSaysItIsFull() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))

    let isFull = results.add([
      Self.file("a.txt", lines: TextSearchResults.matchLimit - 2), Self.file("b.txt", lines: 5),
      Self.file("c.txt", lines: 1),
    ])

    #expect(isFull)
    #expect(results.isCapped)
    #expect(results.matchCount == TextSearchResults.matchLimit)
    #expect(results.files.map(\.path) == ["a.txt", "b.txt"])
  }

  @Test func aFirstLineMatchingPastTheLimitIsKept() {
    var results = TextSearchResults(query: TextSearchQuery(text: "e"))
    let wide = TextSearchFileHits(
      path: "a.cjs",
      hits: [
        TextSearchHit(
          line: 1,
          text: "e",
          matches: Array(repeating: 0..<1, count: TextSearchResults.matchLimit + 1),
        )
      ],
    )

    let isFull = results.add([wide, Self.file("b.txt", lines: 1)])

    #expect(isFull)
    #expect(results.files.map(\.path) == ["a.cjs"])
    #expect(results.isCapped)
  }

  @Test func linesWithNoColouredMatchStillReachTheLimit() {
    var results = TextSearchResults(query: TextSearchQuery(text: "^", isRegularExpression: true))
    let uncoloured = TextSearchFileHits(
      path: "a.txt",
      hits: (1...(TextSearchResults.matchLimit + 1)).map { line in
        TextSearchHit(line: line, text: "x", matches: [])
      },
    )

    let isFull = results.add([uncoloured])

    #expect(isFull)
    #expect(results.matchCount == TextSearchResults.matchLimit)
  }

  @Test func aLineIsNeverSplitAtTheLimit() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))
    let wide = TextSearchFileHits(
      path: "b.txt",
      hits: [TextSearchHit(line: 1, text: "xxx", matches: [0..<1, 1..<2, 2..<3])],
    )

    _ = results.add([Self.file("a.txt", lines: TextSearchResults.matchLimit - 1), wide])

    #expect(results.isCapped)
    #expect(results.files.map(\.path) == ["a.txt"])
    #expect(results.matchCount == TextSearchResults.matchLimit - 1)
  }

  @Test func aListedFileIsFoundByItsPathOrAnyFolderAboveIt() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))
    _ = results.add([Self.file("built.txt", lines: 1), Self.file("built/deep/a.js", lines: 1)])

    #expect(results.listsFile(atOrUnder: "built.txt"))
    #expect(results.listsFile(atOrUnder: "built/deep/a.js"))
    #expect(results.listsFile(atOrUnder: "built"))
    #expect(results.listsFile(atOrUnder: "built/deep"))
    #expect(!results.listsFile(atOrUnder: "buil"))
    #expect(!results.listsFile(atOrUnder: "built/other"))
    #expect(!results.listsFile(atOrUnder: "zzz"))
  }

  @Test func aListedFileWhoseNameStartsWithACombiningMarkIsFoundByItsFolder() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))
    _ = results.add([Self.file("dir/\u{301}x.txt", lines: 1)])

    #expect(results.listsFile(atOrUnder: "dir"))
  }

  @Test func aFileSentInPiecesIsListedOnceWithAllItsLines() {
    var results = TextSearchResults(query: TextSearchQuery(text: "x"))
    let rest = TextSearchFileHits(
      path: "a.txt",
      hits: [TextSearchHit(line: 3, text: "x", matches: [0..<1])],
    )

    _ = results.add([Self.file("a.txt", lines: 2)])
    _ = results.add([rest, Self.file("b.txt", lines: 1)])

    #expect(results.files.map(\.path) == ["a.txt", "b.txt"])
    #expect(results.files.first?.hits.map(\.line) == [1, 2, 3])
    #expect(results.matchCount == 4)
  }
}
