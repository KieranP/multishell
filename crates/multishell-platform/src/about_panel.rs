//! The Mac's own About panel: the icon, the version, the licence and, beside
//! the build number, the commit. A bundle's Info.plist says each.

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
use {
    super::standard_about_panel,
    objc2_foundation::{NSBundle, NSString},
};

/// `false` where no panel was opened: off a Mac, in a build outside a bundle,
/// which has nothing for one to say, and in a test.
#[cfg(any(not(target_os = "macos"), feature = "test-support"))]
pub fn show_about_panel() -> bool {
    false
}

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn show_about_panel() -> bool {
    let bundle = NSBundle::mainBundle();
    let said = |key: &str| {
        let value = bundle.objectForInfoDictionaryKey(&NSString::from_str(key))?;
        Some(value.downcast::<NSString>().ok()?.to_string())
    };
    let Some(build) = said("CFBundleVersion") else {
        return false;
    };
    let commit = said("MultishellCommit");
    standard_about_panel::show(&build_and_commit(build, commit))
}

#[cfg(target_os = "macos")]
fn build_and_commit(build: String, commit: Option<String>) -> String {
    match commit.filter(|it| !it.is_empty()) {
        Some(commit) => format!("{build}, {commit}"),
        None => build,
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn the_commit_stands_beside_the_build_number_where_the_bundle_names_one() {
        let said =
            |commit: Option<&str>| build_and_commit("1204".to_owned(), commit.map(str::to_owned));
        assert_eq!(said(Some("a1b2c3d-dirty")), "1204, a1b2c3d-dirty");
        assert_eq!(said(Some("")), "1204");
        assert_eq!(said(None), "1204");
    }
}
