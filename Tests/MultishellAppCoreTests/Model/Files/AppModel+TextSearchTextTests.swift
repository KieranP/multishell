import Foundation
import MultishellCore
import MultishellGitKit
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelTextSearchTextTests {
  @Test func anExpressionGitRefusesIsSaidInPlaceOfTheEmptyText() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()

    try await harness.search(TextSearchQuery(text: "rate(", isRegularExpression: true), in: main)

    #expect(harness.model.textSearchState(of: main.id).results?.failure?.isEmpty == false)
    #expect(harness.model.textSearchEmptyText(of: main.id) == nil)
  }

  @Test func aRefusedExpressionCorrectedSaysSearchingNotGitsOldRefusal() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try await harness.search(TextSearchQuery(text: "rate(", isRegularExpression: true), in: main)
    try #require(harness.model.textSearchFailure(of: main.id) != nil)

    harness.model.updateTextSearch(of: main.id) { state in
      state.query = TextSearchQuery(text: "rate(a)", isRegularExpression: true)
      state.isSearching = true
    }

    #expect(harness.model.textSearchFailure(of: main.id) == nil)
    #expect(harness.model.textSearchEmptyText(of: main.id)?.title == t("text-search.searching"))
  }

  @Test func gitFailingWithNothingSaidIsToldInTheAppsOwnWords() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        *grep*) exit 2 ;;
      esac
      exit 0
      """,
      platform: harness.platform,
    )
    let main = try harness.showSearchPage(on: model)

    model.setTextSearchQuery(TextSearchQuery(text: "x"), in: main.id)

    try await waitUntil { !model.textSearchState(of: main.id).isSearching }
    #expect(model.textSearchFailure(of: main.id) == t("text-search.git-failed-silently", "2"))
  }

  @Test func nothingFoundSaysNoMatches() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()

    try await harness.search(TextSearchQuery(text: "absent-text-here"), in: main)

    #expect(harness.model.textSearchEmptyText(of: main.id)?.title == t("text-search.no-matches"))
    #expect(harness.model.textSearchFooter(of: main.id) == nil)
  }

  @Test func aRerunOfASearchThatFoundNothingStillSaysNoMatches() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try await harness.search(TextSearchQuery(text: "absent-text-here"), in: main)

    harness.model.rerunTextSearch(of: main.id)

    #expect(harness.model.textSearchEmptyText(of: main.id)?.title == t("text-search.no-matches"))
  }
}
