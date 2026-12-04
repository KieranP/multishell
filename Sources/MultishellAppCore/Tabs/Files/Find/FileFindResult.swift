import Foundation
import MultishellCore

/// A file tab's search: every match of the find text in its rows, and the one
/// selected. The spikes searched 11,250 lines in 2 to 4 ms.
struct FileFindResult: Equatable, Sendable {
  /// In UTF-16 units of the rows' text, top to bottom.
  private(set) var matches: [Range<Int>]
  /// The first match is selected as the text is set, as a text editor does.
  private(set) var selected: Int?
  /// Counts each step and new search, the only things that move the view's
  /// selection: a re-read can shift `selected` by matches found above it.
  private(set) var selectionMoves = 0
  /// Searched in a split's right side, which a tab hidden through a layout
  /// switch carries its selection from once read again.
  var isSearchedInSplit = false

  var matchCount: FindMatchCount {
    FindMatchCount(position: selected.map { $0 + 1 }, total: matches.count)
  }

  /// Case-insensitive and literal, as the terminal's search is. A search
  /// keeping the selection holds to the match nearest the one selected before.
  static func searching(
    _ text: String,
    in layout: SearchedLayout,
    after previous: Self?,
    keepingSelection: Bool,
  ) -> Self {
    var result = found(text, in: layout, keepingSelectionOf: keepingSelection ? previous : nil)
    result.selectionMoves = (previous?.selectionMoves ?? 0) + (keepingSelection ? 0 : 1)
    return result
  }

  /// A new search on a tab whose text is not yet back, its rows or its page's: no
  /// matches, but the move counted, so the text that comes selects and scrolls.
  static func awaitingText(after previous: Self?) -> Self {
    var result = Self(matches: [], selected: nil)
    result.selectionMoves = (previous?.selectionMoves ?? 0) + 1
    return result
  }

  private static func found(
    _ text: String,
    in layout: SearchedLayout,
    keepingSelectionOf previous: Self?,
  ) -> Self {
    guard !text.isEmpty else { return Self(matches: [], selected: nil) }
    let matches = CaseInsensitiveMatches.ranges(of: text, in: layout.string)
      .filter(layout.isWithinOneFile)
    guard !matches.isEmpty else { return Self(matches: [], selected: nil) }
    guard let previous, let old = previous.selected, previous.matches.indices.contains(old) else {
      return Self(matches: matches, selected: 0)
    }
    let oldStart = previous.matches[old].lowerBound
    let nearest = matches.indices.min { first, second in
      abs(matches[first].lowerBound - oldStart) < abs(matches[second].lowerBound - oldStart)
    }
    return Self(matches: matches, selected: nearest)
  }

  /// The selected match carried onto another layout of the same rows, its
  /// offset meaning nothing there; `nil` selected where its line's text differs.
  func carried(from old: SearchedLayout, to new: SearchedLayout) -> Self {
    var carried = self
    let match = selected.flatMap { matches.indices.contains($0) ? matches[$0] : nil }
    let moved = match.flatMap { new.rangeOnSameLine($0, from: old) }
    carried.matches = moved.map { [$0] } ?? []
    carried.selected = moved == nil ? nil : 0
    return carried
  }

  /// The match in `row` starting at `offset`, else the row's first: a project search's,
  /// counted as a move, as the rows may have come after the find was set.
  mutating func select(startingAt offset: Int, orFirstIn row: Range<Int>) {
    let exact = row.contains(offset) ? matches.firstIndex { $0.lowerBound == offset } : nil
    guard let index = exact ?? matches.firstIndex(where: { row.contains($0.lowerBound) }) else {
      return
    }
    selected = index
    selectionMoves += 1
  }

  /// Wraps at either end.
  mutating func step(_ direction: CycleDirection) {
    guard !matches.isEmpty else { return }
    selectionMoves += 1
    guard let selected else {
      self.selected = direction == .next ? 0 : matches.count - 1
      return
    }
    let step = direction == .next ? 1 : matches.count - 1
    self.selected = (selected + step) % matches.count
  }
}
