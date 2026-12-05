import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite @MainActor
struct AppModelAgentChoiceTests {
  @Test func theProjectOverrideBeatsTheGlobalAndNoneMeansNoAgent() {
    let harness = Harness()
    harness.model.setPreferredAgent("claude")
    #expect(harness.model.effectiveAgentID(for: harness.main) == "claude")

    harness.model.setSettings(ProjectSettings(preferredAgentID: "codex"), for: harness.project)
    #expect(harness.model.effectiveAgentID(for: harness.main) == "codex")

    harness.model.setSettings(ProjectSettings(preferredAgentID: "none"), for: harness.project)
    #expect(harness.model.effectiveAgentID(for: harness.main) == nil)
    harness.model.select(harness.main)
    let tabs = harness.model.workspace.tabs(in: harness.main.id).count
    harness.model.presentedError = nil
    harness.model.newAgentTab()
    #expect(harness.model.workspace.tabs(in: harness.main.id).count == tabs)
    #expect(harness.model.presentedError?.title == "No agent chosen")
  }

  @Test func theCustomCommandFieldShowsOnlyForTheCustomAgent() {
    let harness = Harness()
    harness.model.setPreferredAgent(AgentCatalogue.customID)
    #expect(harness.model.usesCustomAgent)

    harness.model.setPreferredAgent("claude")
    #expect(!harness.model.usesCustomAgent)
  }

  @Test func aProjectRunningTheCustomCommandOffersNoFlagsOverride() {
    let harness = Harness()
    harness.model.setPreferredAgent(AgentCatalogue.customID)
    #expect(!harness.model.takesAgentFlags(in: harness.project))

    harness.model.setSettings(
      ProjectSettings(preferredAgentID: AgentCatalogue.claudeID),
      for: harness.project,
    )
    #expect(harness.model.takesAgentFlags(in: harness.project))

    harness.model.setPreferredAgent(AgentCatalogue.claudeID)
    harness.model.setSettings(
      ProjectSettings(preferredAgentID: AgentCatalogue.customID),
      for: harness.project,
    )
    #expect(!harness.model.takesAgentFlags(in: harness.project))
  }

  @Test func theGlobalAgentIsNoneUntilOneIsChosen() {
    let harness = Harness()
    #expect(harness.model.globalAgentID == AgentCatalogue.noneID)
    #expect(!harness.model.hasPreferredAgent)

    harness.model.setPreferredAgent("claude")

    #expect(harness.model.globalAgentID == "claude")
    #expect(harness.model.hasPreferredAgent)
  }

  @Test func aStoredNoneIsNoPreferredAgent() {
    let harness = Harness()
    harness.store.setPreferredAgent(AgentCatalogue.noneID)

    #expect(harness.model.globalAgentID == AgentCatalogue.noneID)
    #expect(!harness.model.hasPreferredAgent)
  }

  @Test func aStoredBlankIsNoPreferredAgentSoItsSwitchesGreyAsTheyCountOff() {
    let harness = Harness()
    harness.store.setPreferredAgent("")

    #expect(!harness.model.hasPreferredAgent)
    #expect(harness.model.preferredAgentNeededCaption(pickedFrom: .above) != nil)
  }

  @Test func aSwitchGreyedForWantOfAnAgentSaysWhereToPickOneInOneSentencePerPlace() {
    let harness = Harness()
    #expect(
      harness.model.preferredAgentNeededCaption(pickedFrom: .allProjects)
        == "Needs a preferred agent. Pick one in Agents > Agent settings."
    )
    #expect(
      harness.model.preferredAgentNeededCaption(pickedFrom: .above)
        == "Needs a preferred agent. Pick one above."
    )
    #expect(
      harness.model.agentNeededCaption(in: harness.project)
        == "Needs a preferred agent. Pick one on this project's Agents page."
    )

    harness.model.setPreferredAgent("claude")

    #expect(harness.model.preferredAgentNeededCaption(pickedFrom: .allProjects) == nil)
    #expect(harness.model.preferredAgentNeededCaption(pickedFrom: .above) == nil)
    #expect(harness.model.agentNeededCaption(in: harness.project) == nil)
  }

  @Test func aProjectHasAnAgentFromTheGlobalOrItsOwnUnlessItOptsOut() {
    let harness = Harness()
    #expect(!harness.model.hasAgent(in: harness.project))

    harness.model.setSettings(ProjectSettings(preferredAgentID: "codex"), for: harness.project)
    #expect(harness.model.hasAgent(in: harness.project))

    harness.model.setPreferredAgent("claude")
    harness.model.setSettings(ProjectSettings(preferredAgentID: "none"), for: harness.project)
    #expect(!harness.model.hasAgent(in: harness.project))
  }
}
