import AppKit
import SwiftUI
import Testing

@testable import MultishellAppUI

@Suite @MainActor
struct TruncatedOrHiddenTextTests {
  private static let floor: Double = 40

  private static func inkedColumns(atWidth width: CGFloat) throws -> Int {
    let text = TruncatedOrHiddenText("All changes", floor: floor)
      .font(.system(size: 13))
      .foregroundStyle(Color(red: 1, green: 0, blue: 1))
      .truncationMode(.middle)
      .frame(width: width, alignment: .leading)
    let bitmap = try #require(
      OffscreenWindow.pixels(ofHosted: text, size: CGSize(width: width, height: 20))
    )
    return MagentaTheme.inkedColumns(in: bitmap).count
  }

  @Test func narrowerThanItsFloorItDrawsNothingRatherThanALetter() throws {
    #expect(try Self.inkedColumns(atWidth: 14) == 0)
  }

  @Test func aTextShorterThanItsFloorTakesOnlyItsOwnWidth() {
    let short = NSHostingController(rootView: TruncatedOrHiddenText("Sh", floor: Self.floor))
    let empty = NSHostingController(rootView: TruncatedOrHiddenText("", floor: Self.floor))
    let room = CGSize(width: 200, height: 20)

    #expect(short.sizeThatFits(in: room).width < Self.floor)
    #expect(empty.sizeThatFits(in: room).width == 0)
  }

  @Test func atItsFloorOrWiderItDrawsTheText() throws {
    let atFloor = try Self.inkedColumns(atWidth: Self.floor)
    let wide = try Self.inkedColumns(atWidth: 200)

    #expect(atFloor > 0)
    #expect(wide > atFloor)
  }
}
