import Testing

@testable import MultishellAppCore

@MainActor
struct PaintedFindMatchesTests {
  private let find = FindMatchesShown(text: "a", matches: [0..<1], selected: 0, selectionMoves: 1)

  @Test func aFindIsDrawnOnceUntilItOrTheTextChangesAndTheFirstDrawSaysSo() {
    let painted = PaintedFindMatches(resuming: nil)
    var draws: [(FindMatchesShown?, Bool)] = []

    let first = painted.paint(find, textChanged: false) { draws.append(($0, $1)) }
    let unchanged = painted.paint(find, textChanged: false) { draws.append(($0, $1)) }
    let reread = painted.paint(find, textChanged: true) { draws.append(($0, $1)) }

    #expect(first == find.shown)
    #expect(unchanged == nil)
    #expect(reread == find.shown)
    #expect(draws.map(\.0) == [nil, find])
    #expect(draws.map(\.1) == [true, false])
  }

  @Test func aViewRebuiltResumesFromWhatTheDroppedOneDrew() {
    let painted = PaintedFindMatches(resuming: find.shown)
    var previous: FindMatchesShown?

    _ = painted.paint(find, textChanged: true) { drawnBefore, _ in previous = drawnBefore }

    #expect(previous.map { find.movesSelection(from: $0) } == false)
  }
}
