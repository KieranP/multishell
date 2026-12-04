import Testing

@testable import MultishellCLI

struct CommandHelpTests {
  @Test func aFormsContinuationKeepsItsPlaceUnderTheFormsWordsInTheSynopsis() {
    let underPaneID = String(repeating: " ", count: "usage: multishell panes wait ".count)
    let help = CommandHelp(
      "usage: multishell panes wait PANE_ID\n\(underPaneID)[--timeout SECONDS]\n"
        + "    Return once it matches.\n"
    )

    #expect(
      help.synopsis == [
        "  multishell panes wait PANE_ID",
        String(repeating: " ", count: "  multishell panes wait ".count) + "[--timeout SECONDS]",
      ]
    )
    #expect(help.blocks.first?.prose == ["    Return once it matches."])
  }
}
