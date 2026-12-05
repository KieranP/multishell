import Foundation
import GhosttyKit
import Testing

@testable import MultishellAppUI

@Suite
@MainActor
struct GhosttyRuntimeCallbacksTests {
  private let ticker = GhosttyTicker()

  @Test func aClipboardReadOffTheMainThreadIsAnsweredUnavailableRatherThanStarted() async {
    let result = await Task.detached { () -> ghostty_clipboard_read_result_e? in
      // Never dereferenced: the thread is checked first.
      guard let view = UnsafeMutableRawPointer(bitPattern: 1),
        let mimes = UnsafePointer<UnsafePointer<CChar>>(bitPattern: 8)
      else { return nil }
      let read = GhosttyRuntimeCallbacks.runtimeConfig(waking: view).read_clipboard_cb
      return read(view, GHOSTTY_CLIPBOARD_STANDARD, view, mimes, 0, false)
    }.value
    #expect(result == GHOSTTY_CLIPBOARD_READ_UNAVAILABLE)
  }

  @Test func aClipboardReadWithNoSurfaceIsAnsweredUnavailable() throws {
    let read = GhosttyRuntimeCallbacks.runtimeConfig(waking: ticker.userdata).read_clipboard_cb
    // Never dereferenced: the missing surface is checked first.
    let handle = try #require(UnsafeMutableRawPointer(bitPattern: 1))
    let mimes = try #require(UnsafePointer<UnsafePointer<CChar>>(bitPattern: 8))
    #expect(
      read(nil, GHOSTTY_CLIPBOARD_STANDARD, handle, mimes, 0, false)
        == GHOSTTY_CLIPBOARD_READ_UNAVAILABLE
    )
  }

  @Test func anActionForTheAppIsLeftToLibghostty() throws {
    let perform = GhosttyRuntimeCallbacks.runtimeConfig(waking: ticker.userdata).action_cb
    // Never dereferenced: an app target is turned away before the app is read.
    let app = try #require(UnsafeMutableRawPointer(bitPattern: 1))
    var target = ghostty_target_s()
    target.tag = GHOSTTY_TARGET_APP
    var action = ghostty_action_s()
    action.tag = GHOSTTY_ACTION_RING_BELL
    #expect(!perform(app, target, action))
  }

  @Test func aLinkClickForASurfaceTargetWithNoSurfaceIsStillAnswered() throws {
    let perform = GhosttyRuntimeCallbacks.runtimeConfig(waking: ticker.userdata).action_cb
    let app = try #require(UnsafeMutableRawPointer(bitPattern: 1))
    var target = ghostty_target_s()
    target.tag = GHOSTTY_TARGET_SURFACE
    let answered = "/tmp/x".withCString { url in
      var linkClick = ghostty_action_s()
      linkClick.tag = GHOSTTY_ACTION_OPEN_URL
      linkClick.action.open_url = ghostty_action_open_url_s(
        kind: GHOSTTY_ACTION_OPEN_URL_KIND_UNKNOWN,
        url: url,
        len: 6,
      )
      return perform(app, target, linkClick)
    }
    #expect(answered)
  }

  @Test func theRuntimeClaimsNoSelectionClipboard() {
    #expect(
      !GhosttyRuntimeCallbacks.runtimeConfig(waking: ticker.userdata).supports_selection_clipboard
    )
  }
}
