@testable import MultishellCLI
@testable import MultishellCore

/// Every word `multishell help` takes after it, bar the environment page.
enum HelpTopics {
  private static let reports = [
    Helper.stateName, AgentHookCatalogue.subcommand, Helper.commandStartedName,
    Helper.commandFinishedName, Helper.relayName, Helper.installHooksName, Helper.removeHooksName,
  ]
  static let commands = ControlCommand.allCases.map(\.rawValue) + reports
}
