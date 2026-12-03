import MultishellAppCore
import MultishellCore
import SwiftUI

/// A file tab's content: its bar over the file's rows or image, or a notice
/// where there are none to show.
struct FileTabView: View {
  let model: AppModel
  let tab: FileTab
  let theme: Theme

  var body: some View {
    let reading = model.fileTabReadings[tab.id]
    VStack(spacing: 0) {
      FileTabBar(model: model, tab: tab, reading: reading, theme: theme)
      switch reading?.content {
      case .text(let rows):
        textView(of: rows)
          .overlay(alignment: .topTrailing) {
            if model.findBarTargetIDs.contains(tab.id) {
              FindBar(model: model, targetID: tab.id, theme: theme)
            }
          }

      // One focus target for both, so a read turning one into the other keeps it.
      case .some(let content) where content.drawsNoRows:
        noRowsView(of: content)
          .background(FileTabFocusTarget(model: model, tabID: tab.id))

      case .some, nil:
        theme.fileTab.background
      }
    }
    .background(theme.fileTab.background)
  }

  @ViewBuilder
  private func noRowsView(of content: FileTabContent) -> some View {
    if case .image(let image) = content {
      FileTabImageView(model: model, image: image, theme: theme)
    } else {
      FileTabNotice(model: model, tab: tab, content: content, theme: theme)
    }
  }

  @ViewBuilder
  private func textView(of rows: FileTabRows) -> some View {
    let find = model.fileFindMatchesShown(of: tab.id)
    if let kind = model.renderedKind(of: tab) {
      RenderedPageRepresentable(
        model: model,
        tab: tab,
        source: RenderedPageSource(kind: kind, rows: rows, theme: theme, font: model.fileFont),
        find: find,
      )
    } else {
      rowsView(of: rows, find: find).id(model.fileFont)
    }
  }

  @ViewBuilder
  private func rowsView(of rows: FileTabRows, find: FindMatchesShown) -> some View {
    if let split = model.shownSplit(of: tab) {
      SplitDiffDocumentRepresentable(
        model: model,
        tabID: tab.id,
        path: tab.path,
        split: split,
        theme: theme,
        font: model.fileFont,
        find: find,
      )
    } else {
      DiffDocumentRepresentable(
        model: model,
        tabID: tab.id,
        path: tab.path,
        text: rows.displayText,
        theme: theme,
        font: model.fileFont,
        find: find,
      )
    }
  }
}
