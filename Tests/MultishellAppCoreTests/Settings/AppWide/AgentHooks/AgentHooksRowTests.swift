import Foundation
import MultishellCore
import Testing

@testable import MultishellAppCore

@Suite
struct AgentHooksRowTests {
  private func detection(_ ids: [String]) -> AgentDetection {
    AgentDetection(
      found: Dictionary(uniqueKeysWithValues: ids.map { ($0, URL(fileURLWithPath: "/bin/\($0)")) })
    )
  }

  /// An agent this machine has gets a row, and so does one whose hooks are
  /// still installed after it has gone: those have to be removable.
  @Test func rowsAreForTheAgentsHereAndTheHooksLeftBehind() {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "gemini", "nonesuch"]),
      installed: ["codex"],
    )

    #expect(rows.map(\.id) == ["claude", "codex", "gemini"], "catalogue order")
    #expect(rows.first { $0.id == "codex" }?.isInstalled == true)
    #expect(rows.first { $0.id == "claude" }?.isInstalled == false)
    #expect(!rows.contains { $0.id == "nonesuch" }, "no hooks to offer")
    #expect(!rows.contains { $0.id == "copilot" }, "not on this machine")
  }

  @Test func aRowWhoseHooksAnOlderBuildWroteAsksForAnUpdate() throws {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "codex"]),
      installed: ["claude", "codex"],
      stale: ["codex"],
    )

    #expect(try #require(rows.first { $0.id == "codex" }).isStale)
    #expect(try !#require(rows.first { $0.id == "claude" }).isStale)
  }

  @Test func eachRowNamesItsFileAndWhatWritingItDoes() throws {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "codex", "copilot", "opencode"]),
      installed: [],
    )
    let claude = try #require(rows.first { $0.id == "claude" })
    let codex = try #require(rows.first { $0.id == "codex" })
    let copilot = try #require(rows.first { $0.id == "copilot" })
    let openCode = try #require(rows.first { $0.id == "opencode" })

    #expect(claude.displayPath == "~/.claude/settings.json")
    #expect(claude.info.contains("Other hooks in ~/.claude/settings.json stay"))
    #expect(claude.contentsLabel == "JSON")
    #expect(copilot.info.contains("Multishell's own file"), "nothing of the user's to keep")
    #expect(
      codex.info.contains("/hooks in Codex once to trust Multishell's"),
      "it runs no hook it has not been told to trust",
    )
    #expect(!claude.info.contains("/hooks in Codex"))
    #expect(openCode.contentsLabel == "Plugin")
    for row in rows { #expect(row.info.contains(row.name)) }
  }

  @Test func onlyAnAgentWhoseHooksReportWaitingIsSaidToReportIt() throws {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "antigravity", "opencode"]),
      installed: [],
    )
    let waiting = Dictionary(
      uniqueKeysWithValues: rows.map { ($0.id, $0.info.contains("Waiting")) }
    )
    #expect(waiting == ["claude": true, "antigravity": false, "opencode": true])
  }

  @Test func aRowSaysWhereItsHooksAreAndOffersWhatItsStateAllows() throws {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "codex", "gemini"]),
      installed: ["claude", "codex"],
      stale: ["codex"],
    )
    let current = try #require(rows.first { $0.id == "claude" })
    let stale = try #require(rows.first { $0.id == "codex" })
    let absent = try #require(rows.first { $0.id == "gemini" })

    #expect(current.statusLabel == "Installed in ~/.claude/settings.json")
    #expect(absent.statusLabel == "Not installed")
    #expect(current.actionSlots == [nil, .remove])
    #expect(stale.actionSlots == [.update, .remove])
    #expect(absent.actionSlots == [nil, .add])
  }

  @Test func everyRowHasTheSameNumberOfActionSlotsSoItsButtonsLineUp() {
    let rows = AgentHooksRow.rows(
      detection: detection(["claude", "codex", "gemini"]),
      installed: ["claude", "codex"],
      stale: ["codex"],
    )
    #expect(Set(rows.map(\.actionSlots.count)).count == 1)
  }

  @Test func everyRowsInfoFitsTwoHundredCharacters() {
    let rows = AgentHooksRow.rows(
      detection: detection(AgentHookCatalogue.integrations.map(\.id)),
      installed: [],
    )
    #expect(rows.count == AgentHookCatalogue.integrations.count)
    for row in rows { #expect(row.info.count <= 200, "\(row.id) is \(row.info.count) characters") }
  }
}
