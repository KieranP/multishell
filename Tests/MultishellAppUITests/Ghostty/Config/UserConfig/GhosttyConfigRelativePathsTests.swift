import Foundation
import Testing

@testable import MultishellAppUI

@Suite
struct GhosttyConfigRelativePathsTests {
  private let directory = URL(fileURLWithPath: "/config", isDirectory: true)

  @Test func aPathOnALineEndingInAStrayCarriageReturnIsReadWithoutIt() {
    let rendered = GhosttyConfigRelativePaths.resolved(
      in: "bell-audio-path = ding.aiff\r\r\n",
      from: directory,
    )
    #expect(rendered == "bell-audio-path = \"/config/ding.aiff\"\n")
  }

  @Test func aPathEndingInANoBreakSpaceKeepsItAsGhosttyDoes() {
    let rendered = GhosttyConfigRelativePaths.resolved(
      in: "bell-audio-path = ding.aiff\u{00A0}",
      from: directory,
    )
    #expect(rendered == "bell-audio-path = \"/config/ding.aiff\u{00A0}\"")
  }
}
