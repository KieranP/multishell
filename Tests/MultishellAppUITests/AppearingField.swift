import AppKit
import SwiftUI
import Testing

/// A view swapped into a window whose keyboard another view holds, as a bar comes in under
/// a key press. Waits by `await`: a run loop spun in a main-actor test runs none of its tasks.
@MainActor
enum AppearingField {
  /// Whether `content`'s first field takes the keyboard within `turns` of the main actor
  /// once it replaces an empty view. Not seconds: other tests hold the main thread.
  static func takesKeyboard(
    appearing content: some View,
    within turns: Int,
    size: CGSize = CGSize(width: 400, height: 80),
  ) async throws -> Bool {
    let host = NSHostingView(rootView: AnyView(Color.clear))
    host.frame = NSRect(origin: .zero, size: size)
    let pane = KeyboardTakingView(
      frame: NSRect(x: 0, y: size.height, width: size.width, height: 60)
    )
    let container = NSView(
      frame: NSRect(x: 0, y: 0, width: size.width, height: size.height + 60)
    )
    container.addSubview(host)
    container.addSubview(pane)
    let window = OffscreenWindow.holding(container, deferred: false)
    defer { withExtendedLifetime(window) {} }
    OffscreenWindow.settle(within: 0.1)
    #expect(window.makeFirstResponder(pane))
    host.rootView = AnyView(content)
    OffscreenWindow.settle(within: 0.1)
    let editable = host.descendants(of: NSTextField.self).filter(\.isEditable)
    let field = try #require(editable.first)
    // Took, not holds: another test's window taking the keyboard moves SwiftUI's focus
    // out of this one, no window being key. KVO calls back on the main thread.
    nonisolated(unsafe) var tookKeyboard = field.currentEditor() != nil
    let fieldID = ObjectIdentifier(field)
    let watch = window.observe(\.firstResponder) { window, _ in
      if window.firstResponder.map(ObjectIdentifier.init) == fieldID { tookKeyboard = true }
    }
    defer { watch.invalidate() }
    for _ in 0..<turns where !tookKeyboard {
      try await Task.sleep(for: .milliseconds(10))
      OffscreenWindow.settle(within: 0.01)
    }
    return tookKeyboard
  }
}
