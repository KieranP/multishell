//! The images on the clipboard. GPUI gives one at most, and on a Mac none where
//! there is text beside it, so a Mac's clipboard is read here.

#[cfg(any(not(target_os = "macos"), feature = "test-support"))]
use gpui::ClipboardEntry;
use gpui::{ClipboardItem, Image};
#[cfg(target_os = "macos")]
use {gpui::ImageFormat, objc2_app_kit::NSPasteboardItem, objc2_foundation::NSString};

pub struct CopiedImages {
    /// Tells this copy from the one before it.
    pub copy_id: u64,
    /// Each is read as it is asked for, so one is held at a time.
    pub images: Box<dyn Iterator<Item = Image>>,
}

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn copied_images(_: Option<&ClipboardItem>) -> Option<CopiedImages> {
    let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
    let copy_id = pasteboard.changeCount() as u64;
    let items = pasteboard.pasteboardItems()?.to_vec();
    Some(CopiedImages {
        copy_id,
        images: Box::new(items.into_iter().filter_map(|item| image_of(&item))),
    })
}

/// Off a Mac a copy is known by its image alone, GPUI giving no count of them.
/// A test on a Mac reads GPUI's test clipboard this way too.
#[cfg(any(not(target_os = "macos"), feature = "test-support"))]
pub fn copied_images(item: Option<&ClipboardItem>) -> Option<CopiedImages> {
    let images: Vec<Image> = item?
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        })
        .collect();
    Some(CopiedImages {
        copy_id: images.first()?.id,
        images: Box::new(images.into_iter()),
    })
}

#[cfg(target_os = "macos")]
const FORMATS_KEPT: [(&str, ImageFormat); 4] = [
    ("public.png", ImageFormat::Png),
    ("public.jpeg", ImageFormat::Jpeg),
    ("com.compuserve.gif", ImageFormat::Gif),
    ("org.webmproject.webp", ImageFormat::Webp),
];
#[cfg(target_os = "macos")]
const TIFF: &str = "public.tiff";

#[cfg(target_os = "macos")]
pub(super) fn image_types() -> impl Iterator<Item = &'static str> {
    FORMATS_KEPT.iter().map(|(name, _)| *name).chain([TIFF])
}

/// In the first format the item names that is kept as it came, else as TIFF.
#[cfg(target_os = "macos")]
fn image_of(item: &NSPasteboardItem) -> Option<Image> {
    let read = |name: &str, format| {
        let data = item.dataForType(&NSString::from_str(name))?;
        Some(Image::from_bytes(format, data.to_vec()))
    };
    item.types()
        .iter()
        .find_map(|name| {
            let name = name.to_string();
            let (_, format) = FORMATS_KEPT.iter().find(|(kept, _)| *kept == name)?;
            read(&name, *format)
        })
        .or_else(|| read(TIFF, ImageFormat::Tiff))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_foundation::NSData;

    use super::*;

    fn item_offering(types: &[&str]) -> objc2::rc::Retained<NSPasteboardItem> {
        let item = NSPasteboardItem::new();
        for name in types {
            let data = NSData::with_bytes(name.as_bytes());
            assert!(item.setData_forType(&data, &NSString::from_str(name)));
        }
        item
    }

    #[test]
    fn an_item_is_read_in_the_kept_format_it_names_first_whatever_text_is_beside_it() {
        let item = item_offering(&[
            "public.utf8-plain-text",
            "public.tiff",
            "public.jpeg",
            "public.png",
        ]);

        let image = image_of(&item).unwrap();

        assert_eq!(image.format, ImageFormat::Jpeg);
        assert_eq!(image.bytes, b"public.jpeg");
    }

    #[test]
    fn an_item_is_read_as_tiff_where_it_names_no_kept_format() {
        let image = image_of(&item_offering(&["public.heic", "public.tiff"])).unwrap();
        assert_eq!(image.format, ImageFormat::Tiff);
    }

    #[test]
    fn an_item_of_text_alone_holds_no_image() {
        assert_eq!(image_of(&item_offering(&["public.utf8-plain-text"])), None);
    }
}
