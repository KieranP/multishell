import Foundation
import Testing

@testable import MultishellCLI
@testable import MultishellCore
@testable import MultishellProcess

@Suite
struct HelperUsageTests {
  private static let plain = TextStyle(isTerminal: false, environment: [:])
  private static let reportTopics = [
    Helper.stateName, AgentHookCatalogue.subcommand, Helper.commandStartedName,
    Helper.commandFinishedName, Helper.relayName, Helper.installHooksName, Helper.removeHooksName,
  ]
  static let commandTopics = ControlCommand.allCases.map(\.rawValue) + reportTopics

  @Test func aCommandsSynopsisHoldsEveryFormAndEachFormGroupIsExplained() throws {
    for topic in Self.commandTopics {
      let text = try #require(Helper.usage(of: topic))
      let help = CommandHelp(text)
      let lines = text.components(separatedBy: "\n")
      let forms = lines.filter { $0.hasPrefix("usage: ") }
      let unmarked = lines.filter { line in
        !line.hasPrefix("usage: ") && line.drop { $0 == " " }.hasPrefix("multishell ")
      }

      #expect(
        help.synopsis.filter { $0.hasPrefix("  multishell ") }.count == forms.count,
        "\(topic)",
      )
      #expect(unmarked.isEmpty, "\(topic) has a form without its usage: \(unmarked)")
      #expect(help.blocks.allSatisfy { !$0.prose.isEmpty }, "\(topic) has a form unexplained")
    }
  }

  @Test func everyFormContinuesUnderItsFirstArgument() throws {
    for topic in Self.commandTopics {
      let help = CommandHelp(try #require(Helper.usage(of: topic)))
      for form in help.blocks.flatMap(\.forms) where form.count > 1 {
        let commandWords = form[0].split(separator: " ").prefix { word in
          word.allSatisfy { $0.isLowercase || $0 == "-" || $0 == "|" }
        }
        let firstArgument = commandWords.map { $0.count + 1 }.reduce(0, +)
        let indent = form[1].prefix { $0 == " " }.count

        #expect(indent == firstArgument, "\(form[0]) continues at \(indent), not \(firstArgument)")
      }
    }
  }

  @Test func noLineOfAnyHelpRunsPastEightyColumns() {
    let topics: [String?] = [nil, Helper.environmentTopic] + Self.commandTopics
    for topic in topics {
      let help = Helper.help(on: topic, style: Self.plain) ?? ""
      for line in help.split(separator: "\n") where line.count > 80 {
        Issue.record("\(topic ?? "help"): \(line)")
      }
    }
  }

  @Test func helpPipedElsewhereIsPlainAndACommandsOpensWithItsForms() async throws {
    let overview = try await HelperBinary.run(["help"])
    let panes = try await HelperBinary.run(["help", "panes"])

    #expect(overview.succeeded)
    #expect(!overview.standardOutput.contains("\u{1B}"))
    #expect(overview.standardOutput.contains("Tabs and panes\n  tabs "))
    #expect(panes.standardOutput.hasPrefix("multishell panes: "), "\(panes.standardOutput)")
    let usage = try #require(panes.standardOutput.range(of: "Usage\n  multishell panes split"))
    let details = try #require(panes.standardOutput.range(of: "\nDetails\n"))
    #expect(usage.upperBound < details.lowerBound)
  }

  @Test func aMistypedCommandGetsItsFormsAndNotItsDetails() async throws {
    let output = try await HelperBinary.run(["panes", "bogus"])

    #expect(output.status == 2)
    #expect(output.standardError.contains("  multishell panes split"), "\(output.standardError)")
    #expect(output.standardError.contains("multishell help panes"))
    #expect(!output.standardError.contains("Split the focused pane"))
  }

  @Test func anUnknownCommandPointsToTheOverviewRatherThanPrintingIt() async throws {
    let output = try await HelperBinary.run(["bogus"])

    #expect(output.status == 2)
    #expect(output.standardError.contains("multishell help"), "\(output.standardError)")
    #expect(!output.standardError.contains("Tabs and panes"))
  }
}
