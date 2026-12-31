//! The `LANG` that System Settings stand for, for a shell nothing else gave
//! one. An app opened from the Dock is given none.

use std::path::Path;

use objc2_foundation::NSLocale;

const LOCALES: &str = "/usr/share/locale";
const FALLBACK: &str = "en_US.UTF-8";

pub(super) fn locale_name() -> String {
    let locale = NSLocale::currentLocale();
    let region = locale.regionCode().map(|region| region.to_string());
    installed(
        &locale.languageCode().to_string(),
        region.as_deref().unwrap_or_default(),
        Path::new(LOCALES),
    )
}

/// A language spoken in a region the system has no locale for, such as English
/// in Japan, would have every program warn that it cannot set its locale.
fn installed(language: &str, region: &str, locales: &Path) -> String {
    let name = format!("{language}_{region}.UTF-8");
    if locales.join(&name).is_dir() {
        name
    } else {
        FALLBACK.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_language_and_region_with_no_locale_installed_reads_as_american_english() {
        let locales = scratch_dir("system-language");
        std::fs::create_dir(locales.path().join("en_NZ.UTF-8")).unwrap();
        let named = |language, region| installed(language, region, locales.path());
        assert_eq!(named("en", "NZ"), "en_NZ.UTF-8");
        assert_eq!(named("en", "JP"), "en_US.UTF-8");
        assert_eq!(named("en", ""), "en_US.UTF-8");
    }
}
