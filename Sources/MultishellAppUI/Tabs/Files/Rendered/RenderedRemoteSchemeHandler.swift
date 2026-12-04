import Foundation
import MultishellAppCore
import WebKit

/// Answers a rendered page's requests for remote images, which the page names under the
/// app's scheme: WebKit hands no `https:` load to the app.
@MainActor
final class RenderedRemoteSchemeHandler: NSObject, WKURLSchemeHandler {
  private let client: PublicHTTPSClient
  /// Fetches WebKit has not stopped; a stopped one must hear nothing more.
  private var running: [ObjectIdentifier: Task<Void, Never>] = [:]

  init(client: PublicHTTPSClient = PublicHTTPSClient()) {
    self.client = client
  }

  func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
    let id = ObjectIdentifier(task)
    guard let url = task.request.url, let webAddress = RenderedRemoteURL.webAddress(of: url) else {
      task.didFailWithError(RenderedImageRefused())
      return
    }
    running[id] = Task { [client] in
      let reply = try? await client.get(
        webAddress,
        accepting: RenderedRemoteImage.mediaRange,
        byteLimit: RenderedImageFile.sizeLimit,
      )
      guard running.removeValue(forKey: id) != nil else { return }
      guard let reply, let image = RenderedRemoteImage(reply) else {
        task.didFailWithError(RenderedImageRefused())
        return
      }
      task.didReceive(
        URLResponse(
          url: url,
          mimeType: image.mimeType,
          expectedContentLength: image.bytes.count,
          textEncodingName: nil,
        )
      )
      task.didReceive(image.bytes)
      task.didFinish()
    }
  }

  func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
    running.removeValue(forKey: ObjectIdentifier(task))?.cancel()
  }
}
