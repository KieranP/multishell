import MultishellAppCore
import SwiftUI

/// All Projects > Agents > Agent hooks: a row per agent found, each with its file shown
/// in a popover on request.
struct AgentHooksSection: View {
  let model: AppModel

  /// Which row's file is on show, at most one at a time.
  @State private var shownSnippetRowID: String?

  var body: some View {
    SettingsGroup(t("agents.hooks-section")) {
      ForEach(model.agentHooksRows) { row in
        // Not a labeled row, whose control side stops at a field's width: the
        // path takes all the room its buttons leave.
        HStack(spacing: UIMetrics.settingsRowSpacing) {
          InfoLabel(row.name, info: row.info)
            .fixedSize()
          HStack(spacing: UIMetrics.settingsControlSpacing) {
            Text(row.statusLabel)
              .foregroundStyle(.secondary)
              .lineLimit(1)
              .truncationMode(.head)
              .frame(maxWidth: .infinity, alignment: .trailing)
            ForEach(Array(row.actionSlots.enumerated()), id: \.offset) { _, action in
              if let action {
                actionButton(action, for: row)
              } else {
                EmptyGlyphSlot()
              }
            }
            // A popover, not the page: shown inline it added 166 pt a row.
            SettingsSymbolButton(
              symbol: "doc.text.magnifyingglass",
              help: t("agents.show-help", row.contentsLabel),
              holdsGlyphSlot: true,
            ) { shownSnippetRowID = row.id }
            .popover(isPresented: snippetPresented(for: row), arrowEdge: .bottom) {
              AgentHooksSnippetPopover(model: model, row: row)
            }
          }
        }
      }
    }
  }

  private func actionButton(_ action: AgentHooksRow.Action, for row: AgentHooksRow) -> some View {
    switch action {
    case .update:
      SettingsSymbolButton(
        symbol: "arrow.up.circle",
        help: t("agents.update-help", row.displayPath),
        holdsGlyphSlot: true,
      ) { model.installAgentHooks(row.id) }

    case .remove:
      SettingsSymbolButton(
        symbol: "minus.circle",
        help: t("agents.remove-help", row.displayPath),
        holdsGlyphSlot: true,
      ) { model.removeAgentHooks(row.id) }

    case .add:
      SettingsSymbolButton(
        symbol: "plus.circle",
        help: t("agents.add-help", row.displayPath),
        holdsGlyphSlot: true,
      ) { model.installAgentHooks(row.id) }
    }
  }

  private func snippetPresented(for row: AgentHooksRow) -> Binding<Bool> {
    Binding(
      get: { shownSnippetRowID == row.id },
      set: { if !$0, shownSnippetRowID == row.id { shownSnippetRowID = nil } },
    )
  }
}
