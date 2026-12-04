import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite
struct TextSearchHitRowTests {
  @Test func theIndentIsDropped() {
    let row = TextSearchHitRow(
      TextSearchHit(line: 3, text: "\t  let x = 1", matches: [7..<8]),
      in: "a.swift",
      isSelected: false,
    )

    #expect(row.text == "let x = 1")
    #expect(row.matches == [4..<5])
    #expect(!row.isCutAtStart)
  }

  @Test func theIndentIsDroppedFromALineWithNoMatchColoured() {
    let row = TextSearchHitRow(
      TextSearchHit(line: 3, text: "\t  let x = 1", matches: []),
      in: "a.swift",
      isSelected: false,
    )

    #expect(row.text == "let x = 1")
    #expect(!row.isCutAtStart)
  }

  @Test func aMatchFarIntoTheLineHasTheStartCutBeforeIt() {
    let text = String(repeating: "a", count: 40) + "marker"
    let row = TextSearchHitRow(
      TextSearchHit(line: 1, text: text, matches: [40..<46]),
      in: "a.txt",
      isSelected: false,
    )

    #expect(row.text == String(repeating: "a", count: 10) + "marker")
    #expect(row.matches == [10..<16])
    #expect(row.isCutAtStart)
  }

  @Test func runsMarkEachMatchBetweenTheTextAroundIt() {
    let row = TextSearchHitRow(
      TextSearchHit(line: 1, text: "a foo b foo", matches: [2..<5, 8..<11]),
      in: "a.txt",
      isSelected: false,
    )

    #expect(
      row.runs == [
        TextSearchHitRun(text: "a ", isMatch: false), TextSearchHitRun(text: "foo", isMatch: true),
        TextSearchHitRun(text: " b ", isMatch: false),
        TextSearchHitRun(text: "foo", isMatch: true),
      ]
    )
  }

  @Test func runsOfALineCutAtBothEndsAreWrappedInEllipses() {
    let text = String(repeating: "a", count: 40) + "marker" + String(repeating: "b", count: 1_000)
    let row = TextSearchHitRow(
      TextSearchHit(line: 1, text: text, matches: [40..<46]),
      in: "a.txt",
      isSelected: false,
    )

    #expect(row.runs.first == TextSearchHitRun(text: "…", isMatch: false))
    #expect(row.runs.last == TextSearchHitRun(text: "…", isMatch: false))
    #expect(row.runs.filter(\.isMatch).map(\.text) == ["marker"])
  }

  @Test func runsSkipAMatchOverlappingTheOneBefore() {
    let row = TextSearchHitRow(
      TextSearchHit(line: 1, text: "aaaa", matches: [0..<3, 1..<4]),
      in: "a.txt",
      isSelected: false,
    )

    #expect(
      row.runs == [
        TextSearchHitRun(text: "aaa", isMatch: true), TextSearchHitRun(text: "a", isMatch: false),
      ]
    )
  }
}
