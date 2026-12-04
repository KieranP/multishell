import AppKit
import MultishellAppCore
import MultishellCore
import WebKit

/// A rendered tab's web view: no page script, nothing kept on disk, and worktree and remote
/// images asked of the app. A click into it focuses its tab, as a text view's does.
final class RenderedPageView: WKWebView {
  /// One store for every page, kept in memory: a page keeps no cookies or cache.
  private static let dataStore = WKWebsiteDataStore.nonPersistent()

  var onFocus: () -> Void = {}

  init(
    fileImages: RenderedFileSchemeHandler,
    scrollHandler: any WKScriptMessageHandler,
    remoteImages: RenderedRemoteSchemeHandler = RenderedRemoteSchemeHandler(),
  ) {
    let configuration = WKWebViewConfiguration()
    configuration.websiteDataStore = Self.dataStore
    configuration.defaultWebpagePreferences.allowsContentJavaScript = false
    configuration.setURLSchemeHandler(fileImages, forURLScheme: RenderedFileURL.scheme)
    configuration.setURLSchemeHandler(remoteImages, forURLScheme: RenderedRemoteURL.scheme)
    configuration.userContentController.addUserScript(RenderedPageScript.userScript)
    configuration.userContentController.add(
      scrollHandler,
      contentWorld: RenderedPageScript.world,
      name: RenderedPageScript.scrollMessage,
    )
    super.init(frame: .zero, configuration: configuration)
    allowsBackForwardNavigationGestures = false
    // A force click's preview would load the link outside the page's policy.
    allowsLinkPreview = false
    allowsMagnification = true
    underPageBackgroundColor = .clear
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

  override func becomeFirstResponder() -> Bool {
    guard super.becomeFirstResponder() else { return false }
    onFocus()
    return true
  }

  /// The page's own text for find, `nil` where the page has none to give yet.
  func text() async -> String? {
    try? await callAsyncJavaScript(
      "return multishell.text()",
      contentWorld: RenderedPageScript.world,
    ) as? String
  }

  func paint(_ find: FindMatchesShown, reveals: Bool) async {
    _ = try? await callAsyncJavaScript(
      "multishell.paint(found, chosen, reveals)",
      arguments: [
        "found": find.matches.map { [$0.lowerBound, $0.upperBound] },
        "chosen": find.selected.map { $0 as Any } ?? NSNull(),
        "reveals": reveals,
      ],
      contentWorld: RenderedPageScript.world,
    )
  }

  func scroll(to offset: Double) async {
    _ = try? await callAsyncJavaScript(
      "window.scrollTo(0, offset)",
      arguments: ["offset": offset],
      contentWorld: RenderedPageScript.world,
    )
  }
}
