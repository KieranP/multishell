import WebKit

/// Resumes once a page has loaded, its images included, or failed to, so a test fails rather
/// than hangs; ignores its scroll.
@MainActor
final class PageLoadWaiter: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
  private var waiting: CheckedContinuation<Void, Never>?

  func load(_ html: String, baseURL: URL, on view: WKWebView) async {
    view.navigationDelegate = self
    await withCheckedContinuation { continuation in
      waiting = continuation
      view.loadHTMLString(html, baseURL: baseURL)
    }
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation?) {
    stopWaiting()
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation?, withError error: any Error)
  {
    stopWaiting()
  }

  func webView(
    _ webView: WKWebView,
    didFailProvisionalNavigation navigation: WKNavigation?,
    withError error: any Error,
  ) {
    stopWaiting()
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    stopWaiting()
  }

  private func stopWaiting() {
    waiting?.resume()
    waiting = nil
  }

  func userContentController(
    _ controller: WKUserContentController,
    didReceive message: WKScriptMessage,
  ) {}
}
