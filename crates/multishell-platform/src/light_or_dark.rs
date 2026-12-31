//! AppKit's light and dark looks, for what it draws on the app's behalf.

use objc2::rc::Retained;
use objc2_app_kit::NSAppearance;
use objc2_foundation::NSString;

/// By name, as AppKit's constants for them are `unsafe` to read.
pub(crate) fn appearance(is_dark: bool) -> Option<Retained<NSAppearance>> {
    let name = if is_dark {
        "NSAppearanceNameDarkAqua"
    } else {
        "NSAppearanceNameAqua"
    };
    NSAppearance::appearanceNamed(&NSString::from_str(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appkit_knows_both_looks_by_the_names_asked_for() {
        for (is_dark, name) in [
            (true, "NSAppearanceNameDarkAqua"),
            (false, "NSAppearanceNameAqua"),
        ] {
            let found = appearance(is_dark).map(|it| it.name().to_string());
            assert_eq!(found.as_deref(), Some(name));
        }
    }
}
