import Foundation
import Testing

@testable import MultishellCore

struct WorkspaceTests {
  @Test func everyStoredFieldIsWrittenUnderItsOwnKey() throws {
    var workspace = Workspace()
    workspace.selectedWorktreeID = "/repos/demo"
    workspace.preferredAgentID = "codex"
    workspace.preferredShellID = "/bin/zsh"
    workspace.preferredEditorID = "zed"
    workspace.renameAgentID = "claude"
    workspace.renameModel = "haiku"
    workspace.renameEffort = "low"
    let fields = Mirror(reflecting: workspace).children.count
    let encoded = try JSONEncoder().encode(workspace)
    let keys = try #require(try JSONSerialization.jsonObject(with: encoded) as? [String: Any]).keys

    #expect(keys.count == fields, "a field missing from CodingKeys is silently never saved")
    for key in ["defaultShell", "worktreeNames", "notifications"] {
      #expect(keys.contains(key), "\(key), the key every earlier state file used")
    }
  }

  @Test func aKeyNoFieldAnswersToDoesNotFailTheFile() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "retiredSetting": "holodeck", "projects": [ { "path": "file:///repos/demo/" } ] }"#,
    )
    #expect(workspace.projects.map(\.name) == ["demo"])
  }

  @Test func aWorkspaceWithoutAgentOrNotificationFieldsGetsTheDefaults() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    #expect(workspace.notificationPreference == .off, "no state banners until asked for")
    #expect(workspace.preferredAgentID == nil)
    #expect(workspace.customAgentCommand == "")
    #expect(workspace.agentFlags.isEmpty, "no agent is given flags it was not asked to pass")
    #expect(!workspace.autoStartsAgent, "off until asked for")
    #expect(!workspace.autoStartsAgentOnCreate, "off until asked for")
    #expect(workspace.renameAgentID == nil, "Auto Rename runs the project's agent")
    #expect(workspace.renameModel == nil && workspace.renameEffort == nil)
  }

  @Test func aRenameChoiceANewerBuildWroteIsKeptAsText() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "renameAgentID": "future-agent", "renameModel": "m-9", "renameEffort": "ludicrous" }"#,
    )
    #expect(workspace.renameAgentID == "future-agent")
    #expect(workspace.renameModel == "m-9")
    #expect(workspace.renameEffort == "ludicrous")
  }

  @Test func aWorkspaceFromBeforeAutoStartWasSplitSaysTheSameAboutCreation() throws {
    let on = try decodeJSON(Workspace.self, #"{ "autoStartAgent": true }"#)
    #expect(on.autoStartsAgentOnCreate, "what the one setting used to mean")
    let split = try decodeJSON(
      Workspace.self,
      #"{ "autoStartAgent": true, "autoStartAgentOnCreate": false }"#,
    )
    #expect(split.autoStartsAgent && !split.autoStartsAgentOnCreate)
  }

  @Test func aWorkspaceWithoutShellEditorOrSelectionFieldsGetsTheDefaults() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    #expect(workspace.preferredShellID == nil, "$SHELL")
    #expect(workspace.customShellPath == "")
    #expect(workspace.preferredEditorID == nil)
    #expect(workspace.customEditorCommand == "")
    #expect(workspace.opensTerminalOnSelect, "on until turned off")
    #expect(workspace.opensTerminalOnCreate, "on until turned off")

    let chosen = try decodeJSON(
      Workspace.self,
      #"{ "defaultShell": "/opt/homebrew/bin/fish", "preferredEditorID": "future-editor", "opensTerminalOnSelect": false, "opensTerminalOnCreate": false }"#,
    )
    #expect(chosen.preferredShellID == "/opt/homebrew/bin/fish")
    #expect(chosen.preferredEditorID == "future-editor", "an unknown editor id is kept as text")
    #expect(!chosen.opensTerminalOnSelect)
    #expect(!chosen.opensTerminalOnCreate)
  }

  /// A create used to open its terminal through the selection that follows
  /// it, so someone who turned selecting off is not handed one now.
  @Test func aWorkspaceFromBeforeOpenOnCreateWasSplitKeepsWhatSelectingSaid() throws {
    let looksFirst = try decodeJSON(Workspace.self, #"{ "opensTerminalOnSelect": false }"#)
    #expect(!looksFirst.opensTerminalOnCreate, "no terminal on create either, as before")
    let split = try decodeJSON(
      Workspace.self,
      #"{ "opensTerminalOnSelect": false, "opensTerminalOnCreate": true }"#,
    )
    #expect(split.opensTerminalOnCreate, "once said separately, it is its own setting")
  }

  @Test func anUnreadableDiffAlgorithmFallsBackToHistogram() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).diffAlgorithm == .histogram)
    #expect(
      try decodeJSON(Workspace.self, #"{ "diffAlgorithm": "myers" }"#).diffAlgorithm == .myers
    )
    #expect(
      try decodeJSON(Workspace.self, #"{ "diffAlgorithm": "whateverIsNext" }"#).diffAlgorithm
        == .histogram,
      "an algorithm a newer build named costs that value alone",
    )
  }

  @Test func aWorkspaceWithoutARenderingShowsSourceAndAnUnknownOneFallsBack() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).fileTabRendering == .source)
    #expect(
      try decodeJSON(Workspace.self, #"{ "fileTabRendering": "rendered" }"#).fileTabRendering
        == .rendered
    )
    #expect(
      try decodeJSON(Workspace.self, #"{ "fileTabRendering": "whateverIsNext" }"#)
        .fileTabRendering == .source
    )
  }

  @Test func anUnreadableGitStatusIndicatorFallsBackToCountingEverything() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).gitStatusIndicator == .default)
    #expect(
      try decodeJSON(Workspace.self, #"{ "gitStatusIndicator": "stagedOnly" }"#).gitStatusIndicator
        == .stagedOnly
    )
    #expect(
      try decodeJSON(Workspace.self, #"{ "gitStatusIndicator": "whateverIsNext" }"#)
        .gitStatusIndicator
        == .default,
      "a kind a newer build named costs that value alone",
    )
  }

  @Test func theFilesPanelReadsTheOldAllAndModifiedValuesAsItsFilesAndGitViews() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).filesPanelMode == .files)
    #expect(
      try decodeJSON(Workspace.self, #"{ "filesPanelMode": "all" }"#).filesPanelMode == .files
    )
    #expect(
      try decodeJSON(Workspace.self, #"{ "filesPanelMode": "modified" }"#).filesPanelMode
        == .changes
    )
  }

  @Test func theReviewPageIsSavedAsReviewAndAPageThisBuildCannotNameFallsBackToFiles() throws {
    #expect(
      try decodeJSON(Workspace.self, #"{ "filesPanelMode": "review" }"#).filesPanelMode == .review
    )
    #expect(
      try decodeJSON(Workspace.self, #"{ "filesPanelMode": "whateverIsNext" }"#).filesPanelMode
        == .files
    )
  }

  @Test func aWorkspaceSavedBeforeTheBoardsFilterWasKeptShowsOnlyAgents() throws {
    #expect(try !decodeJSON(Workspace.self, #"{ "projects": [] }"#).showsAllTerminals)
    #expect(try decodeJSON(Workspace.self, #"{ "showsAllTerminals": true }"#).showsAllTerminals)
  }

  @Test func aWorkspaceSavedBeforeIgnoredFilesCouldBeHiddenShowsThem() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).showsIgnoredFiles)
    #expect(try !decodeJSON(Workspace.self, #"{ "showsIgnoredFiles": false }"#).showsIgnoredFiles)
  }

  @Test func aWorkspaceWithoutAChangeScopeComparesWithHeadAndAnUnknownOneFallsBack() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).changeScope == .modified)
    #expect(try decodeJSON(Workspace.self, #"{ "changeScope": "branch" }"#).changeScope == .branch)
    #expect(
      try decodeJSON(Workspace.self, #"{ "changeScope": "whateverIsNext" }"#).changeScope
        == .modified,
      "a scope a newer build named costs that value alone",
    )
  }

  @Test func conflictsAreNotSentUnaskedUntilTheStateFileSaysSo() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    let chosen = try decodeJSON(Workspace.self, #"{ "sendConflictsToPreferredAgent": true }"#)

    #expect(!workspace.sendsConflictsToPreferredAgent)
    #expect(chosen.sendsConflictsToPreferredAgent)
  }

  @Test func theRemovalFieldsDefaultToAskingAndKeepingAndEveryWrittenChoiceStands() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    #expect(workspace.confirmsWorktreeRemoval, "asks until told not to")
    #expect(!workspace.deletesBranchWithWorktree, "the branch stays until told otherwise")
    #expect(workspace.trashesRemovedWorktrees, "the Trash until told to delete")

    let chosen = try decodeJSON(
      Workspace.self,
      #"{ "confirmsWorktreeRemoval": false, "deletesBranchWithWorktree": true, "trashesRemovedWorktrees": false, "defaultShell": "custom", "customShellPath": "/opt/nu" }"#,
    )
    #expect(!chosen.confirmsWorktreeRemoval && chosen.deletesBranchWithWorktree)
    #expect(!chosen.trashesRemovedWorktrees)
    #expect(
      chosen.preferredShellID == ShellChoice.customID && chosen.customShellPath == "/opt/nu"
    )
  }

  @Test func aWorkspaceWithoutTheListingFieldsSortsByNameWithNothingLifted() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    #expect(workspace.worktreeSortOrder == .alphabetical)
    #expect(!workspace.showsActiveWorktreesFirst, "off until asked for")

    let chosen = try decodeJSON(
      Workspace.self,
      #"{ "worktreeSortOrder": "createdNewestFirst", "showsActiveWorktreesFirst": true }"#,
    )
    #expect(chosen.worktreeSortOrder == .createdNewestFirst && chosen.showsActiveWorktreesFirst)
  }

  /// An order a newer build named costs the sidebar nothing: it reads as
  /// the default rather than failing the file.
  @Test func anUnknownSortOrderFallsBackRatherThanLosingTheWorkspace() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "projects": [], "worktreeSortOrder": "byMergeState" }"#,
    )
    #expect(workspace.worktreeSortOrder == .alphabetical)
  }

  @Test func aWorkspaceFromTheFirstBuildAndOneFromTodayBothLoad() throws {
    let today = Workspace()
    let roundTripped = try decodeJSON(
      Workspace.self,
      String(decoding: JSONEncoder().encode(today), as: UTF8.self),
    )
    #expect(roundTripped == today)

    let ancient = try decodeJSON(Workspace.self, "{}")
    #expect(ancient == Workspace())
  }

  @Test func aWorkspaceWithoutAHookTimeoutGetsAMinute() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)
    #expect(workspace.projectHookTimeoutSeconds == 60)
    #expect(workspace.projectHookTimeout == .seconds(60))
    let unlimited = try decodeJSON(Workspace.self, #"{ "hookTimeoutSeconds": 0 }"#)
    #expect(unlimited.projectHookTimeout == nil)
  }

  @Test func aWorkspaceWithoutPortSettingsStartsAt3000InBlocksOf10() throws {
    let workspace = try decodeJSON(Workspace.self, #"{ "projects": [] }"#)

    #expect(workspace.portBlockStart == 3000)
    #expect(workspace.portBlockSize == 10)
    #expect(workspace.portBlocks.isEmpty)
  }

  @Test func portSettingsOutsideTheirRangesAreBroughtInsideOnLoad() throws {
    let low = try decodeJSON(Workspace.self, #"{ "portBlockStart": 22, "portBlockSize": -4 }"#)
    let high = try decodeJSON(
      Workspace.self,
      #"{ "portBlockStart": 99999, "portBlockSize": 99999999999 }"#,
    )

    #expect(low.portBlockStart == 1024)
    #expect(low.portBlockSize == 1)
    #expect(high.portBlockStart == 65_535)
    #expect(high.portBlockSize == 64_512)
  }

  @Test func portValuesOfTheWrongShapeCostThemselvesNotTheFile() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "portBlockStart": "3000", "portBlockSize": 2.5, "portBlocks": { "/w": 1e19 } }"#,
    )

    #expect(workspace.portBlockStart == 3000)
    #expect(workspace.portBlockSize == 10)
    #expect(workspace.portBlocks.isEmpty)
  }

  @Test func aMalformedBlockCostsItsOwnEntryNotTheOthers() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "portBlocks": { "/a": 0, "/b": 1, "/c": 1e19, "/d": "2" } }"#,
    )

    #expect(workspace.portBlocks == ["/a": 0, "/b": 1])
  }

  @Test func aWorkspaceWithoutCustomWorktreeNamesHasNone() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).customWorktreeNames.isEmpty)
    let named = try decodeJSON(
      Workspace.self,
      #"{ "worktreeNames": { "/repos/demo": "Checkout flow" } }"#,
    )
    #expect(named.customWorktreeNames == ["/repos/demo": "Checkout flow"])
  }

  @Test func aWorkspaceWithoutHiddenWorktreesHidesNone() throws {
    #expect(try decodeJSON(Workspace.self, #"{ "projects": [] }"#).hiddenWorktreeIDs.isEmpty)
    let hidden = try decodeJSON(Workspace.self, #"{ "hiddenWorktrees": ["/repos/spike"] }"#)
    #expect(hidden.hiddenWorktreeIDs == ["/repos/spike"])
  }

  @Test func aMalformedHiddenListCostsTheListNotTheFile() throws {
    let workspace = try decodeJSON(
      Workspace.self,
      #"{ "hiddenWorktrees": "/repos/spike", "projects": [ { "path": "file:///repos/demo/" } ] }"#,
    )
    #expect(workspace.hiddenWorktreeIDs.isEmpty)
    #expect(workspace.projects.map(\.name) == ["demo"])
  }

  @Test func aSavedLayoutIsWrittenUnderTheTabGroupKeysAndComesBackExactly() throws {
    let (workspace, _) = consistentWorkspace()

    let json = String(decoding: try JSONEncoder().encode(workspace), as: UTF8.self)
    #expect(json.contains("tabGroups"))
    #expect(json.contains("focusedGroupByWorktree"))
    #expect(!json.contains("activeTabByWorktree"), "the old key is read, never written")

    var reloaded = try decodeJSON(Workspace.self, json)
    reloaded.repair()
    #expect(reloaded == workspace, "a saved layout comes back exactly")
  }
}
