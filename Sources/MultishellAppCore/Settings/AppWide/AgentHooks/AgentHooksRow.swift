import MultishellCore

/// One agent's line in Settings > Agents. Listed once it is on the PATH, and
/// while its hooks are installed, so leftovers can still be taken out.
public struct AgentHooksRow: Identifiable, Equatable, Sendable {
  public enum Action: Equatable, Sendable {
    case update
    case remove
    case add
  }

  public let id: String
  public let name: String
  /// The file the hooks go in, as the row names it.
  public let displayPath: String
  let isInstalled: Bool
  /// Installed by an older build and not what this one writes, so Add would
  /// write something else: offered as an update.
  let isStale: Bool
  /// What the Show button's popover holds: the file is JSON for every
  /// agent but OpenCode, which is given a plugin.
  public let contentsLabel: String
  public let info: String

  public var statusLabel: String {
    isInstalled ? t("agent-hooks.installed-in", displayPath) : t("agent-hooks.not-installed")
  }

  /// The row's buttons in fixed slots, an empty one `nil`, so every row's
  /// buttons sit in the same columns.
  public var actionSlots: [Action?] {
    guard isInstalled else { return [nil, .add] }
    return [isStale ? .update : nil, .remove]
  }

  static func rows(
    detection: AgentDetection,
    installed: Set<String>,
    environment: [String: String],
    stale: Set<String> = [],
  ) -> [Self] {
    AgentHookCatalogue.integrations.compactMap { integration in
      let isInstalled = installed.contains(integration.id)
      guard isInstalled || detection.isInstalled(integration.id) else { return nil }
      let displayPath = integration.displayPath(in: environment)
      return Self(
        id: integration.id,
        name: integration.name,
        displayPath: displayPath,
        isInstalled: isInstalled,
        isStale: isInstalled && stale.contains(integration.id),
        contentsLabel: integration.isPlugin
          ? t("agent-hooks.plugin") : t("agent-hooks.json"),
        info: info(for: integration, displayPath: displayPath),
      )
    }
  }

  private static func info(for integration: AgentHookIntegration, displayPath: String) -> String {
    var sentences = [
      integration.reportsWaiting
        ? t("agent-hooks.reports", integration.name)
        : t("agent-hooks.reports-no-waiting", integration.name)
    ]
    if integration.isOursAlone {
      sentences.append(t("agent-hooks.ours-alone", displayPath))
    } else {
      sentences.append(t("agent-hooks.shared", displayPath))
    }
    if let note = integration.trustNote { sentences.append(note) }
    return sentences.joined(separator: " ")
  }
}
