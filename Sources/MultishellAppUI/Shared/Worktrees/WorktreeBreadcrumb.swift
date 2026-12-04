import MultishellCore
import SwiftUI

/// Project › worktree, which the detail header and a board card both lead
/// with. No stack of its own: the parts take the caller's spacing and priorities.
struct WorktreeBreadcrumb: View {
  /// The header keeps both names whole and gives way at the path after them;
  /// a card is smaller and cuts the worktree's name as the sidebar does.
  enum Style { case header, card }

  /// What the header's names take the room at, ahead of all else in it.
  static let headerNamePriority: Double = 1

  let projectName: String
  let worktreeName: String
  /// A name the user gave, which the sidebar cuts at its tail, not at a `/`.
  let hasCustomName: Bool
  let style: Style
  let theme: Theme
  let metrics: UIMetrics

  var body: some View {
    let section: InterfaceSection = style == .header ? .header : .agentsCard
    let palette = AreaPalette(theme, section)
    Text(projectName)
      .font(projectFont)
      .foregroundStyle(style == .header ? palette.text : palette.textSecondary)
      .lineLimit(1)
      .layoutPriority(namePriority)
    Image(systemName: "chevron.right")
      .font(.system(size: chevronSize, weight: .bold))
      .foregroundStyle(palette.textTertiary)
      .accessibilityHidden(true)
    worktreeNameText(section: section, palette: palette)
      .layoutPriority(namePriority)
  }

  private var projectFont: Font {
    switch style {
    case .header: metrics.font(size: metrics.bodySize, weight: .semibold)
    case .card: metrics.font(size: metrics.badge)
    }
  }

  private var chevronSize: Double {
    switch style {
    case .header: metrics.small
    case .card: metrics.cardBreadcrumbChevronSize
    }
  }

  private var worktreeFont: Font {
    switch style {
    case .header: .system(size: metrics.monospaced, weight: .medium, design: .monospaced)
    case .card: .system(size: metrics.badge, design: .monospaced)
    }
  }

  private var namePriority: Double { style == .header ? Self.headerNamePriority : 0 }

  @ViewBuilder
  private func worktreeNameText(section: InterfaceSection, palette: AreaPalette) -> some View {
    if hasCustomName {
      Text(worktreeName)
        .font(worktreeFont)
        .foregroundStyle(theme.color(.highlight, in: section))
        .lineLimit(1)
        .truncationMode(.tail)
    } else {
      BranchNameText(
        name: worktreeName,
        font: worktreeFont,
        color: theme.color(.highlight, in: section),
        prefixColor: palette.textTertiary,
      )
    }
  }
}
