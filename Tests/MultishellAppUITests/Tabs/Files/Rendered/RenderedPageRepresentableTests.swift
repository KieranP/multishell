import Foundation
import MultishellRenderedPage
import TestScratch
import Testing
import WebKit

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite(.serialized) @MainActor
struct RenderedPageRepresentableTests {
  private let harness = ModelHarness()

  @Test func aPageTakenDownStopsTheRemoteImagesItWasStillFetching() async throws {
    let server = try LoopbackHTTPServer()
    let port = try #require(try await server.start().port)
    defer { server.stop() }
    let worktree = harness.addPrimaryWorktree()
    let tab = try #require(harness.store.openFileTab(path: "README.md", in: worktree.id))
    let coordinator = RenderedPageCoordinator(model: harness.model, tab: tab)
    let client = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false)
    let page = RenderedPageView(
      fileImages: RenderedFileSchemeHandler(model: harness.model, worktreeID: worktree.id),
      scrollHandler: coordinator,
      remoteImages: RenderedRemoteSchemeHandler(client: client),
    )
    page.loadHTMLString(
      RenderedPage.markdown("![s](https://127.0.0.1:\(port)/stalled)", style: ""),
      baseURL: RenderedFileURL.url(ofFileAt: "README.md"),
    )
    try await waitUntil { server.requests.count == 1 }

    RenderedPageRepresentable.dismantleNSView(page, coordinator: coordinator)
    try await waitUntil { server.stallsClosedByClient == 1 }

    #expect(server.stallsClosedByClient == 1)
  }
}
