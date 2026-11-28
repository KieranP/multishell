import AppKit
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI

@Suite @MainActor
struct NameKeepingTextTests {
  private static let width: CGFloat = 404
  private static let font = Font.system(size: 18, weight: .semibold)

  private static func size(of view: some View) -> CGSize {
    NSHostingController(rootView: view.font(font))
      .sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))
  }

  @Test func aNameThatFitsALineMovesWholeToTheNextRatherThanBreaking() {
    let branch = "feature/sidebar-polish"
    let joined = "No uncommitted changes in " + branch.unbrokenAtSlashesAndHyphens

    #expect(Self.size(of: NameKeepingText(joined)) == Self.size(of: Text(joined)))
    #expect(
      Self.size(of: Text(joined)) != Self.size(of: Text("No uncommitted changes in " + branch))
    )
  }

  @Test func aNameWiderThanALineBreaksAtItsHyphensRatherThanMidWord() {
    let branch = "kp/refactor-long-branch-name-that-might-truncate-in-the-sidebar"
    let joined = "No terminals in " + branch.unbrokenAtSlashesAndHyphens

    #expect(
      Self.size(of: NameKeepingText(joined)) == Self.size(of: Text("No terminals in " + branch))
    )
  }
}
