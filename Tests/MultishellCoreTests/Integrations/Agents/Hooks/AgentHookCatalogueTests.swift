import Foundation
import Testing

@testable import MultishellCore

@Suite
struct AgentHookCatalogueTests {
  @Test func everyIntegrationIsAnAgentTheCatalogueKnows() {
    for integration in AgentHookCatalogue.integrations {
      #expect(AgentCatalogue.agent(integration.id) != nil, "\(integration.id) is not launchable")
      #expect(AgentHookCatalogue.integration(integration.id)?.name == integration.name)
    }
    #expect(AgentHookCatalogue.integration("nonesuch") == nil)
    #expect(
      AgentHookCatalogue.integrations.map(\.id) == [
        "claude", "codex", "gemini", "antigravity", "copilot", "opencode",
      ]
    )
  }

  @Test func claudesHooksGoInTheConfigDirectoryItsVariableNames() {
    let claude = AgentHookCatalogue.claude
    let configured = ["CLAUDE_CONFIG_DIR": "/Users/me/claude-work"]
    #expect(claude.file(in: configured).path == "/Users/me/claude-work/settings.json")
    #expect(claude.file(in: ["CLAUDE_CONFIG_DIR": ""]) == claude.file)
    #expect(claude.file(in: [:]) == claude.file)
    #expect(AgentHookCatalogue.codex.file(in: configured) == AgentHookCatalogue.codex.file)
  }

  @Test func geminisHooksGoUnderTheHomeItsVariableNames() {
    let gemini = AgentHookCatalogue.gemini
    let configured = ["GEMINI_CLI_HOME": "/Users/me/gemini-home"]
    #expect(gemini.file(in: configured).path == "/Users/me/gemini-home/.gemini/settings.json")
    #expect(gemini.file(in: ["GEMINI_CLI_HOME": ""]) == gemini.file)
    #expect(gemini.file(in: [:]) == gemini.file)
  }
}
