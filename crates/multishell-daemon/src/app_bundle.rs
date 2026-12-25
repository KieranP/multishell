//! The macOS `.app` a program of this build runs from, for the app and its helper alike.

use std::ffi::OsStr;
use std::path::Path;

/// `None` for a program outside a bundle, as Cargo leaves one. `program` has its
/// links resolved already.
pub fn app_bundle_around(program: &Path) -> Option<&Path> {
    program
        .ancestors()
        .find(|folder| folder.extension() == Some(OsStr::new("app")))
}
