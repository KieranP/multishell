//! The font files on this machine and the one a face is in, as GPUI hands on no file.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

use gpui::{FontStyle, FontWeight, SharedString};

use crate::appearance::EMBEDDED_FACES;

/// Every font file on this machine and the embedded ones. Its first use reads
/// them, which takes long enough to be done off the main thread.
pub type InstalledFaces = LazyLock<fontdb::Database>;

/// The files are read once for all who look in them at the same time, and again
/// for the next to look, so a font installed since is found.
struct SharedFaces(Mutex<Weak<InstalledFaces>>);

impl SharedFaces {
    fn held_by_a_reader_or_new(&self) -> Arc<InstalledFaces> {
        let mut shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        shared.upgrade().unwrap_or_else(|| {
            let faces = Arc::new(InstalledFaces::new(read_every_face));
            *shared = Arc::downgrade(&faces);
            faces
        })
    }
}

pub fn installed_faces() -> Arc<InstalledFaces> {
    static SHARED: SharedFaces = SharedFaces(Mutex::new(Weak::new()));
    SHARED.held_by_a_reader_or_new()
}

fn read_every_face() -> fontdb::Database {
    let mut faces = fontdb::Database::new();
    faces.load_system_fonts();
    for embedded in EMBEDDED_FACES {
        faces.load_font_data(embedded.to_vec());
    }
    faces
}

/// A family and which of its faces.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FaceKey {
    family: SharedString,
    /// The weight its file gives itself, as the bits of an `f32`.
    weight_bits: u32,
    style: FontStyle,
}

impl FaceKey {
    pub fn new(family: SharedString, weight_in_file: FontWeight, style: FontStyle) -> FaceKey {
        FaceKey {
            family,
            weight_bits: weight_in_file.0.to_bits(),
            style,
        }
    }
}

/// What `read` makes of the file of the face in `installed` nearest to the one
/// wanted, told which of the file's faces it is.
pub fn read_installed_face<Read>(
    installed: &fontdb::Database,
    wanted: &FaceKey,
    read: impl FnOnce(&[u8], u32) -> Read,
) -> Option<Read> {
    let face = installed.query(&fontdb::Query {
        families: &[fontdb::Family::Name(&wanted.family)],
        weight: fontdb::Weight(f32::from_bits(wanted.weight_bits) as u16),
        style: match wanted.style {
            FontStyle::Normal => fontdb::Style::Normal,
            FontStyle::Italic => fontdb::Style::Italic,
            FontStyle::Oblique => fontdb::Style::Oblique,
        },
        ..fontdb::Query::default()
    })?;
    installed.with_face_data(face, read)
}

/// The families whose font files say they are fixed-pitch, which GPUI does not
/// tell. The embedded one is not named unless it is installed too.
pub fn monospaced_families() -> HashSet<String> {
    installed_faces()
        .faces()
        .filter(|face| face.monospaced && !is_embedded(face))
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect()
}

fn is_embedded(face: &fontdb::FaceInfo) -> bool {
    matches!(face.source, fontdb::Source::Binary(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_who_look_in_the_font_files_at_once_share_a_read_and_the_next_reads_them_again() {
        let shared = SharedFaces(Mutex::new(Weak::new()));
        let first = shared.held_by_a_reader_or_new();
        let second = shared.held_by_a_reader_or_new();
        assert!(Arc::ptr_eq(&first, &second));

        let earlier = Arc::downgrade(&first);
        drop((first, second));

        assert!(earlier.upgrade().is_none());
        assert!(!earlier.ptr_eq(&Arc::downgrade(&shared.held_by_a_reader_or_new())));
    }

    #[test]
    fn every_embedded_face_is_read_and_told_from_the_installed_ones() {
        let faces = installed_faces();
        let embedded = faces.faces().filter(|face| is_embedded(face)).count();
        assert_eq!(embedded, EMBEDDED_FACES.len());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_font_files_own_pitch_tells_menlo_from_helvetica() {
        let monospaced = monospaced_families();
        assert!(monospaced.contains("Menlo"));
        assert!(!monospaced.contains("Helvetica"));
    }
}
