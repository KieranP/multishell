import Foundation
import MultishellCore
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelReviewAnchoringTests {
  @Test func aFileTabsReadMovesACommentWithTheLinesItQuotes() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    let comment = ReviewComment.sample(
      path: "README.md",
      lines: 1...1,
      quote: ["hello"],
      text: "Say more.",
    )
    harness.model.addReviewComment(comment, in: main.id)

    try harness.write("top\nhello\n", to: "README.md", in: main)
    harness.model.noteFileTabChanged(tab.id)

    try await waitUntil { harness.model.reviewComments(in: main.id).first?.lines == 2...2 }
    #expect(harness.model.reviewComments(in: main.id).first?.lines == 2...2)
  }

  @Test func aCommentQuotingALineCutForDisplayMovesWithIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    let long = String(repeating: "x", count: 12_000)
    try harness.write("hello\n\(long)\n", to: "README.md", in: main)
    harness.model.noteFileTabChanged(tab.id)
    _ = try await harness.rowsArrive(in: tab.id)
    let comment = ReviewComment.sample(
      path: "README.md",
      lines: 2...2,
      quote: [long],
      text: "Split this.",
    )
    harness.model.addReviewComment(comment, in: main.id)

    try harness.write("top\nhello\n\(long)\n", to: "README.md", in: main)
    harness.model.noteFileTabChanged(tab.id)

    try await waitUntil { harness.model.reviewComments(in: main.id).first?.lines != 2...2 }
    #expect(harness.model.reviewComments(in: main.id).first?.lines == 3...3)
  }
}
