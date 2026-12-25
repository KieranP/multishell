//! The widths this machine last left the sidebar and the Files panel at,
//! kept beside the state file as they are about this screen.

use std::io::{self, ErrorKind};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui::{App, AppContext, Global, Task};
use multishell_core::file_write::write_atomically_creating_directory;

use crate::app::log_error;
use crate::owed_save::once_changes_pause;

/// A panel whose edge is dragged, by the key the widths file holds it under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelEdge {
    Sidebar,
    FilesPanel,
}

impl PanelEdge {
    fn key(self) -> &'static str {
        match self {
            PanelEdge::Sidebar => "sidebarWidth",
            PanelEdge::FilesPanel => "filesPanelWidth",
        }
    }
}

/// Where a drag leaves an edge: `start` is the width as it began and `growth`
/// how far the pointer widened it, held to the room the window has now.
pub(crate) fn dragged_width(start: f32, growth: f32, range: RangeInclusive<f32>) -> f32 {
    let (least, most) = range.into_inner();
    (start.clamp(least, most) + growth).clamp(least, most)
}

/// Where a double click leaves an edge: at its panel's rows whole, in whole
/// points, held to the same room as a drag.
pub(crate) fn fitted_width(rows_width: f32, range: RangeInclusive<f32>) -> f32 {
    let (least, most) = range.into_inner();
    rows_width.ceil().clamp(least, most)
}

#[cfg(not(test))]
pub(crate) fn widths_file(_: &App) -> Option<PathBuf> {
    crate::app::state_paths().map(|paths| paths.widths_file())
}

/// Only the file a test names, so none touches the account's widths.
#[cfg(test)]
pub(crate) fn widths_file(cx: &App) -> Option<PathBuf> {
    cx.try_global::<WidthsFile>().map(|file| file.0.clone())
}

#[cfg(test)]
struct WidthsFile(PathBuf);

#[cfg(test)]
impl gpui::Global for WidthsFile {}

#[cfg(test)]
pub(crate) fn set_widths_file_for_test(file: PathBuf, cx: &mut App) {
    cx.set_global(WidthsFile(file));
}

/// `None` for a machine that never moved the edge, or a file it cannot read.
pub(crate) fn saved_width(file: &Path, edge: PanelEdge) -> Option<f32> {
    let text = std::fs::read_to_string(file).ok()?;
    let widths: serde_json::Value = serde_json::from_str(&text).ok()?;
    let width = widths.get(edge.key())?.as_f64()? as f32;
    (width.is_finite() && width > 0.0).then_some(width)
}

/// The widths not yet in the file, in the order they were left.
#[derive(Default)]
struct UnsavedWidths {
    widths: Mutex<Vec<(PanelEdge, f32)>>,
    /// Held through a whole write, as two at once would each keep only its own.
    writing: Mutex<()>,
}

impl UnsavedWidths {
    fn write_to(&self, file: &Path) -> io::Result<()> {
        let _writing = locked(&self.writing);
        let widths = std::mem::take(&mut *locked(&self.widths));
        if widths.is_empty() {
            return Ok(());
        }
        write_widths(file, &widths)
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct WidthsToSave {
    unsaved: Arc<UnsavedWidths>,
    owed: Option<Task<()>>,
}

impl Global for WidthsToSave {}

/// Written away from the window's thread once the widths stop changing, or at
/// a quit that comes sooner.
pub(crate) fn save_width(edge: PanelEdge, width: f32, cx: &mut App) {
    let Some(file) = widths_file(cx) else {
        return;
    };
    if !cx.has_global::<WidthsToSave>() {
        cx.set_global(WidthsToSave::default());
        cx.on_app_quit(|cx| {
            if let Some(file) = widths_file(cx) {
                write_unsaved(&cx.global::<WidthsToSave>().unsaved, &file);
            }
            async {}
        })
        .detach();
    }
    let unsaved = cx.global::<WidthsToSave>().unsaved.clone();
    locked(&unsaved.widths).push((edge, width));
    let write = move |cx: &mut App| {
        cx.background_spawn(async move { write_unsaved(&unsaved, &file) })
            .detach();
    };
    cx.global_mut::<WidthsToSave>().owed = Some(once_changes_pause(write, cx));
}

fn write_unsaved(unsaved: &UnsavedWidths, file: &Path) {
    if let Err(error) = unsaved.write_to(file) {
        log_error("saving a panel's width", &error);
    }
}

/// Over what the file has, unless it is there and cannot be read.
fn write_widths(file: &Path, changed: &[(PanelEdge, f32)]) -> io::Result<()> {
    let saved = match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes).ok(),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let mut widths = saved
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    for (edge, width) in changed {
        widths[edge.key()] = serde_json::json!(width);
    }
    write_atomically_creating_directory(file, widths.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owed_save::count_saves_over_a_drag;

    #[test]
    fn a_saved_width_is_read_back_and_the_other_panels_is_kept() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let file = folder.path().join("panel-widths.json");
        std::fs::write(&file, r#"{"filesPanelWidth": 320}"#).expect("a widths file");
        write_widths(&file, &[(PanelEdge::Sidebar, 301.0)]).expect("the width saved");
        assert_eq!(saved_width(&file, PanelEdge::Sidebar), Some(301.0));
        assert_eq!(saved_width(&file, PanelEdge::FilesPanel), Some(320.0));
    }

    #[test]
    fn a_reader_part_way_through_the_widths_file_never_sees_a_save_land_in_it() {
        use std::io::Read;

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("panel-widths.json");
        std::fs::write(&file, r#"{"filesPanelWidth":320.0}"#).unwrap();
        let mut reader = std::fs::File::open(&file).unwrap();

        write_widths(&file, &[(PanelEdge::Sidebar, 301.0)]).unwrap();

        let mut read = String::new();
        reader.read_to_string(&mut read).unwrap();
        assert_eq!(read, r#"{"filesPanelWidth":320.0}"#);
    }

    #[test]
    fn a_widths_file_that_is_there_and_cannot_be_read_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("panel-widths.json");
        std::os::unix::fs::symlink(&file, &file).unwrap();

        let saving = write_widths(&file, &[(PanelEdge::Sidebar, 301.0)]);

        assert!(saving.is_err());
        assert!(file.is_symlink());
    }

    #[test]
    fn widths_set_60_times_are_one_write_and_the_last_of_each_panel_stands() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("panel-widths.json");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| set_widths_file_for_test(file.clone(), cx));

        let saves = count_saves_over_a_drag(&file, &cx, |step, cx| {
            save_width(PanelEdge::Sidebar, 240.0 + f32::from(step), cx);
            save_width(PanelEdge::FilesPanel, 340.0 + f32::from(step), cx);
        });

        assert_eq!(saves, 1);
        assert_eq!(saved_width(&file, PanelEdge::Sidebar), Some(300.0));
        assert_eq!(saved_width(&file, PanelEdge::FilesPanel), Some(400.0));
    }

    #[test]
    fn a_width_left_right_before_a_quit_is_in_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("panel-widths.json");
        let cx = gpui::TestAppContext::single();

        cx.update(|cx| {
            set_widths_file_for_test(file.clone(), cx);
            save_width(PanelEdge::Sidebar, 300.0, cx);
            cx.shutdown();
        });

        assert_eq!(saved_width(&file, PanelEdge::Sidebar), Some(300.0));
    }

    #[test]
    fn a_fit_rounds_up_so_no_text_is_cut_and_stays_where_a_drag_could_reach() {
        assert_eq!(fitted_width(300.2, 180.0..=640.0), 301.0);
        assert_eq!(fitted_width(90.0, 180.0..=640.0), 180.0);
        assert_eq!(fitted_width(900.0, 180.0..=640.0), 640.0);
    }

    #[test]
    fn a_missing_or_broken_widths_file_gives_no_width() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let file = folder.path().join("panel-widths.json");
        assert_eq!(saved_width(&file, PanelEdge::Sidebar), None);
        std::fs::write(&file, "{").expect("a broken file");
        assert_eq!(saved_width(&file, PanelEdge::FilesPanel), None);
    }
}
