import AppKit
import Foundation
import TestScratch
import Testing
import WebKit

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite(.serialized) @MainActor
struct RenderedPageCoordinatorTests {
  private let harness = ModelHarness()

  private func rows(_ text: String) -> FileTabRows {
    let lines = text.split(separator: "\n", omittingEmptySubsequences: false).enumerated().map {
      index,
      line in
      DiffLine(kind: .context, oldNumber: index + 1, newNumber: index + 1, text: String(line))
    }
    return FileTabRows(lines: lines, marksStaging: false)
  }

  private func evaluate(_ script: String, on view: WKWebView) async throws -> Any? {
    try await view.callAsyncJavaScript(script, contentWorld: RenderedPageScript.world)
  }

  private func page(of tab: FileTab) -> (RenderedPageCoordinator, RenderedPageView, NSWindow) {
    let coordinator = RenderedPageCoordinator(model: harness.model, tab: tab)
    let view = RenderedPageView(
      images: RenderedImageSchemeHandler(model: harness.model, worktreeID: tab.worktreeID),
      scrollHandler: coordinator,
    )
    view.frame = NSRect(x: 0, y: 0, width: 400, height: 300)
    view.navigationDelegate = coordinator
    return (coordinator, view, OffscreenWindow.holding(view, deferred: false))
  }

  private func renderedTab(reading text: String) throws -> FileTab {
    let worktree = harness.addPrimaryWorktree()
    let tab = try #require(harness.store.openFileTab(path: "README.md", in: worktree.id))
    harness.model.fileTabReadings[tab.id] = FileTabReading(
      content: .text(rows(text)),
      isFileGone: false,
    )
    harness.model.setFileTabRendering(.rendered)
    return tab
  }

  private func source(_ text: String) -> RenderedPageSource {
    RenderedPageSource(
      kind: .markdown,
      rows: rows(text),
      theme: .multishellDark,
      font: harness.model.fileFont,
    )
  }

  private func paintedMatchCount(on view: WKWebView) async throws -> Int {
    let count = try await evaluate(
      """
      return ['multishell-find', 'multishell-find-selected']
        .reduce((sum, name) => sum + (CSS.highlights.get(name)?.size ?? 0), 0)
      """,
      on: view,
    )
    return (count as? Int) ?? 0
  }

  @Test func thePageLoadsReportsItsTextAndAHeadingLinkScrollsWithinIt() async throws {
    let filler = String(repeating: "filler\n\n", count: 200)
    let text = "[down](#far-below)\n\n\(filler)## Far below\n"
    let tab = try renderedTab(reading: text)
    let (coordinator, view, window) = page(of: tab)

    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }
    _ = try await evaluate("document.querySelector('a[href=\"#far-below\"]').click()", on: view)
    try await waitUntil { harness.model.renderedScroll(of: tab.id) > 0 }

    #expect(
      harness.model.renderedTexts[tab.id]?.trimmingCharacters(in: .whitespacesAndNewlines)
        .hasPrefix("down") == true
    )
    #expect(harness.model.renderedScroll(of: tab.id) > 0)
    #expect(view.url?.fragment() == "far-below")
    #expect(view.url.flatMap(RenderedFileURL.path) == "README.md")
    withExtendedLifetime(window) {}
  }

  @Test func buildingThePagePacesTheTabsNextReadAsHighlightingItsRowsWould() async throws {
    let text = String(repeating: "```swift\nlet a = 1\n```\n\n", count: 200)
    let tab = try renderedTab(reading: text)
    harness.model.fileTabReadLog.begin(tab.id)
    _ = harness.model.fileTabReadLog.finish(tab.id, cost: .zero)
    let dueOnTheReadAlone = try #require(harness.model.fileTabReadLog.nextDue(tab.id))
    let (coordinator, view, window) = page(of: tab)

    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }

    #expect(try #require(harness.model.fileTabReadLog.nextDue(tab.id)) > dueOnTheReadAlone)
    withExtendedLifetime(window) {}
  }

  @Test func aPageLoadedUnderAnOpenFindPaintsTheMatchesFoundInItsText() async throws {
    let text = "install it\n\nthen install more\n"
    let tab = try renderedTab(reading: text)
    harness.model.openFind(on: "install", in: tab.id)
    let (coordinator, view, window) = page(of: tab)

    coordinator.paint(harness.model.fileFindMatchesShown(of: tab.id), on: view)
    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }
    var painted = 0
    for _ in 0..<100 where painted == 0 {
      painted = try await paintedMatchCount(on: view)
      try await Task.sleep(for: .milliseconds(50))
    }

    #expect(harness.model.fileFindMatches(of: tab.id).count == 2)
    #expect(painted == 2)
    withExtendedLifetime(window) {}
  }

  @Test func aFindStartedBeforeThePageReportedScrollsToItsMatchEvenIfPaintedWhileWaiting()
    async throws
  {
    let filler = String(repeating: "filler\n\n", count: 200)
    let text = "\(filler)install here\n"
    let tab = try renderedTab(reading: text)
    harness.model.openFind(on: "install", in: tab.id)
    let (coordinator, view, window) = page(of: tab)

    coordinator.show(source(text), on: view)
    for _ in 0..<2000 where harness.model.renderedTexts[tab.id] == nil {
      coordinator.paint(harness.model.fileFindMatchesShown(of: tab.id), on: view)
      try await Task.sleep(for: .milliseconds(1))
    }
    var scrolled = 0
    for _ in 0..<40 where scrolled == 0 {
      try await Task.sleep(for: .milliseconds(50))
      scrolled = try await evaluate("return Math.round(window.scrollY)", on: view) as? Int ?? 0
    }

    #expect(harness.model.fileFindMatches(of: tab.id).count == 1)
    #expect(scrolled > 0)
    withExtendedLifetime(window) {}
  }

  @Test func aPhraseWrappedOntoTheNextSourceLineIsFoundOnThePage() async throws {
    let text = "Find searches the page's\ntext in the model\n"
    let tab = try renderedTab(reading: text)
    harness.model.openFind(on: "page's text", in: tab.id)
    let (coordinator, view, window) = page(of: tab)

    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }

    #expect(harness.model.fileFindMatches(of: tab.id).count == 1)
    withExtendedLifetime(window) {}
  }

  @Test func aPageStillBuildingReportsNoTextOfThePageBeforeIt() async throws {
    let tab = try renderedTab(reading: "old words\n")
    let (coordinator, view, window) = page(of: tab)
    coordinator.show(source("old words\n"), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }
    let newText = String(repeating: "```swift\nlet new = 1\n```\n\n", count: 400)

    harness.model.renderedTexts[tab.id] = nil
    coordinator.show(source(newText), on: view)
    coordinator.show(source(newText), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }

    #expect(harness.model.renderedTexts[tab.id]?.contains("old words") == false)
    withExtendedLifetime(window) {}
  }

  @Test func anotherPageLoadedOverItAfterTwoReloadsInARowIsRefused() async throws {
    let tab = try renderedTab(reading: "# Title\n")
    let (coordinator, view, window) = page(of: tab)
    coordinator.show(source("# Title\n"), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }
    harness.model.renderedTexts[tab.id] = nil

    coordinator.webViewWebContentProcessDidTerminate(view)
    coordinator.webViewWebContentProcessDidTerminate(view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }
    view.load(URLRequest(url: try #require(URL(string: "data:text/html,dropped"))))
    try await waitUntil({ !view.isLoading }, seconds: 2)

    #expect(view.url.flatMap(RenderedFileURL.path) == "README.md")
    #expect(await view.text()?.contains("dropped") == false)
    withExtendedLifetime(window) {}
  }

  @Test func aPageKeptThroughASwitchToSourceAndBackReportsItsTextAgain() async throws {
    let text = "install it\n"
    let tab = try renderedTab(reading: text)
    let (coordinator, view, window) = page(of: tab)
    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }

    harness.model.setFileTabRendering(.source)
    harness.model.setFileTabRendering(.rendered)
    coordinator.show(source(text), on: view)
    try await waitUntil { harness.model.renderedTexts[tab.id] != nil }

    #expect(harness.model.renderedTexts[tab.id] != nil)
    withExtendedLifetime(window) {}
  }
}
