import AppKit
import SwiftUI
import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore
@testable import MultishellGitKit

@Suite @MainActor
struct FilesPanelRowTests {
  private static func row(_ kind: StatusChange.Kind?) -> FileTreeRow {
    FileTreeRow(
      path: "NOTES.txt",
      name: "NOTES.txt",
      parentFolder: nil,
      depth: 0,
      isFolder: false,
      isExpanded: false,
      holdsChange: false,
      changeKind: kind,
      lineCounts: kind == nil ? nil : FileLineCounts(insertions: 1, deletions: 0),
      isRepository: false,
      isIgnored: false,
      isOpenable: true,
    )
  }

  private static func letterPixels(_ kind: StatusChange.Kind?) throws -> Int {
    let harness = ModelHarness()
    let worktree = harness.addPrimaryWorktree()
    let view = FilesPanelRow(
      model: harness.model,
      worktreeID: worktree.id,
      row: row(kind),
      isSelected: false,
      pendingComments: 0,
      theme: try MagentaTheme.with([.filesPanel: [.fill]]),
    )
    let bitmap = try #require(
      OffscreenWindow.pixels(
        ofHosted: view,
        size: CGSize(width: 280, height: harness.model.metrics.paneRowHeight),
      )
    )
    return MagentaTheme.pixelCount(in: bitmap)
  }

  @Test func aChangedFilesRowCarriesALetterSquareAndAnUnchangedOneNone() throws {
    #expect(try Self.letterPixels(.added) > 0)
    #expect(try Self.letterPixels(nil) == 0)
  }

  @Test func everyBuiltInThemesFileInFrontStandsOffThePanelAsTheSidebarsSelectionDoes() {
    for theme in Theme.builtins {
      let panel = theme.interfaceRGB(.background, in: .filesPanel)
      let wash = theme.interfaceRGB(.selectionBackground, in: .filesPanel)
      let ratio = wash.composited(over: panel).contrast(with: panel)
      #expect(ratio >= ContrastFloor.faintestSelection, "\(theme.name): \(ratio)")
    }
  }

  @Test func everyBuiltInThemesLetterSquareStandsOffASelectedRowAsFarAsAnUnselectedOne() {
    for theme in Theme.builtins {
      let panel = theme.interfaceRGB(.background, in: .filesPanel)
      let selectedRow = theme.interfaceRGB(.selectionBackground, in: .filesPanel)
        .composited(over: panel)
      let ratios = [(false, panel), (true, selectedRow)].map { isSelected, row in
        let key = ChangeLetterFill.colorKey(onSelectedRow: isSelected)
        return theme.interfaceRGB(key, in: .filesPanel).composited(over: row).contrast(with: row)
      }
      #expect(ratios[1] >= ratios[0], "\(theme.name): \(ratios)")
    }
  }
}
