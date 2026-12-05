import Foundation
import MultishellCore

/// A worktree image a rendered Markdown page draws, under an image tab's cap and the
/// same link check as every read of a worktree file (files/file-tabs.md).
public struct RenderedImageFile: Sendable {
  /// For any image a page draws, a worktree file or a remote reply, as for an image tab.
  public static let sizeLimit = FileTabImageReader.sizeLimit

  public let bytes: Data
  /// Where a link led, whose name types the image: a `.png` link may lead to an SVG.
  public let resolvedPath: String

  /// Blocking: callers run it through `runOnDispatch`. `nil` for a path leading out of
  /// the worktree, a file past the cap, or one whose name types it as no image.
  static func read(at path: String, in worktree: URL, opensAsImage: (URL) -> Bool) -> Self? {
    guard FileTab.isContained(path), let resolved = WorktreeLinkTarget.path(of: path, in: worktree)
    else { return nil }
    let url = worktree.appending(path: resolved)
    let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
    guard values?.isRegularFile == true,
      (values?.fileSize ?? .max) <= sizeLimit,
      opensAsImage(url) || RenderedFileKind(path: resolved) == .svg,
      let bytes = try? Data(contentsOf: url), bytes.count <= sizeLimit
    else { return nil }
    return Self(bytes: bytes, resolvedPath: resolved)
  }
}
