import MultishellCore
import Testing

@testable import MultishellGitKit

@Suite
struct TextSearchHitTests {
  @Test func aLongLineIsCutAroundItsFirstMatchKeepingItsCount() {
    let line =
      String(repeating: "a", count: 5_000) + "marker" + String(repeating: "b", count: 5_000)
    let hit = TextSearchHit(
      line: 1,
      text: line + "marker",
      matches: [5_000..<5_006, 10_006..<10_012],
    )

    #expect(hit.text.utf16.count == TextSearchHit.shownLimit)
    #expect(hit.matches == [TextSearchHit.leadBeforeMatch..<(TextSearchHit.leadBeforeMatch + 6)])
    #expect(hit.matchCount == 2)
    #expect(hit.isCutAtStart)
    #expect(hit.isCutAtEnd)
    #expect(hit.textOffset == 5_000 - TextSearchHit.leadBeforeMatch)
  }

  @Test func aLineGitListsWithNoColouredMatchCountsAsOneMatch() {
    let hit = TextSearchHit(line: 1, text: "import x", matches: [])

    #expect(hit.matchCount == 1)
  }

  @Test func aMatchRunningPastTheCutIsClampedToIt() {
    let line = String(repeating: "a", count: 3_000)
    let hit = TextSearchHit(line: 1, text: line, matches: [50..<2_500])

    #expect(hit.matches == [50..<TextSearchHit.shownLimit])
  }

  @Test func aCutNeverSplitsASurrogatePair() {
    let line = String(repeating: "😀", count: 1_000) + "ab"
    let hit = TextSearchHit(line: 1, text: line, matches: [2_001..<2_002])

    #expect(hit.text.unicodeScalars.allSatisfy { ["😀", "a", "b"].contains($0) })
    #expect(hit.text.hasSuffix("ab"))
    #expect(
      hit.matches.map(hit.text.utf16Slice) == ["b"]
    )
  }

  @Test func aCutEndingInsideASurrogatePairStopsBeforeItNotPastTheLimit() {
    let line = String(repeating: "a", count: TextSearchHit.shownLimit - 1) + "😀" + "tail"
    let hit = TextSearchHit(line: 1, text: line, matches: [0..<1])

    #expect(hit.text.utf16.count == TextSearchHit.shownLimit - 1)
    #expect(hit.isCutAtEnd)
  }
}
