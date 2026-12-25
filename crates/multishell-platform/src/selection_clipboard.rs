//! Linux's selection clipboard, for `paste_from_selection`, middle clicks
//! and `copy-on-select`. A Mac has none, so these do nothing there.

use gpui::App;
#[cfg(target_os = "linux")]
use gpui::ClipboardItem;

pub const EXISTS: bool = cfg!(target_os = "linux");

#[cfg(target_os = "linux")]
pub fn read(cx: &App) -> Option<String> {
    cx.read_from_primary().and_then(|item| item.text())
}

#[cfg(not(target_os = "linux"))]
pub fn read(_: &App) -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
pub fn write(text: String, cx: &App) {
    cx.write_to_primary(ClipboardItem::new_string(text));
}

#[cfg(not(target_os = "linux"))]
pub fn write(_: String, _: &App) {}
