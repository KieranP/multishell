import MultishellAppCore
import MultishellCore
import MultishellGitKit
import SwiftUI

/// One file or folder in the Files panel, at the sidebar's row metrics: a click opens
/// a folder, or the file in its tab or All changes, a right-click offers the actions.
struct FilesPanelRow: View {
  /// The indent of each level, as the prototype steps it.
  private static let levelIndent: Double = 12

  let model: AppModel
  let worktreeID: Worktree.ID
  let row: FileTreeRow
  /// The row's file is the tab in front, or at the top of the All changes tab in front.
  let isSelected: Bool
  /// Its file's comments waiting to be sent, none for a folder.
  let pendingComments: Int
  let theme: Theme

  private var nameColor: Color {
    switch row.emphasis {
    case .faint: theme.filesPanel.textTertiary
    case .quiet: theme.filesPanel.textSecondary
    case .strong: theme.filesPanel.text
    }
  }

  var body: some View {
    let metrics = model.metrics
    HStack(spacing: 5) {
      Button(action: activate) {
        HStack(spacing: UIMetrics.filesPanelFileRowSpacing) {
          chevron
          Image(
            systemName: FileIcon.symbol(for: row)
          )
          .font(metrics.font(size: metrics.small))
          .foregroundStyle(theme.filesPanel.textTertiary)
          .frame(width: metrics.glyph)
          .accessibilityHidden(true)
          Text(row.name)
            .foregroundStyle(nameColor)
            .lineLimit(1)
            .truncationMode(.middle)
          if let folder = row.parentFolder {
            Text(folder)
              .font(metrics.font(size: metrics.caption))
              .foregroundStyle(theme.filesPanel.textTertiary)
              .lineLimit(1)
              .truncationMode(.head)
          }
          if row.showsChangeDot {
            Circle()
              .fill(theme.color(for: .modified).opacity(0.8))
              .frame(width: 5, height: 5)
          }
          Spacer(minLength: 0)
        }
        .contentShape(.rect)
      }
      .buttonStyle(.plain)
      // Beside the counts, as the mockups of issue #42 set them.
      if pendingComments > 0 {
        ReviewCountBadge(count: pendingComments, theme: theme, metrics: metrics)
      }
      if let counts = row.lineCounts, !counts.isEmpty {
        FileLineCountsText(
          counts: counts,
          theme: theme,
          size: metrics.badge,
          showsZeroSides: false,
        )
      }
      // Last, so the letters line up down the list whatever the counts' widths.
      if let kind = row.changeKind {
        ChangeLetter(
          kind: kind,
          fill: theme.filesPanel.color(ChangeLetterFill.colorKey(onSelectedRow: isSelected)),
          theme: theme,
          metrics: metrics,
        )
      }
    }
    .font(metrics.font(size: metrics.secondary))
    .padding(
      .leading,
      UIMetrics.filesPanelFileRowLeadingInset + Double(row.depth) * Self.levelIndent,
    )
    .padding(.trailing, UIMetrics.sidebarRowSideInset)
    .frame(height: metrics.paneRowHeight)
    .rowSelection(theme.filesPanel, isSelected: isSelected)
    .help(row.path)
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(AccessibilityText.fileRow(row, pendingReviewComments: pendingComments))
    .selectableButtonTraits(isSelected: isSelected)
    .accessibilityAction(.default, activate)
    .contextMenu {
      FileActions(model: model, worktreeID: worktreeID, path: row.path)
    }
  }

  @ViewBuilder
  private var chevron: some View {
    if row.isFolder {
      DisclosureChevron(
        isExpanded: row.isExpanded,
        size: model.metrics.small,
        weight: .semibold,
        metrics: model.metrics,
      )
      .foregroundStyle(theme.filesPanel.textTertiary)
      .frame(width: UIMetrics.filesPanelChevronWidth)
    } else {
      Color.clear.frame(width: UIMetrics.filesPanelChevronWidth)
    }
  }

  private func activate() {
    if row.isFolder {
      model.toggleFolder(row, in: worktreeID)
    } else {
      Task { await model.activateFileRow(row.path, in: worktreeID) }
    }
  }
}
