import Foundation
import TestScratch
import Testing

@testable import MultishellCLI
@testable import MultishellCore
@testable import MultishellProcess

@Suite(.serialized)
struct HelperControlTests {
  @Test func aControlCommandGoesToItsOwnBuildsSocketNotThePanes() {
    let pane = ["MULTISHELL_SOCKET": "/tmp/another-copy.sock"]

    #expect(Helper.controlSocket(in: pane) == Paths.socketFile)
  }

  @Test func eachCommandAsksForWhatItsWordsSay() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }
    let id = UUID()
    let other = UUID()
    let lines: [([String], ControlRequest)] = [
      (["info"], .info),
      (["config", "global", "list"], .readGlobalSettings(key: nil)),
      (["config", "global", "get", "themeID"], .readGlobalSettings(key: "themeID")),
      (
        ["config", "global", "set", "autoStartAgent", "true"],
        .writeGlobalSetting(key: "autoStartAgent", value: "true"),
      ),
      (
        ["config", "project", "p-0123abcd", "get", "branchPrefix"],
        .readProjectSettings(project: "p-0123abcd", key: "branchPrefix"),
      ),
      (
        ["config", "project", "p-0123abcd", "set", "iconTint", "3"],
        .writeProjectSetting(project: "p-0123abcd", key: "iconTint", value: "3"),
      ),
      (["projects", "list"], .listProjects),
      (["projects", "add", "/repo"], .addProject(path: "/repo")),
      (
        ["projects", "remove", "p-0123abcd", "--force"],
        .removeProject(id: "p-0123abcd", force: true),
      ),
      (["worktrees", "list"], .listWorktrees(project: nil)),
      (["worktrees", "list", "p-0123abcd"], .listWorktrees(project: "p-0123abcd")),
      (
        ["worktrees", "remove", "w-89abcdef", "--delete-branch"],
        .removeWorktree(
          WorktreeRemovalOrder(
            worktreeID: "w-89abcdef",
            deletesBranch: true,
            forcesBranchDeletion: false,
            force: false,
          )
        ),
      ),
      (
        ["worktrees", "remove", "w-89abcdef", "--force-delete-branch", "--force"],
        .removeWorktree(
          WorktreeRemovalOrder(
            worktreeID: "w-89abcdef",
            deletesBranch: true,
            forcesBranchDeletion: true,
            force: true,
          )
        ),
      ),
      (
        ["worktrees", "update", "w-89abcdef", "--merge"],
        .updateWorktree(
          WorktreeUpdateOrder(
            worktreeID: "w-89abcdef",
            method: .merge,
            force: false,
            allowsRewritingPushedBranch: false,
          )
        ),
      ),
      (
        ["worktrees", "update", "w-89abcdef", "--rebase", "--force", "--rewrite-pushed"],
        .updateWorktree(
          WorktreeUpdateOrder(
            worktreeID: "w-89abcdef",
            method: .rebase,
            force: true,
            allowsRewritingPushedBranch: true,
          )
        ),
      ),
      (["worktrees", "select", "w-89abcdef"], .selectWorktree(id: "w-89abcdef")),
      (["tabs", "list"], .listTabs(worktree: nil)),
      (["tabs", "list", "w-89abcdef"], .listTabs(worktree: "w-89abcdef")),
      (["tabs", "select", id.uuidString], .selectTab(id: id)),
      (["tabs", "close", id.uuidString, "--force"], .closeTab(id: id, force: true)),
      (
        ["tabs", "move", id.uuidString, "--after", other.uuidString],
        .moveTab(id: id, placement: .after, anchor: other),
      ),
      (["tabs", "rename", id.uuidString, "Server"], .renameTab(id: id, title: "Server")),
      (["tabs", "rename", id.uuidString], .renameTab(id: id, title: nil)),
      (
        ["panes", "split", "--down", "--tab", id.uuidString],
        .splitPane(
          SplitPaneOrder(axis: .vertical, tabID: id)
        ),
      ),
      (
        ["panes", "split"],
        .splitPane(
          SplitPaneOrder(axis: .horizontal)
        ),
      ),
      (["panes", "select", id.uuidString], .selectPane(id: id)),
      (["panes", "close", id.uuidString], .closePane(id: id, force: false)),
      (
        ["panes", "type", id.uuidString, "make test", "--enter"],
        .typeIntoPane(id: id, text: "make test", pressingReturn: true),
      ),
      (
        ["panes", "type", id.uuidString, "--enter", "--", "-y"],
        .typeIntoPane(id: id, text: "-y", pressingReturn: true),
      ),
      (
        ["panes", "type", id.uuidString, "--", "--continue"],
        .typeIntoPane(id: id, text: "--continue", pressingReturn: false),
      ),
      (["tabs", "rename", id.uuidString, "--", "- wip"], .renameTab(id: id, title: "- wip")),
      (["panes", "show", id.uuidString], .describePane(id: id)),
      (["ui", "show", "board"], .showView(.agentBoard, project: nil)),
      (
        ["ui", "show", "project-settings", "p-0123abcd"],
        .showView(.projectSettings, project: "p-0123abcd"),
      ),
      (["ui", "hide", "settings"], .hideView(.settings)),
      (["ui", "filter", "feat"], .filterSidebar(text: "feat")),
      (["ui", "filter"], .filterSidebar(text: "")),
      (["ui", "dismiss"], .dismissPresentation),
      (["window", "size", "900", "600"], .resizeWindow(width: 900, height: 600)),
      (["window", "full-screen", "on"], .setFullScreen(on: true)),
      (
        ["panes", "key", id.uuidString, "ctrl-c", "escape"],
        .pressKeys(
          id: id,
          keys: [ControlKey(parsing: "ctrl-c")!, ControlKey(parsing: "escape")!],
        ),
      ),
      (["board", "list"], .listBoard),
      (["sidebar", "list"], .listSidebar),
      (["tabs", "show", id.uuidString], .describeTab(id: id)),
      (["worktrees", "show", "w-89abcdef"], .describeWorktree(id: "w-89abcdef")),
      (
        ["worktrees", "rename", "w-89abcdef", "Trunk"],
        .renameWorktree(id: "w-89abcdef", name: "Trunk"),
      ),
      (["worktrees", "rename", "w-89abcdef"], .renameWorktree(id: "w-89abcdef", name: nil)),
      (["panes", "paste", id.uuidString, "--", "-a\nb"], .pasteIntoPane(id: id, text: "-a\nb")),
      (
        ["panes", "key", id.uuidString, "-", "escape"],
        .pressKeys(id: id, keys: [ControlKey(parsing: "-")!, ControlKey(parsing: "escape")!]),
      ),
      (["ui", "menu"], .listMenuItems),
      (
        ["ui", "menu", "View > Enable Debug Tools"],
        .performMenuItem(path: ["View", "Enable Debug Tools"]),
      ),
      (["ui", "menu", "Edit", "Find…"], .performMenuItem(path: ["Edit", "Find…"])),
      (["debug", "notifications"], .debugNotifications),
      (["debug", "samples", "--summary"], .debugSummary(last: 60)),
      (["debug", "samples", "--summary", "--last", "5"], .debugSummary(last: 5)),
      (["debug", "git"], .debugGitRuns(last: 20)),
      (["debug", "git", "--last", "3"], .debugGitRuns(last: 3)),
      (["debug", "mark", "open tabs"], .markDebugSample(name: "open tabs")),
      (
        ["debug", "report", id.uuidString, "attention", "--agent", "claude", "--message", "Hi"],
        .reportPaneState(
          SessionStateReport(state: .attention, sessionID: id, message: "Hi", agentID: "claude")
        ),
      ),
      (["debug", "tools", "on"], .setDebugTools(enabled: true)),
      (["debug", "info", "hide"], .setDebugInfo(shown: false)),
      (["debug", "samples", "--last", "5"], .debugSamples(last: 5)),
      (["debug", "samples"], .debugSamples(last: 1)),
      (["debug", "memory"], .debugMemory),
      (["tabs", "open-all-changes", "w-89abcdef"], .openAllChangesTab(worktree: "w-89abcdef")),
      (
        ["tabs", "open-file", "w-89abcdef", "Sources/App.swift"],
        .openFileTab(worktree: "w-89abcdef", path: "Sources/App.swift"),
      ),
      (["tabs", "step", id.uuidString, "--next"], .stepToChange(tab: id, direction: .next)),
      (["tabs", "find", id.uuidString, "TODO"], .findInFileTab(id: id, action: .open("TODO"))),
      (["tabs", "find", id.uuidString, "--close"], .findInFileTab(id: id, action: .close)),
      (
        ["tabs", "move", id.uuidString, "--worktree", "w-89abcdef"],
        .moveTabToWorktree(id: id, worktree: "w-89abcdef"),
      ),
      (["tabs", "move", id.uuidString, "--new-group"], .moveTabToNewGroup(id: id)),
      (
        ["tabs", "resize", id.uuidString, "1", "2", "--at", "1,0"],
        .resizeSplit(tab: id, path: [1, 0], shares: [1, 2]),
      ),
      (
        ["tabs", "resize", id.uuidString, "1", "1"],
        .resizeSplit(tab: id, path: [], shares: [1, 1]),
      ),
      (["tabs", "clear-status", id.uuidString], .clearTabState(id: id)),
      (["panes", "clear-status", id.uuidString], .clearPaneState(id: id)),
      (["worktrees", "auto-rename", "w-89abcdef"], .autoRenameWorktree(id: "w-89abcdef")),
      (["actions", "list", "w-89abcdef"], .listActions(worktree: "w-89abcdef")),
      (
        ["actions", "run", "w-89abcdef", "Run Migrations"],
        .runAction(worktree: "w-89abcdef", name: "Run Migrations", restart: false, force: false),
      ),
      (
        ["actions", "run", "w-89abcdef", "Start Server", "--restart"],
        .runAction(worktree: "w-89abcdef", name: "Start Server", restart: true, force: false),
      ),
      (
        ["actions", "run", "w-89abcdef", "Start Server", "--restart", "--force"],
        .runAction(worktree: "w-89abcdef", name: "Start Server", restart: true, force: true),
      ),
      (["worktrees", "clear-status", "w-89abcdef"], .clearWorktreeState(id: "w-89abcdef")),
      (
        ["worktrees", "resize-groups", "w-89abcdef", "2", "1"],
        .resizeGroups(worktree: "w-89abcdef", shares: [2, 1]),
      ),
      (
        ["projects", "expand", "p-0123abcd"],
        .setProjectExpanded(id: "p-0123abcd", expanded: true),
      ),
      (
        ["projects", "collapse", "p-0123abcd"],
        .setProjectExpanded(id: "p-0123abcd", expanded: false),
      ),
      (
        ["projects", "move", "p-0123abcd", "--after", "p-89abcdef"],
        .moveProject(id: "p-0123abcd", placement: .below, anchor: "p-89abcdef"),
      ),
      (["projects", "refresh", "p-0123abcd"], .refreshProject(id: "p-0123abcd")),
      (["projects", "fetch", "p-0123abcd"], .fetchProject(id: "p-0123abcd")),
      (
        ["projects", "expand-hidden", "p-0123abcd"],
        .setHiddenSectionExpanded(id: "p-0123abcd", expanded: true),
      ),
      (
        ["projects", "collapse-hidden", "p-0123abcd"],
        .setHiddenSectionExpanded(id: "p-0123abcd", expanded: false),
      ),
      (["worktrees", "hide", "w-89abcdef"], .setWorktreeHidden(id: "w-89abcdef", hidden: true)),
      (
        ["worktrees", "unhide", "w-89abcdef"], .setWorktreeHidden(id: "w-89abcdef", hidden: false),
      ),
      (["files", "list"], .listFiles),
      (["files", "filter", "swift"], .filterFiles(text: "swift")),
      (["files", "filter"], .filterFiles(text: "")),
      (["files", "search", "needle"], .searchFiles(TextSearchQuery(text: "needle"))),
      (
        ["files", "search", "needle", "--case", "--word", "--regex", "--paths", "src/ !*.md"],
        .searchFiles(
          TextSearchQuery(
            text: "needle",
            matchesCase: true,
            matchesWholeWord: true,
            isRegularExpression: true,
            paths: "src/ !*.md",
          )
        ),
      ),
      (["files", "search", "--", "-x"], .searchFiles(TextSearchQuery(text: "-x"))),
      (
        ["files", "search", "--case", "--", "-x"],
        .searchFiles(TextSearchQuery(text: "-x", matchesCase: true)),
      ),
      (["files", "expand", "Sources"], .setFilesFolderExpanded(path: "Sources", expanded: true)),
      (
        ["files", "collapse", "Sources"],
        .setFilesFolderExpanded(path: "Sources", expanded: false),
      ),
      (["review", "list"], .listReviewComments(worktree: nil)),
      (
        ["review", "add", "Sources/App.swift", "806-810", "Use a guard."],
        .addReviewComment(
          ReviewCommentOrder(
            worktreeID: nil,
            path: "Sources/App.swift",
            side: .onDisk,
            lines: 806...810,
            text: "Use a guard.",
          )
        ),
      ),
      (
        ["review", "add", "a.swift", "12", "Keep it.", "--removed", "--worktree", "w-89abcdef"],
        .addReviewComment(
          ReviewCommentOrder(
            worktreeID: "w-89abcdef",
            path: "a.swift",
            side: .committed,
            lines: 12...12,
            text: "Keep it.",
          )
        ),
      ),
      (
        ["review", "add", "a.swift", "12", "--removed", "--", "- drop this guard"],
        .addReviewComment(
          ReviewCommentOrder(
            worktreeID: nil,
            path: "a.swift",
            side: .committed,
            lines: 12...12,
            text: "- drop this guard",
          )
        ),
      ),
      (
        ["review", "send", "--to", id.uuidString, "--worktree", "w-89abcdef"],
        .sendReview(worktree: "w-89abcdef", to: id),
      ),
      (["review", "clear", "--sent"], .clearReviewComments(worktree: nil, sentOnly: true)),
      (
        ["pr", "send"],
        .sendPullRequestFeedback(
          worktree: nil,
          to: nil,
          includesChecks: true,
          includesThreads: true,
        ),
      ),
      (
        ["pr", "send", "--checks", "--worktree", "w-89abcdef"],
        .sendPullRequestFeedback(
          worktree: "w-89abcdef",
          to: nil,
          includesChecks: true,
          includesThreads: false,
        ),
      ),
      (
        ["pr", "send", "--threads", "--to", id.uuidString, "--worktree", "w-89abcdef"],
        .sendPullRequestFeedback(
          worktree: "w-89abcdef",
          to: id,
          includesChecks: false,
          includesThreads: true,
        ),
      ),
      (
        ["pr", "send", "--threads", "--checks"],
        .sendPullRequestFeedback(
          worktree: nil,
          to: nil,
          includesChecks: true,
          includesThreads: true,
        ),
      ),
      (["ci", "send"], .sendCIFailures(worktree: nil, to: nil)),
      (
        ["ci", "send", "--to", id.uuidString, "--worktree", "w-89abcdef"],
        .sendCIFailures(worktree: "w-89abcdef", to: id),
      ),
      (
        ["review", "clear", "--worktree", "w-89abcdef"],
        .clearReviewComments(worktree: "w-89abcdef", sentOnly: false),
      ),
      (["ui", "show", "pull-request"], .showServicePage(.pullRequest, worktree: nil)),
      (["ui", "show", "ci", "w-89abcdef"], .showServicePage(.ciRuns, worktree: "w-89abcdef")),
      (
        ["ui", "switcher", "split", "--scope", "commands", "--next", "--choose"],
        .quickSwitcher(
          QuickSwitcherOrder(scope: "commands", text: "split", step: .next, choosesSelected: true)
        ),
      ),
      (
        ["ui", "switcher"],
        .quickSwitcher(
          QuickSwitcherOrder(scope: nil, text: nil, step: nil, choosesSelected: false)
        ),
      ),
      (["window", "sidebar-width", "320"], .setPanelWidth(.sidebar, width: 320)),
      (["window", "panel-width", "400"], .setPanelWidth(.filesPanel, width: 400)),
      (["debug", "services", "clear"], .standInServices(json: nil)),
    ]
    for (line, _) in lines {
      let output = try await HelperBinary.run(line, environment: app.environment)
      #expect(
        output.succeeded && output.standardOutput.isEmpty,
        "\(line): \(output.standardError)",
      )
    }

    #expect(app.requests.received == lines.map(\.1))
  }

  @Test func aRefusalIsSaidInWordsAndExitsOne() async throws {
    let app = try ControlListener(reply: .refused(.agentWorking))
    defer { app.stop() }

    let output = try await HelperBinary.run(
      ["tabs", "close", UUID().uuidString],
      environment: app.environment,
    )

    #expect(output.status == 1)
    #expect(output.standardError.contains("--force goes ahead anyway"), "\(output.standardError)")
  }

  @Test func aRequestTooLongForTheAppIsSaidSoAndNotSent() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }
    let text = String(repeating: "a", count: UnixSocketServer.maximumLineLength + 1)

    let output = try await HelperBinary.run(
      ["panes", "type", UUID().uuidString, text],
      environment: app.environment,
    )

    #expect(output.status == 1)
    #expect(output.standardError.contains("too long"), "\(output.standardError)")
    #expect(app.requests.received.isEmpty)
  }

  @Test func anAppThatAnswersNothingIsTakenForAnOlderOne() async throws {
    let app = try ControlListener(reply: nil)
    defer { app.stop() }

    let output = try await HelperBinary.run(["tabs", "list"], environment: app.environment)

    #expect(output.status == 1)
    #expect(output.standardError.contains("older than this helper"), "\(output.standardError)")
  }

  @Test func aResizeWithNoSharesBeforeItsOptionsSaysWhereTheyGo() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }

    for line in [
      ["tabs", "resize", UUID().uuidString, "--at", "0", "1", "1"],
      ["worktrees", "resize-groups", "w-89abcdef"],
    ] {
      let output = try await HelperBinary.run(line, environment: app.environment)

      #expect(output.status == 2, "\(line)")
      #expect(
        output.standardError.contains("\(line[0]) \(line[1]) takes"),
        "\(line): \(output.standardError)",
      )
    }
    #expect(app.requests.received.isEmpty)
  }

  @Test func aPathOrANameWhereAnIDGoesIsAUsageError() async throws {
    for line in [
      ["worktrees", "list", "/repo"], ["tabs", "open", "main"],
      ["config", "project", ".", "list"], ["projects", "remove", "p-NOTHEX!!"],
    ] {
      let output = try await HelperBinary.run(line)
      #expect(output.status == 2, "\(line)")
      #expect(output.standardError.contains("not a "), "\(line): \(output.standardError)")
    }
  }

  @Test func aSearchWithEmptyTextOrItsOptionsFirstSaysHowToSearch() async throws {
    for line in [["files", "search", "--case", "needle"], ["files", "search", ""]] {
      let output = try await HelperBinary.run(line)

      #expect(output.status == 2, "\(line)")
      #expect(output.standardError.contains("files search needs TEXT"), "\(output.standardError)")
    }
  }

  @Test func noAppListeningExitsOneSayingSo() async throws {
    let output = try await HelperBinary.run(
      ["debug", "memory"],
      environment: [Helper.controlSocketVariable: HelperBinary.nobodyListening],
    )

    #expect(output.status == 1)
    #expect(output.standardError.contains("could not reach Multishell"), "\(output.standardError)")
  }

  @Test func malformedControlLinesAreUsageErrorsThatAskNothing() async throws {
    let app = try ControlListener(reply: .done)
    defer { app.stop() }
    let lines = [
      ["tabs", "close", "not-an-id"],
      ["review", "add", "a.swift", "9-3", "Backwards."],
      ["review", "add", "a.swift", "0", "No line nought."],
      ["review", "add", "a.swift", "1"],
      ["review", "send", "--to", "not-an-id"],
      ["review", "list", "--worktree", "main"],
      ["pr", "send", "--to", "not-an-id"],
      ["pr", "send", "--worktree", "main"],
      ["pr", "send", "extra"],
      ["pr", "list"],
      ["pr"],
      ["ci", "send", "--checks"],
      ["ci", "send", "--to", "not-an-id"],
      ["ci", "list"],
      ["tabs", "open", "--"],
      ["tabs", "open", "--agent", "claude", "--", "make"],
      ["tabs", "move", UUID().uuidString],
      [
        "tabs", "move", UUID().uuidString, "--before", UUID().uuidString, "--after",
        UUID().uuidString,
      ],
      ["tabs", "frobnicate"],
      ["panes", "select"],
      ["debug", "samples", "--last", "0"],
      ["debug", "tools", "maybe"],
      ["worktrees", "add"],
      ["worktrees", "add", "x", "--existing", "--from", "main"],
      ["worktrees", "remove"],
      ["projects", "remove"],
      ["config", "global", "set", "autoStartAgent"],
      ["config", "elsewhere", "list"],
      ["window", "full-screen", "maybe"],
      ["open", "a"],
      ["info", "extra"],
      ["tabs", "open-file", "w-89abcdef"],
      ["tabs", "open-all-changes"],
      ["tabs", "open-all-changes", "w-89abcdef", "extra"],
      ["tabs", "step", UUID().uuidString],
      ["tabs", "step", UUID().uuidString, "--next", "--previous"],
      ["tabs", "find", UUID().uuidString],
      ["tabs", "move", UUID().uuidString, "--new-group", "--worktree", "w-89abcdef"],
      ["tabs", "resize", UUID().uuidString, "1"],
      ["tabs", "resize", UUID().uuidString, "1", "0"],
      ["tabs", "resize", UUID().uuidString, "1e308", "1e308"],
      ["tabs", "resize", UUID().uuidString, "1", "1", "--at", "a"],
      ["worktrees", "resize-groups", "w-89abcdef", "-1", "1"],
      ["projects", "move", "p-0123abcd"],
      ["projects", "expand-hidden"],
      ["worktrees", "hide", "w-89abcdef", "w-89abcdef"],
      ["files", "expand"],
      ["ui", "show", "board", "w-89abcdef"],
      ["ui", "hide", "pull-request"],
      ["ui", "show", "ci", "w-89abcdef", "w-89abcdef"],
      ["ui", "switcher", "a", "b"],
      ["ui", "switcher", "--next", "--previous"],
      ["window", "sidebar-width", "wide"],
      ["debug", "services", "stand-in"],
      ["debug", "services", "stand-in", "--json"],
    ]
    for line in lines {
      let output = try await HelperBinary.run(line, environment: app.environment)
      #expect(output.status == 2, "\(line)")
    }

    #expect(app.requests.received.isEmpty)
  }
}
