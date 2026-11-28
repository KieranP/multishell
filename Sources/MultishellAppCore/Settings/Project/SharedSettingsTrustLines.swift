import MultishellCore

/// What the trust card heading a section says, naming only what that section takes
/// from `.multishell.json`.
public struct SharedSettingsTrustLines: Equatable, Sendable {
  public let trusted: String
  public let untrusted: String
  public let info: String

  /// `nil` for a section that takes nothing from the file and so has no card.
  public init?(section: SettingsSection) {
    let file = SharedProjectSettings.fileName
    switch section {
    case .hooksCreate:
      trusted = t("shared-settings.create-run")
      untrusted = t("shared-settings.create-ignored")
      info = t("shared-settings.create-info", file)

    case .hooksDelete:
      trusted = t("shared-settings.hooks-run")
      untrusted = t("shared-settings.delete-ignored")
      info = t("shared-settings.hooks-info", file)

    case .hooksEnvironment:
      trusted = t("shared-settings.hooks-run")
      untrusted = t("shared-settings.environment-ignored")
      info = t("shared-settings.hooks-info", file)

    case .actions:
      trusted = t("shared-settings.actions-run")
      untrusted = t("shared-settings.actions-ignored")
      info = t("shared-settings.actions-info", file)

    case .agentHooks, .agents, .agentSettings, .appearance, .general, .integrations,
      .notifications, .shortcutsEdit, .shortcutsFile, .shortcutsTerminal, .shortcutsView,
      .terminal, .worktrees, .worktreesExisting, .worktreesNew:
      return nil
    }
  }
}
