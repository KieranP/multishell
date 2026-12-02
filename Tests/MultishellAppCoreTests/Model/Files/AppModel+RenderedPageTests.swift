import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite(.serialized) @MainActor
struct AppModelRenderedPageTests {
  @Test func aLinkOpensAWebPageInTheBrowserAWorktreeFileInATabAndBeepsOtherwise() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    try "api\n".write(to: main.path.appending(path: "api.md"), atomically: true, encoding: .utf8)
    harness.model.select(main)
    let web = try #require(URL(string: "https://example.com"))

    await harness.model.openRenderedLink(web, in: main.id)
    await harness.model.openRenderedLink(RenderedFileURL.url(ofFileAt: "api.md"), in: main.id)
    await harness.model.openRenderedLink(try #require(URL(string: "mailto:a@b.c")), in: main.id)

    #expect(harness.platform.openedWebPages == [web])
    #expect(harness.model.workspace.fileTabs.map(\.path) == ["api.md"])
    #expect(harness.platform.beeps == 1)
  }

  @Test func aHiddenRenderedTabLetsGoOfItsTextButKeepsItsScroll() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    try "plain\n".write(
      to: main.path.appending(path: "notes.txt"),
      atomically: true,
      encoding: .utf8,
    )
    let (readme, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: readme.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.noteRenderedText("Title", of: readme.id)
    harness.model.noteRenderedScroll(120, of: readme.id)

    _ = try harness.openFileTab("notes.txt")
    harness.model.releaseHiddenFileTabs()

    #expect(harness.model.renderedTexts[readme.id] == nil)
    #expect(harness.model.renderedScroll(of: readme.id) == 120)
  }

  @Test func aPageWhoseFileTurnsBinaryLetsGoOfItsTextAsTheTabStopsRendering() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.noteRenderedText("foo foo foo", of: tab.id)

    try Data([0, 1, 2]).write(to: main.path.appending(path: "README.md"))
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil { !harness.model.isRendered(tab) }

    #expect(harness.model.renderedTexts[tab.id] == nil)
  }

  @Test func theFindCountWaitsForAPagesTextAsTheCommandLinesDoes() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.openFind(on: "title", in: tab.id)

    let whileLoading = harness.model.findMatchCount(of: tab.id)
    harness.model.noteRenderedText("Title", of: tab.id)

    #expect(whileLoading == nil)
    #expect(harness.model.findMatchCount(of: tab.id)?.total == 1)
  }

  @Test func aPageReportingNoMatchRedrawsTheBarToCountNone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.openFind(on: "absent", in: tab.id)
    let redrawn = AtomicFlag()

    withObservationTracking {
      _ = harness.model.findMatchCount(of: tab.id)
    } onChange: {
      redrawn.raise()
    }
    harness.model.noteRenderedText("Title", of: tab.id)

    #expect(redrawn.raised)
    #expect(harness.model.findMatchCount(of: tab.id)?.total == 0)
  }

  @Test func aTabThatStartsRenderingOnAReadDropsWhatItsSourceViewNoted() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    let readme = main.path.appending(path: "README.md")
    try Data([0, 1, 2]).write(to: readme)
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil { !harness.model.isRendered(tab) }
    harness.model.noteFileTabSelection("Title", of: tab.id)

    try "# Title\n".write(to: readme, atomically: true, encoding: .utf8)
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil { harness.model.isRendered(tab) }

    #expect(harness.model.fileTabSelections[tab.id] == nil)
  }

  @Test func aReReadOfNewTextCountsNothingUntilTheNewPageReports() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.openFind(on: "retry", in: tab.id)
    harness.model.noteRenderedText("Title", of: tab.id)

    let readme = main.path.appending(path: "README.md")
    try "# Title\n\nretry\n".write(to: readme, atomically: true, encoding: .utf8)
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil {
      guard case .text(let rows) = harness.model.fileTabReadings[tab.id]?.content else {
        return false
      }
      return rows.textOnDisk.contains("retry")
    }

    #expect(!harness.model.hasRenderedText(of: tab.id))
    #expect(harness.model.findMatchCount(of: tab.id) == nil)
  }

  @Test func aReportLandingAfterItsTabWasHiddenAndLetGoIsDropped() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.newShellTab()
    try #require(harness.model.fileTabReadings[tab.id]?.content.isReleased == true)

    harness.model.noteRenderedText("Title", of: tab.id)

    #expect(!harness.model.hasRenderedText(of: tab.id))
  }

  @Test func aRenderedTabShownAgainKeepsItsSelectedMatch() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.setFileTabRendering(.rendered)
    harness.model.showFind()
    harness.model.setFindText("a", of: tab.id)
    harness.model.noteRenderedText("a1 a2 a3", of: tab.id)
    harness.model.findNext(in: tab.id)
    try #require(harness.model.selectedFileFindMatch(of: tab.id) == 1)
    harness.model.newShellTab()

    harness.model.activateTab(tab.id)
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.noteRenderedText("a1 a2 a3", of: tab.id)

    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func aRenderedTabHiddenWhileARereadRunsKeepsItsSelectedMatch() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    try await waitUntil { harness.model.pendingFileTabReads[tab.id] == nil }
    harness.model.setFileTabRendering(.rendered)
    harness.model.showFind()
    harness.model.setFindText("a", of: tab.id)
    harness.model.noteRenderedText("a1 a2 a3", of: tab.id)
    harness.model.findNext(in: tab.id)
    try #require(harness.model.selectedFileFindMatch(of: tab.id) == 1)
    let readme = main.path.appending(path: "README.md")
    try "a1 a2 a3\n".write(to: readme, atomically: true, encoding: .utf8)

    harness.model.noteFileTabChanged(tab.id)
    await harness.readBegins(in: tab.id)
    harness.model.newShellTab()
    try await waitUntil { !harness.model.fileTabReadLog.isReading(tab.id) }
    harness.model.activateTab(tab.id)
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.noteRenderedText("a1 a2 a3", of: tab.id)

    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func aSourceTabThatComesBackRenderedWhileHiddenDropsItsSourceSelection() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    let readme = main.path.appending(path: "README.md")
    let text = try String(contentsOf: readme, encoding: .utf8)
    try FileManager.default.removeItem(at: readme)
    harness.model.setFileTabRendering(.rendered)
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    try #require(!harness.model.isRendered(tab))
    harness.model.noteFileTabSelection("Title", of: tab.id)
    harness.model.newShellTab()

    try text.write(to: readme, atomically: true, encoding: .utf8)
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil { !harness.model.isFileGone(of: tab.id) }
    harness.model.activateTab(tab.id)
    try await waitUntil { harness.model.isRendered(tab) }

    #expect(harness.model.fileTabSelections[tab.id] == nil)
  }

  @Test func aCommentPickedOnAPageWhoseFileWasDeletedIsRevealedInItsSourceRows() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    let rows = try #require(await harness.rowsArrive(in: tab.id))
    harness.model.setFileTabRendering(.rendered)
    harness.model.newShellTab()
    try #require(harness.model.fileTabReadings[tab.id]?.content.isReleased == true)
    try FileManager.default.removeItem(at: main.path.appending(path: "README.md"))
    let comment = ReviewComment.sample(
      path: "README.md",
      lines: 1...1,
      quote: [rows.lines[0].text],
    )
    harness.model.addReviewComment(comment, in: main.id)

    await harness.model.selectReviewComment(comment.id, in: main.id)
    try await waitUntil {
      harness.model.holdsContent(tab.id) && !harness.model.fileTabReadLog.isReading(tab.id)
    }

    #expect(!harness.model.isRendered(tab))
    #expect(harness.model.takeReviewCardReveal(tab.id) == .comment(comment.id))
  }

  @Test func aClosedTabsPageKeepsNothingNorDoesALateReport() throws {
    let harness = Harness()
    let tab = harness.openFileTab()
    let rows = FileTabRows(
      lines: [DiffLine(kind: .context, oldNumber: 1, newNumber: 1, text: "# Title")],
      marksStaging: true,
    )
    harness.model.fileTabReadings[tab.id] = FileTabReading(content: .text(rows), isFileGone: false)
    harness.model.setFileTabRendering(.rendered)
    harness.model.noteRenderedText("Title", of: tab.id)
    harness.model.noteRenderedScroll(40, of: tab.id)
    try #require(harness.model.hasRenderedText(of: tab.id))
    try #require(harness.model.renderedScroll(of: tab.id) == 40)

    harness.model.closeTab(tab.id)
    harness.model.noteRenderedText("Title", of: tab.id)
    harness.model.noteRenderedScroll(80, of: tab.id)

    #expect(harness.model.renderedTexts.isEmpty)
    #expect(harness.model.renderedScrolls.isEmpty)
  }
}
