import AppKit
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite @MainActor
struct ReviewCommentCardTests {
  private static let retinaScale: CGFloat = 2

  private static let comment = ReviewComment(
    path: "Sources/App.swift",
    side: .onDisk,
    scope: .modified,
    lines: 120...145,
    quote: ["let a = 1"],
    text: "Guard it.",
  )

  private static func card(fontSize: Double) -> ReviewCommentCard {
    ReviewCommentCard(
      comment: comment,
      isSelected: false,
      theme: .multishellDark,
      metrics: UIMetrics(fontSize: fontSize, fontFamily: nil),
      edit: {},
      remove: {},
    )
  }

  private static func height(ofCardAtWidth width: CGFloat) -> CGFloat {
    OffscreenHost.read(
      card(fontSize: Appearance.uiFontSizes.upperBound),
      atWidth: width,
      windowSize: CGSize(width: width, height: 400),
    ) { $0.fittingSize.height }
  }

  private static func glyphRows(fontSize: Double) -> [ClosedRange<Int>] {
    let width: CGFloat = 400
    let bitmap = OffscreenHost.read(
      card(fontSize: fontSize),
      atWidth: width,
      windowSize: CGSize(width: width, height: 400),
    ) { host -> NSBitmapImageRep? in
      host.frame.size = host.fittingSize
      host.layoutSubtreeIfNeeded()
      return OffscreenWindow.pixels(of: host, atScale: Self.retinaScale)
    }
    guard let bitmap else { return [] }
    return CardGlyphInk(bitmap: bitmap, pointWidth: width).rowsOfEachGlyph
  }

  @Test func aCardInANarrowPaneTakesNoMoreThanThePanesWidth() {
    let width: CGFloat = 110
    let host = NSHostingController(rootView: Self.card(fontSize: 13))

    let size = host.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))

    #expect(size.width <= width)
  }

  @Test func inTheLargestFontANarrowCardKeepsItsHeaderOnOneLine() {
    #expect(Self.height(ofCardAtWidth: 240) <= Self.height(ofCardAtWidth: 600))
  }

  @Test(
    arguments: Array(
      stride(
        from: Appearance.uiFontSizes.lowerBound,
        through: Appearance.uiFontSizes.upperBound,
        by: 1,
      )
    )
  )
  func editAndDeleteGlyphsMeetAtTopAndFootToWithinAPixel(fontSize: Double) throws {
    let rows = Self.glyphRows(fontSize: fontSize)
    try #require(rows.count == 2)
    #expect(abs(rows[0].lowerBound - rows[1].lowerBound) <= 1)
    #expect(abs(rows[0].upperBound - rows[1].upperBound) <= 1)
  }
}
