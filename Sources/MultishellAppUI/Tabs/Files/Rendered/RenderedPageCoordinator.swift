import Foundation
import MultishellAppCore
import MultishellCore
import MultishellRenderedPage
import WebKit

/// Loads a rendered tab's page, decides where its links go, reports its text and scroll to
/// the model and paints the model's find on it; see Docs/design/files/rendered-tabs.md.
@MainActor
final class RenderedPageCoordinator: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
  private weak var model: AppModel?
  private let tab: FileTab
  private let pageURL: URL
  private var shownSource: RenderedPageSource?
  private var building: Task<Void, Never>?
  private var loadedHTML: String?
  /// Loads asked for and not yet let through, the only navigations not from a click: a
  /// second load can start before the first is asked about.
  private var ownLoadsAwaited = 0
  private var isLoaded = false
  private var isReportingText = false
  private let paintedFind: PaintedFindMatches
  private var hasPaintedSinceLoad = false

  init(model: AppModel, tab: FileTab) {
    self.model = model
    self.tab = tab
    pageURL = RenderedFileURL.url(ofFileAt: tab.path)
    paintedFind = PaintedFindMatches(resuming: model.fileFindShown(of: tab.id))
  }

  func cancelBuilding() {
    building?.cancel()
  }

  /// Builds the page off the main actor and loads it where the file or its look changed;
  /// a page kept reports its text again where the model let it go.
  func show(_ source: RenderedPageSource, on view: RenderedPageView) {
    let isSamePage = source == shownSource
    // The newest rows, so the next update compares them without joining the text.
    shownSource = source
    guard !isSamePage else {
      reportTextIfDropped(on: view)
      return
    }
    building?.cancel()
    // The old page stays up while the new one builds, its text no longer the file's.
    isLoaded = false
    let style = RenderedPageStyle.css(theme: source.theme, font: source.font)
    let (kind, rows, tabID) = (source.kind, source.rows, tab.id)
    building = Task { [weak self, weak view, weak model] in
      let (html, cost) = await runOnDispatch {
        var html = ""
        let cost = ContinuousClock().measure {
          html =
            switch kind {
            case .markdown: RenderedPage.markdown(rows.textOnDisk, style: style)
            case .svg: RenderedPage.svg(rows.textOnDisk, style: style)
            }
        }
        return (html, cost)
      }
      guard !Task.isCancelled, let self, let view else { return }
      // The page stands in for the rows a source view would highlight, so it paces the reads.
      model?.noteFileTabHighlighted(tabID, cost: cost)
      load(html, on: view)
    }
  }

  private func load(_ html: String, on view: WKWebView) {
    loadedHTML = html
    isLoaded = false
    ownLoadsAwaited += 1
    view.loadHTMLString(html, baseURL: pageURL)
  }

  /// Waits for the page's text to reach the model, which decides the matches: a find painted
  /// before would count as shown, and the matches then found would not be scrolled to.
  func paint(_ find: FindMatchesShown, on view: RenderedPageView) {
    guard isLoaded, model?.hasRenderedText(of: tab.id) == true else { return }
    let shown = paintedFind.paint(find, textChanged: !hasPaintedSinceLoad) { previous, _ in
      let reveals = find.movesSelection(from: previous)
      Task { await view.paint(find, reveals: reveals) }
    }
    hasPaintedSinceLoad = true
    if let shown { model?.noteFileFindShown(shown, of: tab.id) }
  }

  func webView(
    _ webView: WKWebView,
    decidePolicyFor action: WKNavigationAction,
    decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void,
  ) {
    decisionHandler(policy(for: action))
  }

  private func policy(for action: WKNavigationAction) -> WKNavigationActionPolicy {
    let navigation = RenderedNavigation(
      url: action.request.url,
      isClick: action.navigationType == .linkActivated,
      opensNewWindow: action.targetFrame == nil,
      page: pageURL,
      awaitsOwnLoad: ownLoadsAwaited > 0,
    )
    switch navigation {
    case .scrollWithinPage:
      return .allow

    case .openLink(let url):
      let worktreeID = tab.worktreeID
      Task { [weak model] in await model?.openRenderedLink(url, in: worktreeID) }
      return .cancel

    case .loadOwnPage:
      ownLoadsAwaited -= 1
      return .allow

    case .cancel:
      return .cancel
    }
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation?) {
    guard let view = webView as? RenderedPageView, !isLoaded else { return }
    isLoaded = true
    hasPaintedSinceLoad = false
    isReportingText = true
    let offset = model?.renderedScroll(of: tab.id) ?? 0
    Task { [weak self] in
      await view.scroll(to: offset)
      await self?.reportText(on: view)
    }
  }

  /// The model dropped the text while the page stayed: Source and Rendered both set
  /// before SwiftUI redrew, so the same view is updated rather than rebuilt.
  private func reportTextIfDropped(on view: RenderedPageView) {
    guard isLoaded, !isReportingText, let model, !model.hasRenderedText(of: tab.id) else {
      return
    }
    isReportingText = true
    Task { [weak self] in await self?.reportText(on: view) }
  }

  private func reportText(on view: RenderedPageView) async {
    defer { isReportingText = false }
    guard let text = await view.text(), let model else { return }
    model.noteRenderedText(text, of: tab.id)
    paint(model.fileFindMatchesShown(of: tab.id), on: view)
  }

  /// WebKit's page process was ended, by memory pressure or a crash: the same page again.
  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    guard let loadedHTML else { return }
    load(loadedHTML, on: webView)
  }

  func userContentController(
    _ controller: WKUserContentController,
    didReceive message: WKScriptMessage,
  ) {
    guard let offset = message.body as? Double else { return }
    model?.noteRenderedScroll(offset, of: tab.id)
  }
}
