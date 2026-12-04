import MultishellAppCore
import MultishellCore
import SwiftUI

/// A file on the Search page: a click collapses its lines or expands them.
struct SearchPageFileRow: View {
  let model: AppModel
  let worktreeID: Worktree.ID
  let row: TextSearchFileRow
  let theme: Theme

  var body: some View {
    let metrics = model.metrics
    Button(action: toggle) {
      HStack(spacing: UIMetrics.filesPanelFileRowSpacing) {
        DisclosureChevron(
          isExpanded: !row.isCollapsed,
          size: metrics.small,
          weight: .semibold,
          metrics: metrics,
        )
        .foregroundStyle(theme.filesPanel.textTertiary)
        .frame(width: UIMetrics.filesPanelChevronWidth)
        Image(systemName: FileIcon.file)
          .font(metrics.font(size: metrics.small))
          .foregroundStyle(theme.filesPanel.textTertiary)
          .frame(width: metrics.glyph)
          .accessibilityHidden(true)
        Text(row.name)
          .foregroundStyle(theme.filesPanel.text)
          .lineLimit(1)
          .layoutPriority(1)
        if let folder = row.folder {
          Text(folder)
            .font(metrics.font(size: metrics.caption))
            .foregroundStyle(theme.filesPanel.textTertiary)
            .lineLimit(1)
            .truncationMode(.head)
        }
        Spacer(minLength: 4)
        Text(row.matchCount, format: .number.grouping(.never))
          .font(metrics.font(size: metrics.badge).monospacedDigit())
          .foregroundStyle(theme.filesPanel.textSecondary)
      }
      .font(metrics.font(size: metrics.secondary))
      .padding(.leading, UIMetrics.filesPanelFileRowLeadingInset)
      .padding(.trailing, UIMetrics.sidebarRowSideInset)
      .frame(height: metrics.paneRowHeight)
      .contentShape(.rect)
    }
    .buttonStyle(.plain)
    .help(row.path)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(AccessibilityText.textSearchFile(row))
    .accessibilityAction(.default, toggle)
    .contextMenu {
      FileActions(model: model, worktreeID: worktreeID, path: row.path)
    }
  }

  private func toggle() {
    model.toggleTextSearchFile(row.path, in: worktreeID)
  }
}
