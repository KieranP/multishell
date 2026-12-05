import Foundation
import MultishellCore
import MultishellProcess

extension AppModel {
  /// The agents Settings > Agents offers hooks for: the ones this machine
  /// has, and any whose hooks are still installed.
  public var agentHooksRows: [AgentHooksRow] {
    AgentHooksRow.rows(
      detection: agentDetection,
      installed: installedAgentHooks,
      environment: hookFileEnvironment,
      stale: staleAgentHooks,
    )
  }

  /// Settings > Agents' line for the tool: where it is, or that it is not.
  public var commandLineToolStatusText: String {
    isCommandLineToolInstalled ? t("agents.helper-installed") : t("agents.not-installed")
  }

  /// Where an agent's file is looked for: the login shell's environment, or
  /// until it answers the app's, which a Dock launch leaves without the user's.
  private var hookFileEnvironment: [String: String] {
    loginEnvironment?.variables ?? ProcessInfo.processInfo.environment
  }

  /// Whose hooks and whether the command-line tool are installed. Seven files,
  /// read here on the main actor: the settings rows ask after writing one.
  public func refreshInstallState() {
    recordInstallState(IntegrationInstallState.read(environment: hookFileEnvironment))
  }

  func recordInstallState(_ state: IntegrationInstallState) {
    setIfChanged(\.installedAgentHooks, state.installedHooks)
    setIfChanged(\.staleAgentHooks, state.staleHooks)
    setIfChanged(\.isCommandLineToolInstalled, state.isCommandLineToolInstalled)
  }

  /// The file as it would be written, for the row that shows it.
  public func agentHooksSnippet(_ id: String) -> String {
    AgentHookCatalogue.integration(id)?.snippet() ?? ""
  }

  public func installAgentHooks(_ id: String) {
    guard let integration = AgentHookCatalogue.integration(id) else { return }
    changeInstallState { try integration.install(into: hookFile(of: integration)) }
  }

  public func removeAgentHooks(_ id: String) {
    guard let integration = AgentHookCatalogue.integration(id) else { return }
    changeInstallState { try integration.remove(from: hookFile(of: integration)) }
  }

  /// Tested here rather than through an install, which a broken lookup would
  /// write to the account's own file.
  func hookFile(of integration: AgentHookIntegration) -> URL {
    integration.file(in: hookFileEnvironment)
  }

  public func installCommandLineTool() {
    changeInstallState { try platform.installCommandLineTool() }
  }

  private func changeInstallState(_ change: () throws -> Void) {
    presentingFailure(change)
    refreshInstallState()
  }
}
