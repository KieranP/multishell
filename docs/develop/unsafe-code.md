# Unsafe code

`unsafe` is allowed only where there is no safe way at all. Each start, pty and
socket call goes through std, tokio, rustix or a crate with a safe API, so the
unsafe lives in widely used dependencies. The workspace denies `unsafe_code`,
and a file below asks for it by name.

## What such a file keeps to

- It is small, holds only that system call, and is listed here with the safe
  ways that were tried.
- It allows `unsafe_code` for itself alone, and gives the rest of the code a
  safe function or type that cannot be misused, such as a guard that undoes its
  call when dropped.
- It makes one call to a block, under a `// SAFETY:` of at most two lines.
- It writes out the text of a framework's string constant, as reading the
  constant is `unsafe`.
- It checks every pointer, length, status and thread the call relies on, and
  answers a failure with `None` or an error, never a crash.
- It is tested through its safe side, failures included.

## The files

In `crates/multishell-platform/src/`:

- **`secure_event_input.rs`**: Carbon's `EnableSecureEventInput` and
  `DisableSecureEventInput`. No crate on crates.io names either, GPUI does not
  call them, and the objc2 crates bind no Carbon. AppKit turns it on by itself
  only for a focused `NSSecureTextField`, which would take the keys from the
  pane.
- **`picture_decoding/image_io.rs`**: ImageIO's reading of a picture and the
  Core Graphics canvas its pixels are drawn into. Every call of objc2-image-io
  is `unsafe`, as nothing checks what its options hold. AppKit's `NSImage` reads
  the same formats through a safe call, but none of its calls scales a picture
  as it decodes. Pixels are copied out through safe calls, so no pointer of Core
  Graphics' is read here.
- **`standard_about_panel.rs`**: AppKit's About panel with the commit beside the
  build number. objc2's safe `orderFrontStandardAboutPanel` takes no words of
  ours, CFBundleVersion allows digits and dots alone, and the options call is
  `unsafe` as nothing checks what its dictionary holds.
- **`system_quit.rs`**: `applicationShouldTerminate:` added to GPUI's delegate
  class, as the Dock and a log out ask nothing else. GPUI has no hook for it,
  and a delegate of our own would take its menus and quit from it. Drop it if
  <https://github.com/zed-industries/gpui/discussions/455> lands.
- **`undocumented_window_actions.rs`**: Zoom All and Arrange in Front, sent as
  AppKit's own menu items send them. AppKit has no public call for either, and
  sending an action by name is `unsafe`. Where nothing takes one, the send says
  so and does nothing.
- **`unheard_input.rs`**: an AppKit event monitor, for what no view is handed.
  Adding one for this app's own events is `unsafe`, as its block returns a
  pointer; the safe call hears only other apps'.
- **`signpost/point_of_interest.rs`**: the four calls behind C's
  `os_signpost_event_emit`, for a mark in Instruments. `signpost` writes kdebug
  codes, which carry no words; `apple-log` is safe, but adds a second compiler
  to the build and few use it; the objc2 crates bind only the reading side of
  the log.
- **`composited_glyph/core_animation.rs`**: a turning or pulsing glyph as a
  layer over the window. The layers are made and placed through safe calls;
  setting an animation's values is `unsafe`, as nothing checks their type.
  GPUI's own timed drawing is safe and takes five times the CPU
  ([moving-glyphs.md](../design/appearance/moving-glyphs.md)).
- **`web_page/native.rs`**: the view handed to GPUI's `NativeView`, which takes
  a bare pointer and has no safe way in.
- **`resource_usage/macos/own_memory.rs`**: `task_info` and
  `malloc_zone_statistics` about this process. libproc and sysctl say neither,
  and `mach2` binds them `unsafe` too.

In `crates/multishell-webview/`:

- **`src/web_view.rs`, `src/web_view/delegate.rs` and
  `src/web_view/image_tasks.rs`**: a page in a `WKWebView` and its image
  requests, every call of objc2-web-kit being `unsafe`. `wry` is safe, but gives
  its script no world of its own, a page no base address and a navigation no
  word of whether a link was clicked.
- **`tests/web_view/on_a_mac/open_page.rs`**: the same calls, for the tests that
  load a real page.
