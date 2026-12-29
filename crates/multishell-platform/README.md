# multishell-platform

What the app asks of the desktop where GPUI has no call for it, such as banners,
the Dock badge, secure keyboard entry and opening a file in another app. Each
call has one signature, with macOS and Linux behind it.

## What it leaves out

It knows no feature of the app and links neither core nor the daemon. It holds
no wording and writes no log: an error is returned, or goes to the `Logger` a
call takes where it comes later. One place for each call is also one place for
its stand-in. The `test-support` feature swaps the desktop for ones that record
what they are asked, so no test opens or quits anything real.

## Main modules

- `banners` and `notification_permission`: notifications, and leave to post
  them.
- `opening`: files, folders and addresses opened in other apps.
- `desktop_asks`: what a test's stand-ins were asked, in order.
- `secure_keyboard`: keeps other apps from reading what is typed.
- `copied_images` and `selection_clipboard`: what GPUI's clipboard leaves out.
- `native_window`, `window_capture` and `web_page`: the system's window, its
  pixels, and a page drawn in it.
- `quitting` and `system_quit`: ending the app, and a quit from the Dock.
- `resource_usage`: what this process and those under it hold and spend, for the
  debug tools.
- `command_line_tool`: `multishell` linked into `/usr/local/bin`.

## Read more

- [macos-and-linux.md](../../docs/develop/macos-and-linux.md): where a branch on
  the system goes.
- [unsafe-code.md](../../docs/develop/unsafe-code.md): this crate's `unsafe`
  files, and the safe ways tried.
- [permissions.md](../../docs/develop/permissions.md): what macOS asks the user.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
