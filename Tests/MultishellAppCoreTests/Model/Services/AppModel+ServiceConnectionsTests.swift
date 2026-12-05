import Foundation
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit
@testable import MultishellServices

@Suite(.serialized) @MainActor
struct AppModelServiceConnectionsTests {
  @Test func anIntegrationsPageOpenedBeforeTheToolsWereFoundHearsFromThemOnceTheyAre() async throws
  {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let tools = try Scratch.directory("tools")
    defer { Scratch.remove(tools) }
    _ = try Scratch.script(
      """
      case "$1" in
        --version) echo 'gh version 2.60.0 (2026-01-01)' ;;
        auth) echo 'Logged in to github.com account tester' ;;
      esac
      """,
      at: tools.appendingPathComponent("gh"),
    )
    await harness.model.refreshServiceToolStatuses()

    await harness.model.adoptServiceTools(on: tools.path)

    try await waitUntil { harness.model.integrationAvailability(.gitHub) != .checking }
    #expect(harness.model.integrationAvailability(.gitHub) != .checking)
  }

  @Test func theSameToolsFoundAgainOnceGitIsFoundAreConnected() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let tools = try Scratch.directory("tools")
    defer { Scratch.remove(tools) }
    _ = try Scratch.script(
      "echo 'gh version 2.60.0 (2026-01-01)'",
      at: tools.appendingPathComponent("gh"),
    )
    let coordinator = harness.model.coordinator
    harness.model.coordinator = nil
    await harness.model.adoptServiceTools(on: tools.path)
    harness.model.coordinator = coordinator

    await harness.model.adoptServiceTools(on: tools.path)

    #expect(harness.model.remoteState.connections.pullRequestHosts[.gitHub] != nil)
  }

  @Test func aSlowCheckOfAnEarlierToolCannotOverwriteTheNewOnesVerdict() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let old = try Scratch.directory("old-tools")
    defer { Scratch.remove(old) }
    let new = try Scratch.directory("new-tools")
    defer { Scratch.remove(new) }
    let started = old.appendingPathComponent("started")
    let gate = old.appendingPathComponent("go")
    _ = try Scratch.script(
      "echo >> '\(started.path)'; \(harness.holdLine(until: gate)); echo 0.1.2",
      at: old.appendingPathComponent("circleci"),
    )
    _ = try Scratch.script("echo 'circleci 1.11.0'", at: new.appendingPathComponent("circleci"))
    await harness.model.adoptServiceTools(on: old.path)
    let oldCheck = Task { await harness.model.checkToolsCanRead() }
    let startedChecks = { ((try? String(contentsOf: started, encoding: .utf8)) ?? "").count }
    try await waitUntil { startedChecks() == 2 }
    #expect(startedChecks() == 2)

    await harness.model.adoptServiceTools(on: new.path)
    try await waitUntil { !harness.model.remoteState.unreadableProviders.contains(.circleCI) }
    try Data().write(to: gate)
    await oldCheck.value

    #expect(!harness.model.remoteState.unreadableProviders.contains(.circleCI))
  }

  @Test func anAskBegunBeforeTheToolsWereFoundCannotOverwriteTheirAnswers() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, _) = harness.connectServices()
    defer { host.releaseHeldReads() }
    host.holdToolStatus()
    let early = Task { await harness.model.refreshServiceToolStatuses() }
    let tools = try Scratch.directory("tools")
    defer { Scratch.remove(tools) }
    _ = try Scratch.script(
      """
      case "$1" in
        --version) echo 'gh version 2.60.0 (2026-01-01)' ;;
        auth) echo 'Logged in to github.com account tester' ;;
      esac
      """,
      at: tools.appendingPathComponent("gh"),
    )
    await harness.model.adoptServiceTools(on: tools.path)
    try await waitUntil { harness.model.integrationAvailability(.gitHub) != .checking }
    let found = harness.model.integrationAvailability(.gitHub)

    host.releaseHeldReads()
    await early.value

    #expect(harness.model.integrationAvailability(.gitHub) == found)
  }

  @Test func findingTheToolsWaitsOnNoVersionAnswerAndReadsNoCIUntilItComes() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let tools = try Scratch.directory("tools")
    defer { Scratch.remove(tools) }
    let gate = tools.appendingPathComponent("go")
    _ = try Scratch.script(
      """
      case "$1" in
        version) \(harness.holdLine(until: gate)); echo 'circleci 1.11.0 (abc)' ;;
      esac
      """,
      at: tools.appendingPathComponent("circleci"),
    )

    await harness.model.adoptServiceTools(on: tools.path)

    #expect(!harness.model.showsCIPanelPage, "unknown until circleci says its version")
    try "".write(to: gate, atomically: true, encoding: .utf8)
    try await waitUntil { harness.model.showsCIPanelPage }
    #expect(harness.model.showsCIPanelPage)
  }

  @Test func aProviderFoundAbleToReadIsReadAtOnceNotAnIntervalLater() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let tools = try Scratch.directory("tools")
    defer { Scratch.remove(tools) }
    let gate = tools.appendingPathComponent("go")
    let calls = tools.appendingPathComponent("calls")
    try FileManager.default.createDirectory(
      at: harness.project.folder.appendingPathComponent(".circleci"),
      withIntermediateDirectories: true,
    )
    try "".write(
      to: harness.project.folder.appendingPathComponent(".circleci/config.yml"),
      atomically: true,
      encoding: .utf8,
    )
    _ = try Scratch.script("echo '[]'", at: tools.appendingPathComponent("gh"))
    _ = try Scratch.script(
      """
      echo "$*" >> "\(calls.path)"
      case "$1" in
        version) \(harness.holdLine(until: gate)); echo 'circleci 1.11.0 (abc)' ;;
        *) echo '[]' ;;
      esac
      """,
      at: tools.appendingPathComponent("circleci"),
    )
    await harness.model.adoptServiceTools(on: tools.path)
    await harness.model.pollServices()

    try "".write(to: gate, atomically: true, encoding: .utf8)

    try await waitUntil {
      ((try? String(contentsOf: calls, encoding: .utf8)) ?? "").contains("run list")
    }
    #expect(((try? String(contentsOf: calls, encoding: .utf8)) ?? "").contains("run list"))
  }

  @Test func aToolGoneFromThePathDropsWhatItRead() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, _) = harness.connectServices()
    try await harness.addOrigin()
    let feat = try await harness.createWorktree(onBranch: "feat")
    try await harness.pushToGitHubOrigin(feat)
    host.answer(.success([.sample(number: 9, headBranch: "feat")]))
    await harness.model.refreshBranchScan(of: harness.project)
    await harness.model.refreshServices(ofProject: harness.project.id)

    await harness.model.adoptServiceTools(on: harness.root.path)

    #expect(harness.model.services(of: feat).pullRequest == nil)
    #expect(harness.model.remoteState.pullRequests.isEmpty)
  }

  @Test func aProviderTooOldToReadIsNeverAskedAndShowsNoPage() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (_, provider) = harness.connectServices()
    try harness.writeCIConfiguration()
    provider.refuseReads()

    await harness.model.checkToolsCanRead()
    await harness.model.refreshServices(ofProject: harness.project.id)

    #expect(provider.calls.isEmpty)
    #expect(!harness.model.showsCIPanelPage)
  }

  @Test func aProviderFoundTooOldTakesWhatItReadOffTheRows() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (_, provider) = harness.connectServices()
    try harness.writeCIConfiguration()
    await harness.model.refreshServices(ofProject: harness.project.id)
    #expect(harness.model.remoteState.ciRuns[harness.project.id] != nil)

    provider.refuseReads()
    await harness.model.checkToolsCanRead()

    #expect(harness.model.remoteState.ciRuns[harness.project.id] == nil)
  }

  @Test func aProviderFoundAbleToReadReadsItsRunsAndNotThePullRequestsAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, provider) = harness.connectServices()
    try harness.writeCIConfiguration()
    provider.refuseReads()
    await harness.model.checkToolsCanRead()
    await harness.model.refreshServices(ofProject: harness.project.id)

    provider.allowReads()
    await harness.model.checkToolsCanRead()
    try await waitUntil { provider.calls.contains("recent") }
    try #require(provider.calls.contains("recent"))
    await harness.model.remoteState.servicePoll?.value

    #expect(host.calls == ["list"])
  }

  @Test func aProviderFoundAbleToReadBeforeAnyListAnsweredReadsThePullRequestsToo() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (host, provider) = harness.connectServices()
    try harness.writeCIConfiguration()
    provider.refuseReads()
    await harness.model.checkToolsCanRead()

    provider.allowReads()
    await harness.model.checkToolsCanRead()
    try await waitUntil { provider.calls.contains("recent") && harness.servicesAreSettled() }

    #expect(host.calls == ["list"])
  }

  @Test func aProviderFoundAbleToReadInTheBackgroundLeavesItsProjectsDue() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (_, provider) = harness.connectServices()
    try harness.writeCIConfiguration()
    provider.refuseReads()
    await harness.model.checkToolsCanRead()
    await harness.model.refreshServices(ofProject: harness.project.id)
    harness.platform.isActive = false

    provider.allowReads()
    await harness.model.checkToolsCanRead()

    #expect(harness.model.remoteState.readLog.isDue(harness.project.id, at: .now))
  }
}
