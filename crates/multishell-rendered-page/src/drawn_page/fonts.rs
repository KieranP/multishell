use std::sync::Arc;

use blitz_dom::{BULLET_FONT, FontContext};
use parley::FontStyle;
use parley::fontique::{Blob, FontInfoOverride};

/// San Francisco Mono, under a name of ours. Blitz reads no `ui-monospace`, and both of the
/// font's files claim to be upright: by its own name a page took either, as the folder listed.
pub(crate) const SYSTEM_CODE_FAMILY: &str = "Multishell System Code";

/// Only on macOS. Elsewhere the style's next family is taken.
const SYSTEM_CODE_FILES: [(&str, FontStyle); 2] = [
    ("/System/Library/Fonts/SFNSMono.ttf", FontStyle::Normal),
    (
        "/System/Library/Fonts/SFNSMonoItalic.ttf",
        FontStyle::Italic,
    ),
];

/// Every installed font, the app's `own`, the one Blitz draws bullets with and the system's
/// code font.
pub(super) fn for_a_page(own: &[&'static [u8]]) -> FontContext {
    let mut fonts = FontContext::new();
    fonts
        .collection
        .register_fonts(Blob::new(Arc::new(BULLET_FONT)), None);
    for font in own {
        fonts
            .collection
            .register_fonts(Blob::new(Arc::new(*font)), None);
    }
    for (path, style) in SYSTEM_CODE_FILES {
        if let Ok(bytes) = std::fs::read(path) {
            let named = FontInfoOverride {
                family_name: Some(SYSTEM_CODE_FAMILY),
                style: Some(style),
                ..FontInfoOverride::default()
            };
            fonts
                .collection
                .register_fonts(Blob::new(Arc::new(bytes)), Some(named));
        }
    }
    fonts
}
