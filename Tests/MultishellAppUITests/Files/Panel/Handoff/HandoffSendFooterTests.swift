import AppKit
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite @MainActor
struct HandoffSendFooterTests {
  private static func footer(
    in harness: ModelHarness,
    fontSize: Double = 13,
  ) throws -> HandoffSendFooter {
    let worktree = harness.addPrimaryWorktree()
    harness.model.select(worktree)
    harness.model.setUIFontSize(fontSize)
    harness.store.openTab(in: worktree.id, title: "claude", agentID: AgentCatalogue.claudeID)
    harness.model.liveSessionIDs = Set(harness.model.workspace.sessions(in: worktree.id).map(\.id))
    let footer = harness.model.reviewFooter(of: worktree)
    let offersTheAgent = if case .ready = footer { true } else { false }
    try #require(offersTheAgent)
    return HandoffSendFooter(
      footer: footer,
      metrics: harness.model.metrics,
      theme: .multishellDark,
      pick: { _ in },
      send: { _ in },
    )
  }

  private static func fittingHeight(of view: some View, atWidth width: CGFloat) -> CGFloat {
    OffscreenHost.read(
      view,
      atWidth: width,
      windowSize: CGSize(width: width, height: 400),
    ) { $0.fittingSize.height }
  }

  private static func height(ofFooterAtWidth width: CGFloat) throws -> CGFloat {
    fittingHeight(of: try footer(in: ModelHarness()), atWidth: width)
  }

  private static func panelFooterHeight(fontSize: Double, width: CGFloat) -> CGFloat {
    let footer = PanelFooter(
      text: "4 worktrees · 4 terminals",
      palette: Theme.multishellDark.projectsPanel,
      metrics: UIMetrics(fontSize: fontSize, fontFamily: nil),
    )
    return fittingHeight(of: footer, atWidth: width)
  }

  @Test func atThePanelsNarrowestTheFooterStaysOneLineHigh() throws {
    let wide = try Self.height(ofFooterAtWidth: 480)
    let narrowest = try Self.height(ofFooterAtWidth: FilesPanelWidth.minimum)

    #expect(narrowest == wide)
  }

  @Test func atThePanelsNarrowestInTheLargestFontTheFooterPaintsNothingPastItsEdges() throws {
    let harness = ModelHarness()
    let footer = try Self.footer(in: harness, fontSize: Appearance.uiFontSizes.upperBound)
    let width = FilesPanelWidth.minimum
    let margin = 20.0
    let box = NSView(frame: NSRect(x: 0, y: 0, width: width + 2 * margin, height: 60))
    let window = OffscreenWindow.holding(box, deferred: false)
    let host = NSHostingView(rootView: footer.frame(width: width))
    host.frame = NSRect(x: margin, y: 0, width: width, height: 60)
    box.addSubview(host)
    box.layoutSubtreeIfNeeded()

    let bitmap = try #require(OffscreenWindow.pixels(of: box))
    let scale = Double(bitmap.pixelsWide) / box.bounds.width
    let paintedOutside = (0..<bitmap.pixelsHigh).filter { y in
      [margin - 2, margin + width + 2].contains { x in
        (bitmap.colorAt(x: Int(x * scale), y: y)?.alphaComponent ?? 0) > 0
      }
    }
    #expect(paintedOutside.isEmpty)
    withExtendedLifetime(window) {}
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
  func everyFooterStandsAsTallAsTheSidebars(fontSize: Double) throws {
    let harness = ModelHarness()
    let ready = try Self.footer(in: harness, fontSize: fontSize)
    let nobody = HandoffSendFooter(
      footer: .noRecipient("No agent in this worktree"),
      metrics: harness.model.metrics,
      theme: .multishellDark,
      pick: { _ in },
      send: { _ in },
    )
    let width = FilesPanelWidth.minimum

    let sidebars = Self.panelFooterHeight(fontSize: fontSize, width: width)

    #expect(Self.fittingHeight(of: ready, atWidth: width) == sidebars)
    #expect(Self.fittingHeight(of: nobody, atWidth: width) == sidebars)
  }
}
