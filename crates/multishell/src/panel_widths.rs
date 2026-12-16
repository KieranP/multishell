//! The widths this machine last left the sidebar and the Files panel at,
//! kept beside the state file as they are about this screen.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use gpui::App;

/// A panel whose edge is dragged, by the key the Swift app saved it under.
#[derive(Clone, Copy)]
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

pub(crate) fn save_width(file: &Path, edge: PanelEdge, width: f32) -> std::io::Result<()> {
    let mut widths = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    widths[edge.key()] = serde_json::json!(width);
    std::fs::write(file, widths.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_width_is_read_back_and_the_other_panels_is_kept() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let file = folder.path().join("panel-widths.json");
        std::fs::write(&file, r#"{"filesPanelWidth": 320}"#).expect("a widths file");
        save_width(&file, PanelEdge::Sidebar, 301.0).expect("the width saved");
        assert_eq!(saved_width(&file, PanelEdge::Sidebar), Some(301.0));
        assert_eq!(saved_width(&file, PanelEdge::FilesPanel), Some(320.0));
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
