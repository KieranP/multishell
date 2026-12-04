import MultishellAppCore
import MultishellCore
import SwiftUI

/// A matching line on the Search page, its matches marked as find marks them in
/// a file tab; a click opens the file at the line.
struct SearchPageHitRow: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let row: TextSearchHitRow
  /// Sets the number column's width, so every row's text starts in line.
  let widestLineNumber: Int
  let theme: Theme

  var body: some View {
    let metrics = model.metrics
    Button(action: open) {
      HStack(spacing: 8) {
        ZStack(alignment: .trailing) {
          Text(widestLineNumber, format: .number.grouping(.never)).hidden()
          Text(row.id.line, format: .number.grouping(.never))
        }
        .font(.system(size: metrics.badge, design: .monospaced))
        .foregroundStyle(theme.filesPanel.textTertiary)
        Text(markedText)
          .font(.system(size: metrics.caption, design: .monospaced))
          .foregroundStyle(row.isSelected ? theme.filesPanel.text : theme.filesPanel.textSecondary)
          .lineLimit(1)
        Spacer(minLength: 0)
      }
      .padding(.leading, 10)
      .padding(.trailing, UIMetrics.sidebarRowSideInset)
      .frame(height: metrics.paneRowHeight - 2)
      .contentShape(.rect)
    }
    .buttonStyle(.plain)
    .rowSelection(theme.filesPanel, isSelected: row.isSelected)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(AccessibilityText.textSearchHit(row))
    .selectableButtonTraits(isSelected: row.isSelected)
    .accessibilityAction(.default, open)
  }

  private var markedText: AttributedString {
    row.runs.reduce(into: AttributedString()) { marked, run in
      var piece = AttributedString(run.text)
      if run.isMatch {
        piece.backgroundColor = Color(nsColor: theme.findMatchTint)
        piece.foregroundColor = theme.filesPanel.text
      }
      marked += piece
    }
  }

  private func open() {
    Task { await model.openTextSearchHit(row.id, in: worktreeID) }
  }
}
