import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellProcess

@Suite @MainActor
struct AppModelIntegrationsTests {
  @Test func claudesHooksAreLookedForWhereTheLoginShellsConfigDirectoryVariableSays() throws {
    let harness = Harness()
    let config = try Scratch.directory("claude-config")
    defer { Scratch.remove(config) }
    let file = config.appendingPathComponent("settings.json")
    harness.model.loginEnvironment = LoginShellEnvironment(
      variables: ["CLAUDE_CONFIG_DIR": config.path],
      source: .loginShell(URL(fileURLWithPath: "/bin/zsh")),
    )
    #expect(harness.model.hookFile(of: AgentHookCatalogue.claude) == file)

    try AgentHookCatalogue.claude.install(into: file)
    harness.model.refreshInstallState()
    #expect(harness.model.installedAgentHooks.contains("claude"))

    try FileManager.default.removeItem(at: file)
    harness.model.refreshInstallState()
    #expect(!harness.model.installedAgentHooks.contains("claude"))
  }

  @Test func installingTheCommandLineToolAsksThePlatformAndRaisesNothing() {
    let harness = Harness()
    let alertBefore = harness.model.presentedError?.id

    harness.model.installCommandLineTool()

    #expect(harness.platform.installedCommandLineTool)
    #expect(harness.model.presentedError?.id == alertBefore)
  }

  @Test func theToolsLineSaysWhereItIsOrThatItIsNot() {
    let harness = Harness()
    harness.model.isCommandLineToolInstalled = false
    #expect(harness.model.commandLineToolStatusText == "Not installed")

    harness.model.isCommandLineToolInstalled = true

    #expect(harness.model.commandLineToolStatusText == "Installed in /usr/local/bin")
  }
}
