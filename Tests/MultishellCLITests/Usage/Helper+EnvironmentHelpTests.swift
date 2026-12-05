import Foundation
import Testing

@testable import MultishellCLI
@testable import MultishellCore
@testable import MultishellProcess

struct HelperEnvironmentHelpTests {
  @Test func theEnvironmentHelpNamesEveryVariableAPaneOrItsScriptsAreGiven() {
    var session = TerminalSession(
      worktreeID: "/w",
      workingDirectory: URL(fileURLWithPath: "/w"),
      title: "",
    )
    session.port = 3010
    session.tabID = UUID()
    let bundle = BundleDirectories(
      helper: URL(fileURLWithPath: "/A.app/Contents/Helpers"),
      app: URL(fileURLWithPath: "/A.app/Contents/MacOS"),
    )
    let given = SessionEnvironment.variables(
      for: session,
      socket: URL(fileURLWithPath: "/s"),
      bundle: bundle,
    )
    let named = Set(given.keys).subtracting(["PATH"])
      .union(WorktreePlaceholder.allCases.map(\.variable))
      .union([AgentCatalogue.taskVariable, ShellLaunch.userZdotdirVariable])
    let help = Helper.environmentHelp(style: TextStyle(isTerminal: false, environment: [:]))

    for variable in named {
      #expect(help.contains(variable), "\(variable) is not in help environment")
    }
  }

  @Test func theEnvironmentHelpSaysAnAgentsFlagsGetNoVariables() {
    let help = Helper.environmentHelp(style: TextStyle(isTerminal: false, environment: [:]))
      .replacingOccurrences(of: "\n", with: " ")
      .replacingOccurrences(of: #" +"#, with: " ", options: .regularExpression)

    #expect(!help.contains("an agent's flags get only the variables"))
    #expect(help.contains("An agent's flags get no variables"))
  }
}
