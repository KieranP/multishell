import MultishellAppCore
import MultishellCore
import MultishellGitKit
import SwiftUI

/// One pane's card, read in the sidebar's order; see Docs/design/appearance/window-chrome.md.
/// No output on it: a pane's text is read under the engine's renderer lock.
struct AgentBoardCardView: View {
  let model: AppModel
  let card: AgentBoardCard
  /// Ticks with the board, so the time in the corner stays true without
  /// every card keeping a timer.
  let now: Date
  let theme: Theme
  let metrics: UIMetrics

  @State private var isHovered = false

  var body: some View {
    VStack(alignment: .leading, spacing: 5) {
      locationLine
      titleLine
      if let message = card.message {
        AgentBoardCardMessage(text: message, theme: theme, metrics: metrics)
      }
    }
    .padding(.horizontal, 9)
    .padding(.vertical, 8)
    .frame(maxWidth: .infinity, alignment: .leading)
    .background(
      theme.agentsCard.background,
      in: RoundedRectangle(cornerRadius: UIMetrics.cardCornerRadius),
    )
    .overlay {
      RoundedRectangle(cornerRadius: UIMetrics.cardCornerRadius)
        .strokeBorder(
          isHovered
            ? theme.color(for: card.state.shownState, on: theme.agentsCard)
            : theme.agentsCard.border,
          lineWidth: isHovered ? 1.5 : 1,
        )
    }
    .contentShape(.rect)
    .onHover { isHovered = $0 }
    .onTapGesture { model.show(card) }
    .contextMenu { AgentBoardCardActions(model: model, card: card) }
    .accessibilityElement(children: .ignore)
    .accessibilityLabel(AccessibilityText.card(card, at: now))
    .accessibilityAddTraits(.isButton)
  }

  /// The tab's name, with how long this pane has been in its column on the
  /// same right-hand rail the line above ends on.
  private var titleLine: some View {
    HStack(spacing: 4) {
      if let position = card.position {
        PanePositionBadge(number: position.number, metrics: metrics, palette: theme.agentsCard)
      }
      Text(card.title)
        .font(metrics.font(size: metrics.secondary))
        .foregroundStyle(theme.agentsCard.text)
        .lineLimit(1)
      Spacer(minLength: 6)
      if !card.workers.isEmpty {
        WorkerChip(
          workers: card.workers,
          theme: theme,
          palette: theme.agentsCard,
          metrics: metrics,
        )
      }
      if let elapsed = card.elapsed(at: now) {
        ElapsedLabel(text: elapsed, color: theme.agentsCard.textTertiary, metrics: metrics)
      }
    }
  }

  /// Where the pane is, with git's verdict on the same line's right edge, so
  /// the card has one right-hand rail. The name gives way first.
  private var locationLine: some View {
    HStack(spacing: 4) {
      if let dotState = card.dotState {
        StateDot(
          state: dotState,
          theme: theme,
          palette: theme.agentsCard,
          diameter: UIMetrics.inlineStateDotDiameter,
        )
      }
      PaneGlyph(
        agentID: card.occupant.agentID,
        unmarkedSymbol: TerminalTabGlyph(paneIsAction: card.isAction).symbol,
        state: nil,
        ringFill: theme.agentsCard.background,
        plainTint: theme.agentsCard.textSecondary,
        theme: theme,
        palette: theme.agentsCard,
        size: metrics.cardPaneGlyphSize,
      )
      WorktreeBreadcrumb(
        projectName: card.projectName,
        worktreeName: card.worktreeName,
        hasCustomName: card.hasCustomName,
        style: .card,
        theme: theme,
        metrics: metrics,
      )
      if let status = WorktreeStatus.badged(card.status) {
        Spacer(minLength: 6)
        GitStatusBadge(
          status: status,
          theme: theme,
          metrics: metrics,
          tint: theme.agentsCard.textTertiary,
        )
      }
    }
    .font(metrics.font(size: metrics.badge))
  }
}
