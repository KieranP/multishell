import WebKit

@testable import MultishellAppUI

extension WKWebView {
  /// Runs `script` in the world the page's own script runs in, where its marks are seen.
  func evaluateInRenderedPageWorld(_ script: String) async throws -> Any? {
    try await callAsyncJavaScript(script, contentWorld: RenderedPageScript.world)
  }
}
