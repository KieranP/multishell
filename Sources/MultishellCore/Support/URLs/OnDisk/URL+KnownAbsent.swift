import Foundation

extension URL {
  /// Only where `stat` says nothing is there: a folder that cannot be searched hides
  /// the file in it, which `fileExists` reads as gone. Follows a link, as that does.
  public var isKnownAbsent: Bool {
    var info = stat()
    guard stat(path, &info) != 0 else { return false }
    return errno == ENOENT || errno == ENOTDIR
  }
}
