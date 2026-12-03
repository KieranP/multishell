import Foundation
import MultishellRenderedPage
import TestScratch
import Testing
import WebKit

@testable import MultishellAppCore
@testable import MultishellAppUI
@testable import MultishellCore

@Suite(.serialized) @MainActor
struct RenderedPageViewTests {
  private let harness = ModelHarness()
  private let waiter = PageLoadWaiter()
  private let pageStyle = RenderedPageStyle.css(
    theme: .multishellDark,
    font: FileFont(family: nil, size: 13),
  )

  private func view(
    remoteImages: RemoteImageSchemeHandler = RemoteImageSchemeHandler()
  ) -> RenderedPageView {
    let worktree = harness.addPrimaryWorktree()
    return RenderedPageView(
      images: RenderedImageSchemeHandler(model: harness.model, worktreeID: worktree.id),
      scrollHandler: waiter,
      remoteImages: remoteImages,
    )
  }

  private func evaluate(_ script: String, on view: WKWebView) async throws -> Any? {
    try await view.callAsyncJavaScript(script, contentWorld: RenderedPageScript.world)
  }

  private func ranges(of word: String, in text: String) -> [Range<Int>] {
    var found: [Range<Int>] = []
    var searched = NSRange(location: 0, length: (text as NSString).length)
    while case let match = (text as NSString).range(of: word, range: searched),
      match.location != NSNotFound
    {
      found.append(match.location..<NSMaxRange(match))
      searched = NSRange(
        location: NSMaxRange(match),
        length: searched.upperBound - NSMaxRange(match),
      )
    }
    return found
  }

  @Test func theAppsScriptRunsWhileThePagesOwnDoesNot() async throws {
    let page = view()
    let html = """
      <p>alpha</p><script>document.body.dataset.ran = "script"</script>
      <img src="missing.png" onerror="document.body.dataset.ran = 'handler'">
      """

    await waiter.load(html, baseURL: RenderedFileURL.url(ofFileAt: "README.md"), on: page)

    #expect(await page.text()?.contains("alpha") == true)
    #expect(
      try await evaluate("return document.body.dataset.ran ?? 'none'", on: page) as? String
        == "none"
    )
  }

  @Test func findsMatchesArePaintedWithTheSelectedOneApart() async throws {
    let page = view()
    let html = RenderedPage.markdown("alpha beta alpha", style: "")
    await waiter.load(html, baseURL: RenderedFileURL.url(ofFileAt: "README.md"), on: page)
    let text = try #require(await page.text())
    let matches = ranges(of: "alpha", in: text)

    await page.paint(
      FindMatchesShown(text: "alpha", matches: matches, selected: 1, selectionMoves: 1),
      reveals: true,
    )

    let sizes = try await evaluate(
      """
      return [CSS.highlights.get("multishell-find").size,
        CSS.highlights.get("multishell-find-selected").size]
      """,
      on: page,
    )
    #expect(matches.count == 2)
    #expect(sizes as? [Int] == [1, 1])
  }

  @Test func aWorktreeImageIsDrawnAndOneLinkedFromOutsideIsNot() async throws {
    let page = view()
    let worktree = harness.project.path
    let svg = #"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#
    try svg.write(to: worktree.appending(path: "logo.svg"), atomically: true, encoding: .utf8)
    let outside = worktree.deletingLastPathComponent().appending(path: "outside-\(UUID()).svg")
    try svg.write(to: outside, atomically: true, encoding: .utf8)
    defer { try? FileManager.default.removeItem(at: outside) }
    try FileManager.default.createDirectory(
      at: worktree.appending(path: "docs"),
      withIntermediateDirectories: true,
    )
    try FileManager.default.createSymbolicLink(
      at: worktree.appending(path: "docs/linked.svg"),
      withDestinationURL: outside,
    )
    let html = "<img src=\"../logo.svg\"><img src=\"linked.svg\">"

    await waiter.load(html, baseURL: RenderedFileURL.url(ofFileAt: "docs/README.md"), on: page)

    let widths = try await evaluate(
      "return Array.from(document.images, (image) => image.naturalWidth)",
      on: page,
    )
    #expect(widths as? [Int] == [2, 0])
  }

  @Test func aRemoteImageIsDrawnFromItsHostAskedForNoPageOfTheWorktree() async throws {
    let server = try LoopbackHTTPServer()
    let port = try #require(try await server.start().port)
    defer { server.stop() }
    let client = PublicHTTPSClient(isAllowed: { _ in true }, usesTLS: false)
    let page = view(remoteImages: RemoteImageSchemeHandler(client: client))

    await waiter.load(
      RenderedPage.markdown("![b](https://127.0.0.1:\(port)/badge.svg)", style: ""),
      baseURL: RenderedFileURL.url(ofFileAt: "docs/README.md"),
      on: page,
    )

    let widths = try await evaluate(
      "return Array.from(document.images, (image) => image.naturalWidth)",
      on: page,
    )
    #expect(widths as? [Int] == [2])
    #expect(server.requests.count == 1)
    #expect(server.requests.allSatisfy { !$0.contains("README") })
  }

  @Test func anImageOnThisMacOrOverPlainHTTPIsNeverAsked() async throws {
    let server = try LoopbackHTTPServer()
    let address = try await server.start()
    defer { server.stop() }
    let port = try #require(address.port)
    let markdown = """
      ![a](https://127.0.0.1:\(port)/a.svg) ![b](https://localhost:\(port)/b.svg)
      ![c](https://user@127.0.0.1:\(port)/c.svg) ![d](\(address)d.svg)
      <div style="background: url(https://127.0.0.1:\(port)/e.svg)">e</div>
      """

    await waiter.load(
      RenderedPage.markdown(markdown, style: ""),
      baseURL: RenderedFileURL.url(ofFileAt: "README.md"),
      on: view(),
    )

    #expect(server.requests.isEmpty)
  }

  @Test func aSelectedMatchPastTheRightOfAWideCodeBlockIsScrolledIntoIt() async throws {
    let page = view()
    page.frame = NSRect(x: 0, y: 0, width: 400, height: 300)
    let window = OffscreenWindow.holding(page, deferred: false)
    let line = String(repeating: "x", count: 300) + " install"
    let style = "pre { overflow: auto; white-space: pre; }"
    let html = RenderedPage.markdown("```\n\(line)\n```", style: style)
    await waiter.load(html, baseURL: RenderedFileURL.url(ofFileAt: "README.md"), on: page)
    let text = try #require(await page.text())

    await page.paint(
      FindMatchesShown(
        text: "install",
        matches: ranges(of: "install", in: text),
        selected: 0,
        selectionMoves: 1,
      ),
      reveals: true,
    )

    let scrolled = try await evaluate("return document.querySelector('pre').scrollLeft", on: page)
    #expect((scrolled as? Int ?? 0) > 0)
    withExtendedLifetime(window) {}
  }

  @Test func aPageOffersNoLinkPreviewWhichWouldFetchTheLinkedPage() {
    #expect(!view().allowsLinkPreview)
  }

  @Test func aPageLoadedAgainDrawsAWorktreeImageAsItNowStands() async throws {
    let page = view()
    let flow = harness.project.path.appending(path: "flow.svg")
    let svg = { (size: Int) in
      #"<svg xmlns="http://www.w3.org/2000/svg" width="\#(size)" height="\#(size)"/>"#
    }
    try svg(2).write(to: flow, atomically: true, encoding: .utf8)
    let readme = RenderedFileURL.url(ofFileAt: "README.md")
    await waiter.load("<img src=\"flow.svg\">", baseURL: readme, on: page)

    try svg(3).write(to: flow, atomically: true, encoding: .utf8)
    await waiter.load("<p>saved</p><img src=\"flow.svg\">", baseURL: readme, on: page)

    let widths = try await evaluate(
      "return Array.from(document.images, (image) => image.naturalWidth)",
      on: page,
    )
    #expect(widths as? [Int] == [3])
  }

  @Test func anImageReachedThroughALinkIsTypedByTheFileItLeadsTo() async throws {
    let page = view()
    let worktree = harness.project.path
    let svg = #"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#
    try svg.write(to: worktree.appending(path: "mark.svg"), atomically: true, encoding: .utf8)
    try FileManager.default.createSymbolicLink(
      atPath: worktree.appending(path: "mark.png").path,
      withDestinationPath: "mark.svg",
    )

    await waiter.load(
      "<img src=\"mark.png\">",
      baseURL: RenderedFileURL.url(ofFileAt: "README.md"),
      on: page,
    )

    let widths = try await evaluate(
      "return Array.from(document.images, (image) => image.naturalWidth)",
      on: page,
    )
    #expect(widths as? [Int] == [2])
  }

  private func bounds(
    of selector: String,
    in html: String,
    ofFileAt path: String,
    pageWidth: Double,
  ) async throws -> (box: [Double], pageWidth: Double, pageHeight: Double) {
    let page = view()
    page.frame = NSRect(x: 0, y: 0, width: pageWidth, height: 300)
    let window = OffscreenWindow.holding(page, deferred: false)
    await waiter.load(html, baseURL: RenderedFileURL.url(ofFileAt: path), on: page)
    let measured = try await evaluate(
      """
      const element = document.querySelector('\(selector)');
      const box = element.getBoundingClientRect();
      return [box.left, box.top, box.right, box.bottom, innerWidth, innerHeight];
      """,
      on: page,
    )
    withExtendedLifetime(window) {}
    let numbers = try #require(measured as? [Double])
    return (Array(numbers.prefix(4)), numbers[4], numbers[5])
  }

  @Test(arguments: [(16.0, 16.0), (100.0, 10.0)])
  func anSVGSizedOnlyByItsViewBoxFitsThePageInItsOwnShape(
    viewBoxWidth: Double,
    viewBoxHeight: Double,
  ) async throws {
    let svg = """
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 \(viewBoxWidth) \(viewBoxHeight)"/>
      """

    let (box, width, height) = try await bounds(
      of: "img",
      in: RenderedPage.svg(svg, style: pageStyle),
      ofFileAt: "logo.svg",
      pageWidth: 600,
    )

    let (drawnWidth, drawnHeight) = (box[2] - box[0], box[3] - box[1])
    #expect(box[0] >= 0)
    #expect(box[1] >= 0)
    #expect(box[2] <= width)
    #expect(box[3] <= height)
    #expect(max(drawnWidth / width, drawnHeight / height) > 0.5)
    #expect(abs(drawnWidth / drawnHeight - viewBoxWidth / viewBoxHeight) < 0.05)
  }

  @Test func anSVGGivenOnlyAWidthIsDrawnAtIt() async throws {
    let svg =
      #"<svg xmlns="http://www.w3.org/2000/svg" width="200"><rect width="200" height="50"/></svg>"#

    let (box, _, _) = try await bounds(
      of: "img",
      in: RenderedPage.svg(svg, style: pageStyle),
      ofFileAt: "logo.svg",
      pageWidth: 600,
    )

    #expect(box[2] - box[0] == 200)
  }

  @Test func anSVGSmallerThanThePageKeepsItsOwnSize() async throws {
    let svg = #"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"/>"#

    let (box, _, _) = try await bounds(
      of: "img",
      in: RenderedPage.svg(svg, style: pageStyle),
      ofFileAt: "logo.svg",
      pageWidth: 600,
    )

    #expect(box[2] - box[0] == 40)
    #expect(box[3] - box[1] == 20)
  }

  @Test func aMarkdownPageWiderThanItsTextCentresIt() async throws {
    let (box, width, _) = try await bounds(
      of: "article",
      in: RenderedPage.markdown("Some text", style: pageStyle),
      ofFileAt: "README.md",
      pageWidth: 1400,
    )

    #expect(box[0] > 0)
    #expect(box[0] == width - box[2])
  }

  @Test func anSVGIsReadAsTheTextTheTabDecodedWhateverEncodingItDeclares() async throws {
    let page = view()
    page.frame = NSRect(x: 0, y: 0, width: 100, height: 100)
    let window = OffscreenWindow.holding(page, deferred: false)
    let svg = """
      <?xml version="1.0" encoding="ISO-8859-1"?>
      <svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
      <style>#caf\\E9 { fill: red }</style><rect id="café" width="40" height="40"/></svg>
      """
    await waiter.load(
      RenderedPage.svg(svg, style: "body { margin: 0 }"),
      baseURL: RenderedFileURL.url(ofFileAt: "logo.svg"),
      on: page,
    )

    let width = try await evaluate("return document.images[0].naturalWidth", on: page)
    let configuration = WKSnapshotConfiguration()
    configuration.rect = NSRect(x: 10, y: 10, width: 20, height: 20)
    let snapshot = try await page.takeSnapshot(configuration: configuration)
    let bitmap = try #require(snapshot.tiffRepresentation.flatMap(NSBitmapImageRep.init))
    let pixels = SRGBPixels(bitmap)
    let middle = try #require(pixels.color(x: pixels.width / 2, y: pixels.height / 2))

    #expect(width as? Int == 40)
    #expect(middle.redComponent > 0.9 && middle.blueComponent < 0.1)
    withExtendedLifetime(window) {}
  }
}
