//! The one spelling of a folder, the ids that hold it, and a path's last part.

use std::path::{Component, Path, PathBuf};

use super::platform;

pub use platform::canonical_path_text;

/// `.` and `..` resolved by spelling, a trailing `/` dropped, and the text in
/// the platform's id form, so two spellings of one folder are one id.
pub fn path_as_id(path: &Path) -> PathBuf {
    let mut parts: Vec<Component> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(Component::Normal(_))) => {
                parts.pop();
            }
            Component::ParentDir if matches!(parts.last(), Some(Component::RootDir)) => {}
            other => parts.push(other),
        }
    }
    let joined: PathBuf = parts.iter().collect();
    match joined.to_str() {
        Some(text) => PathBuf::from(canonical_path_text(text)),
        None => joined,
    }
}

/// A path's last part, `/` where it has none.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_owned())
}

/// An id type that is a folder in its one spelling, however it was written.
macro_rules! folder_id {
    ($(#[$attribute:meta])* $name:ident) => {
        $(#[$attribute])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Serialize)]
        #[serde(transparent)]
        pub struct $name(::std::path::PathBuf);

        impl $name {
            pub fn new(folder: impl AsRef<::std::path::Path>) -> Self {
                Self($crate::shared::path_id::path_as_id(folder.as_ref()))
            }

            pub fn as_path(&self) -> &::std::path::Path {
                &self.0
            }
        }

        impl From<::std::path::PathBuf> for $name {
            fn from(folder: ::std::path::PathBuf) -> Self {
                Self::new(folder)
            }
        }

        impl ::std::ops::Deref for $name {
            type Target = ::std::path::Path;

            fn deref(&self) -> &::std::path::Path {
                &self.0
            }
        }

        impl AsRef<::std::path::Path> for $name {
            fn as_ref(&self) -> &::std::path::Path {
                &self.0
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <::std::path::PathBuf as ::serde::Deserialize>::deserialize(deserializer).map(Self::new)
            }
        }
    };
}
pub(crate) use folder_id;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::worktree::WorktreeId;

    #[test]
    fn dot_segments_are_resolved_by_spelling() {
        assert_eq!(path_as_id(Path::new("/a/./b/../c/")), PathBuf::from("/a/c"));
        assert_eq!(path_as_id(Path::new("/../a")), PathBuf::from("/a"));
    }

    #[test]
    fn an_id_reads_into_its_one_spelling_and_is_saved_as_plain_path_text() {
        let id: WorktreeId = serde_json::from_str(r#""/a/./b/../c/""#).unwrap();
        assert_eq!(id, WorktreeId::new("/a/c"));
        assert_eq!(serde_json::to_string(&id).unwrap(), r#""/a/c""#);
    }
}
