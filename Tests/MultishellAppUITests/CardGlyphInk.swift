import AppKit

/// The glyphs in a review card's trailing padding, told from the card's
/// translucent fill by opacity, each as the pixel rows its ink spans, leading first.
struct CardGlyphInk {
  /// The card's trailing padding, inside which only the header's glyphs reach the edge.
  private static let cardPadding: CGFloat = 14
  /// Clear of the card's 1 pt outline and inside its 10 pt top padding.
  private static let borderClearance: CGFloat = 4
  private static let searchedWidth: CGFloat = 80
  private static let inkAlpha: CGFloat = 0.3
  /// Narrower than the 20 pt between two glyphs, wider than a gap inside one.
  private static let glyphGap: CGFloat = 3

  let bitmap: NSBitmapImageRep
  let pointWidth: CGFloat

  var rowsOfEachGlyph: [ClosedRange<Int>] {
    let scale = CGFloat(bitmap.pixelsWide) / pointWidth
    let trailing = Int((pointWidth - Self.cardPadding) * scale)
    let leading = Int((pointWidth - Self.cardPadding - Self.searchedWidth) * scale)
    let rows = Int(Self.borderClearance * scale)..<(bitmap.pixelsHigh / 2)
    let fillX = trailing + Int(Self.borderClearance * scale)
    guard let fill = bitmap.colorAt(x: fillX, y: bitmap.pixelsHigh / 2) else {
      return []
    }
    let gap = Int(Self.glyphGap * scale)
    var glyphs: [ClosedRange<Int>] = []
    var lastInkedX = Int.min
    for x in leading..<trailing {
      let inked = rows.filter { isInk(bitmap.colorAt(x: x, y: $0), against: fill) }
      guard let top = inked.min(), let bottom = inked.max() else { continue }
      if let current = glyphs.last, x - lastInkedX <= gap {
        glyphs[glyphs.count - 1] = min(current.lowerBound, top)...max(current.upperBound, bottom)
      } else {
        glyphs.append(top...bottom)
      }
      lastInkedX = x
    }
    return glyphs
  }

  private func isInk(_ color: NSColor?, against fill: NSColor) -> Bool {
    (color?.alphaComponent ?? 0) - fill.alphaComponent > Self.inkAlpha
  }
}
