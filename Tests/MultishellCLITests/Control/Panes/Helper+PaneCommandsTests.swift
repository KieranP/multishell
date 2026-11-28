import Foundation
import TestScratch
import Testing

@testable import MultishellCLI
@testable import MultishellCore
@testable import MultishellProcess

@Suite(.serialized)
struct HelperPaneCommandsTests {
  @Test func aSplitStartsTheAgentOrCommandItIsGiven() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }
    let tab = UUID()
    let lines: [([String], ControlRequest)] = [
      (
        ["panes", "split", "--tab", tab.uuidString, "--agent", "claude", "--prompt", "fix it"],
        .splitPane(
          SplitPaneOrder(axis: .horizontal, tabID: tab, agentID: "claude", task: "fix it")
        ),
      ),
      (
        ["panes", "split", "--down", "--", "npm", "run", "dev"],
        .splitPane(SplitPaneOrder(axis: .vertical, command: ["npm", "run", "dev"])),
      ),
    ]

    for (line, _) in lines {
      let output = try await HelperBinary.run(line, environment: app.environment)
      #expect(output.succeeded, "\(line): \(output.standardError)")
    }

    #expect(app.requests.received == lines.map(\.1))
  }

  @Test func aSplitGivenBothAnAgentAndACommandIsAUsageError() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }

    let output = try await HelperBinary.run(
      ["panes", "split", "--agent", "claude", "--", "make"],
      environment: app.environment,
    )

    #expect(output.status == 2)
    #expect(output.standardError.contains("not both"), "\(output.standardError)")
    #expect(app.requests.received.isEmpty)
  }
}
