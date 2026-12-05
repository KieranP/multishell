import Foundation
import MultishellCore

/// A rendered tab's page talking to the model: its text and scroll, its links and its
/// images; see Docs/design/files/rendered-tabs.md.
extension AppModel {
  /// The view's, once its page has loaded: the text find searches, in the page's order.
  /// A page torn down may still report; a tab gone or back on Source keeps nothing.
  public func noteRenderedText(_ text: String, of id: FileTab.ID) {
    guard isRenderedFileTab(id), renderedTexts[id] != text else { return }
    renderedTexts[id] = text
    rerunFileFind(in: id)
  }

  public func hasRenderedText(of id: FileTab.ID) -> Bool {
    renderedTexts[id] != nil
  }

  /// The view's, as its page scrolls; nothing redraws for it.
  public func noteRenderedScroll(_ offset: Double, of id: FileTab.ID) {
    guard isRenderedFileTab(id) else { return }
    renderedScrolls[id] = offset
  }

  public func renderedScroll(of id: FileTab.ID) -> Double {
    renderedScrolls[id] ?? 0
  }

  /// A click on a link in the page; a link within the page the view scrolls to itself.
  public func openRenderedLink(_ url: URL, in id: Worktree.ID) async {
    switch RenderedLink(url) {
    case .file(let path): await openFileAsTab(path, in: id)
    case .webPage(let page): platform.openWebPage(page)
    case .refused: platform.beep()
    }
  }

  /// An image the page asks for, `nil` where it may not be drawn; see `RenderedImageFile`.
  public func renderedImage(at path: String, in id: Worktree.ID) async -> RenderedImageFile? {
    guard let worktree = workspace.worktree(id)?.folder else { return nil }
    let platform = self.platform
    return await runOnDispatch {
      RenderedImageFile.read(at: path, in: worktree, opensAsImage: platform.opensAsImage)
    }
  }
}
