//! Whether the clipboard holds anything a paste takes, by the types on it alone:
//! a Mac asks the user about an app that reads what another copied.

use gpui::App;
#[cfg(target_os = "macos")]
use {
    super::copied_images::image_types,
    objc2_app_kit::NSPasteboard,
    objc2_foundation::{NSArray, NSString},
};

#[cfg(target_os = "macos")]
const FILE_AND_TEXT_TYPES: [&str; 2] = ["public.file-url", "public.utf8-plain-text"];

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn has_something_to_paste(_: &App) -> bool {
    holds_pasteable_type(&NSPasteboard::generalPasteboard())
}

/// A test on a Mac asks GPUI's test clipboard.
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub fn has_something_to_paste(cx: &App) -> bool {
    cx.read_from_clipboard()
        .is_some_and(|item| !item.entries().is_empty())
}

/// Only the Mac draws a menu bar to grey Paste in.
#[cfg(not(target_os = "macos"))]
pub fn has_something_to_paste(_: &App) -> bool {
    true
}

#[cfg(target_os = "macos")]
fn holds_pasteable_type(pasteboard: &NSPasteboard) -> bool {
    let types: Vec<_> = FILE_AND_TEXT_TYPES
        .into_iter()
        .chain(image_types())
        .map(NSString::from_str)
        .collect();
    let types = NSArray::from_retained_slice(&types);
    pasteboard.availableTypeFromArray(&types).is_some()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_foundation::NSData;

    use super::*;

    fn is_pasteable(offered: Option<&str>) -> bool {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        pasteboard.clearContents();
        if let Some(offered) = offered {
            let data = NSData::with_bytes(b"copied");
            assert!(pasteboard.setData_forType(Some(&data), &NSString::from_str(offered)));
        }
        let is_pasteable = holds_pasteable_type(&pasteboard);
        pasteboard.clearContents();
        is_pasteable
    }

    #[test]
    fn files_text_and_images_are_pasteable_and_other_types_and_an_empty_clipboard_are_not() {
        for offered in [
            "public.file-url",
            "public.utf8-plain-text",
            "public.jpeg",
            "public.tiff",
        ] {
            assert!(is_pasteable(Some(offered)), "{offered}");
        }
        assert!(!is_pasteable(Some("com.example.private")));
        assert!(!is_pasteable(None));
    }
}
