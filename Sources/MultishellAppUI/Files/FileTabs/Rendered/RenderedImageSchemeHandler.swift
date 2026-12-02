import Foundation
import MultishellAppCore
import MultishellCore
import UniformTypeIdentifiers
import WebKit

/// Answers a rendered page's requests for worktree images through the model, which reads
/// only images inside the worktree and under the image tabs' cap; the page reads no disk.
@MainActor
final class RenderedImageSchemeHandler: NSObject, WKURLSchemeHandler {
  private weak var model: AppModel?
  private let worktreeID: Worktree.ID
  /// Tasks WebKit has stopped, which must hear nothing more: answering one raises.
  private var stopped: Set<ObjectIdentifier> = []

  init(model: AppModel, worktreeID: Worktree.ID) {
    self.model = model
    self.worktreeID = worktreeID
  }

  func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
    let id = ObjectIdentifier(task)
    guard let url = task.request.url, let path = RenderedFileURL.path(of: url), let model else {
      task.didFailWithError(RenderedImageRefused())
      return
    }
    Task { [worktreeID] in
      let image = await model.renderedImage(at: path, in: worktreeID)
      guard stopped.remove(id) == nil else { return }
      guard let image else {
        task.didFailWithError(RenderedImageRefused())
        return
      }
      let pathExtension = (image.resolvedPath as NSString).pathExtension
      let type = UTType(filenameExtension: pathExtension)?.preferredMIMEType
      // WebKit's memory cache would show the old image on a page loaded after a save.
      let headers = [
        "Content-Type": type ?? "application/octet-stream",
        "Content-Length": String(image.bytes.count),
        "Cache-Control": "no-store",
      ]
      guard
        let response = HTTPURLResponse(
          url: url,
          statusCode: 200,
          httpVersion: "HTTP/1.1",
          headerFields: headers,
        )
      else {
        task.didFailWithError(RenderedImageRefused())
        return
      }
      task.didReceive(response)
      task.didReceive(image.bytes)
      task.didFinish()
    }
  }

  func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
    stopped.insert(ObjectIdentifier(task))
  }
}
