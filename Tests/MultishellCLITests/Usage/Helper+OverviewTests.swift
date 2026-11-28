import Testing

@testable import MultishellCLI

struct HelperOverviewTests {
  @Test func theOverviewListsEveryCommandAndEachHasHelp() {
    let listed = Set(Helper.overviewGroups.flatMap(\.entries).map(\.name))

    for topic in HelperUsageTests.commandTopics {
      #expect(listed.contains(topic), "\(topic) is not in the overview")
    }
    for name in listed {
      #expect(
        Helper.help(on: name, style: TextStyle(isTerminal: false, environment: [:])) != nil,
        "\(name) has no help",
      )
    }
  }
}
