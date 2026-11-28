import Foundation
import TestScratch
import Testing

@testable import MultishellCLI
@testable import MultishellCore
@testable import MultishellProcess

@Suite(.serialized)
struct HelperCallingPaneTests {
  private static let pane = UUID()
  private static let worktree = "w-11111111"
  private static let recipient = UUID()
  private static let recipientsWorktree = "w-22222222"

  private static func appKnowingThePane() throws -> ControlListener {
    try ControlListener { request in
      guard case .describePane(let id) = request else { return .done }
      let worktrees = [pane: worktree, recipient: recipientsWorktree]
      guard let worktree = worktrees[id] else { return .refused(.noPane(id: id)) }
      return .output(#"{"id":"\#(id.uuidString)","worktree":"\#(worktree)"}"#)
    }
  }

  @Test func aCommandNamingNoWorktreeOrTabActsOnThePaneItRunsIn() async throws {
    let app = try Self.appKnowingThePane()
    defer { app.stop() }
    var environment = app.environment
    environment["MULTISHELL_PANE_ID"] = Self.pane.uuidString
    let worktree = Self.worktree
    let lines: [([String], ControlRequest)] = [
      (["review", "list"], .listReviewComments(worktree: worktree)),
      (["review", "send"], .sendReview(worktree: worktree, to: nil)),
      (["review", "clear"], .clearReviewComments(worktree: worktree, sentOnly: false)),
      (
        ["pr", "send"],
        .sendPullRequestFeedback(
          worktree: worktree,
          to: nil,
          includesChecks: true,
          includesThreads: true,
        ),
      ),
      (["ci", "send"], .sendCIFailures(worktree: worktree, to: nil)),
      (["ui", "show", "ci"], .showServicePage(.ciRuns, worktree: worktree)),
      (
        ["panes", "split", "--down"],
        .splitPane(SplitPaneOrder(axis: .vertical, paneID: Self.pane)),
      ),
    ]

    for (line, _) in lines {
      let output = try await HelperBinary.run(line, environment: environment)
      #expect(output.succeeded, "\(line): \(output.standardError)")
    }

    let expected = lines.flatMap { [.describePane(id: Self.pane), $0.1] }
    #expect(app.requests.received == expected)
  }

  @Test func aSendToAPaneNamingNoWorktreeSendsThatPanesWorktree() async throws {
    let app = try Self.appKnowingThePane()
    defer { app.stop() }
    var environment = app.environment
    environment["MULTISHELL_PANE_ID"] = Self.pane.uuidString
    let to = ["--to", Self.recipient.uuidString]
    let worktree = Self.recipientsWorktree
    let lines: [([String], ControlRequest)] = [
      (["review", "send"] + to, .sendReview(worktree: worktree, to: Self.recipient)),
      (
        ["pr", "send"] + to,
        .sendPullRequestFeedback(
          worktree: worktree,
          to: Self.recipient,
          includesChecks: true,
          includesThreads: true,
        ),
      ),
      (["ci", "send"] + to, .sendCIFailures(worktree: worktree, to: Self.recipient)),
    ]

    for (line, _) in lines {
      let output = try await HelperBinary.run(line, environment: environment)
      #expect(output.succeeded, "\(line): \(output.standardError)")
    }

    let expected = lines.flatMap { [.describePane(id: Self.recipient), $0.1] }
    #expect(app.requests.received == expected)
  }

  @Test func aWorktreeOrTabNamedIsSentWithoutAskingAfterThePane() async throws {
    let app = try Self.appKnowingThePane()
    defer { app.stop() }
    var environment = app.environment
    environment["MULTISHELL_PANE_ID"] = Self.pane.uuidString
    let named = UUID()

    _ = try await HelperBinary.run(
      ["review", "list", "--worktree", "w-22222222"],
      environment: environment,
    )
    _ = try await HelperBinary.run(
      ["panes", "split", "--tab", named.uuidString],
      environment: environment,
    )

    #expect(
      app.requests.received == [
        .listReviewComments(worktree: "w-22222222"),
        .splitPane(SplitPaneOrder(axis: .horizontal, tabID: named)),
      ]
    )
  }

  @Test func aPaneTheAppDoesNotKnowLeavesTheChoiceToTheView() async throws {
    let app = try Self.appKnowingThePane()
    defer { app.stop() }
    let stranger = UUID()
    var environment = app.environment
    environment["MULTISHELL_PANE_ID"] = stranger.uuidString

    let output = try await HelperBinary.run(["review", "list"], environment: environment)

    #expect(output.succeeded, "\(output.standardError)")
    #expect(
      app.requests.received == [
        .describePane(id: stranger), .listReviewComments(worktree: nil),
      ]
    )
  }

  @Test func outsideAPaneNothingIsAskedFirst() async throws {
    let app = try Self.appKnowingThePane()
    defer { app.stop() }

    _ = try await HelperBinary.run(["ci", "send"], environment: app.environment)

    #expect(app.requests.received == [.sendCIFailures(worktree: nil, to: nil)])
  }
}
