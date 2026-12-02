import Foundation
import Testing

@testable import MultishellGitKit

@Suite
struct TextSearchOutputParserTests {
  private static let on = "\u{1B}[7m"
  private static let off = "\u{1B}[m"

  private static func record(_ path: String, _ line: Int, _ text: String) -> Data {
    Data("\(path)\0\(line)\0\(text)\n".utf8)
  }

  @Test func eachColouredRunIsAMatchInTheUncolouredText() {
    let (text, matches) = TextSearchOutputParser.lineText(
      Data("\(Self.on)foo\(Self.off) bar \(Self.on)foo\(Self.off)".utf8)
    )

    #expect(text == "foo bar foo")
    #expect(matches == [0..<3, 8..<11])
  }

  @Test func matchesAreCountedInUTF16UnitsPastAWideCharacter() {
    let (text, matches) = TextSearchOutputParser.lineText(
      Data("😀 \(Self.on)x\(Self.off)".utf8)
    )

    #expect(text == "😀 x")
    #expect(matches == [3..<4])
  }

  @Test func aCarriageReturnEndingTheLineIsDropped() {
    let (text, matches) = TextSearchOutputParser.lineText(
      Data("a \(Self.on)b\r\(Self.off)".utf8)
    )

    #expect(text == "a b")
    #expect(matches == [2..<3])
  }

  @Test func aWholeWordMatchInsideAWordOfNonASCIILettersIsDroppedWithItsLine() {
    var parser = TextSearchOutputParser(matchesWholeWord: true)

    _ = parser.feed(
      Self.record("a.txt", 1, "\(Self.on)caf\(Self.off)é au lait")
        + Self.record("a.txt", 2, "na\u{308}\(Self.on)ive\(Self.off) one")
        + Self.record("a.txt", 3, "\(Self.on)caf\(Self.off) alone")
    )

    #expect(parser.finish().flatMap(\.hits).map(\.line) == [3])
  }

  @Test func aWholeWordLineKeepsItsMatchesOutsideWords() {
    var parser = TextSearchOutputParser(matchesWholeWord: true)

    _ = parser.feed(
      Self.record(
        "a.txt",
        1,
        "\(Self.on)caf\(Self.off)é, \(Self.on)caf\(Self.off)_x, \(Self.on)caf\(Self.off).",
      )
    )

    #expect(parser.finish().first?.hits.first?.matches == [13..<16])
  }

  @Test func aMatchInsideAWordIsKeptWithoutWholeWord() {
    var parser = TextSearchOutputParser()

    _ = parser.feed(Self.record("a.txt", 1, "\(Self.on)caf\(Self.off)é"))

    #expect(parser.finish().first?.hits.first?.matches == [0..<3])
  }

  @Test func aFileIsHandedBackOnceTheNextFileStarts() {
    var parser = TextSearchOutputParser()
    let first = parser.feed(
      Self.record("a.txt", 1, "\(Self.on)x\(Self.off)")
        + Self.record("a.txt", 4, "\(Self.on)x\(Self.off)")
    )
    let second = parser.feed(Self.record("b.txt", 2, "\(Self.on)x\(Self.off)"))
    let last = parser.finish()

    #expect(first.isEmpty)
    #expect(second.map(\.path) == ["a.txt"])
    #expect(second.first?.hits.map(\.line) == [1, 4])
    #expect(last.map(\.path) == ["b.txt"])
  }

  @Test func aRecordSplitAcrossChunksParsesWhole() {
    let whole = Self.record("dir/a b.txt", 12, "say \(Self.on)hello\(Self.off)")
    var parser = TextSearchOutputParser()
    for byte in whole { _ = parser.feed(Data([byte])) }
    let files = parser.finish()

    #expect(files.map(\.path) == ["dir/a b.txt"])
    #expect(files.first?.hits.first?.line == 12)
    #expect(files.first?.hits.first?.text == "say hello")
    #expect(files.first?.hits.first?.matches == [4..<9])
  }

  @Test func aNameHoldingANewlineIsOneName() {
    var parser = TextSearchOutputParser()
    _ = parser.feed(Self.record("odd\nname.txt", 1, "\(Self.on)x\(Self.off)"))

    #expect(parser.finish().map(\.path) == ["odd\nname.txt"])
  }

  @Test func aRecordCutOffByAStopIsLeftOut() {
    var parser = TextSearchOutputParser()
    _ = parser.feed(Self.record("a.txt", 1, "\(Self.on)x\(Self.off)") + Data("b.txt\03\0par".utf8))

    #expect(parser.finish().map(\.path) == ["a.txt"])
  }

  @Test func aFileOfManyLinesIsHandedBackInPiecesBeforeItEnds() {
    var parser = TextSearchOutputParser()
    let lines = TextSearchOutputParser.hitsPerPiece + 1
    let records = (1...lines).map { Self.record("big.txt", $0, "\(Self.on)x\(Self.off)") }

    let pieces = parser.feed(records.reduce(Data(), +))
    let last = parser.finish()

    #expect(pieces.map(\.hits.count) == [TextSearchOutputParser.hitsPerPiece])
    #expect(last.map(\.path) == ["big.txt"])
    #expect(last.first?.hits.map(\.line) == [lines])
  }
}
