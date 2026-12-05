@testable import MultishellAppUI

extension GhosttyClipboardRequest {
  /// One byte, never a request libghostty can read: a test that could reach a
  /// reply checks first that none would be sent.
  nonisolated(unsafe) private static let placeholderHandle = UnsafeMutableRawPointer.allocate(
    byteCount: 1,
    alignment: 1,
  )

  init(wantsText: Bool = false, wantsList: Bool = false) {
    self.init(handle: Self.placeholderHandle, wantsText: wantsText, wantsList: wantsList)
  }
}
