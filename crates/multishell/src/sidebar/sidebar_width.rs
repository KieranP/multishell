//! How wide the sidebar may be dragged in a window of a given width, and the
//! width this machine last left it at.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use multishell_daemon::StatePaths;

pub(crate) const MINIMUM_SIDEBAR_WIDTH: f32 = 180.0;
/// Where a machine that has never moved the divider starts.
pub(crate) const INITIAL_SIDEBAR_WIDTH: f32 = 248.0;

/// At most half the window, as the Files panel will take half of its own; a
/// window too narrow keeps the sidebar's minimum.
pub(crate) fn sidebar_width_range(window_width: f32) -> RangeInclusive<f32> {
    MINIMUM_SIDEBAR_WIDTH..=MINIMUM_SIDEBAR_WIDTH.max(window_width / 2.0)
}

/// Where a drag leaves the sidebar, `start` being its width as the drag
/// began, held to what the window has room for now.
pub(crate) fn dragged_sidebar_width(
    start: f32,
    translation: f32,
    range: RangeInclusive<f32>,
) -> f32 {
    let (least, most) = range.into_inner();
    (start.clamp(least, most) + translation).clamp(least, most)
}

/// Kept per machine beside the state file, not in it: a width is about
/// this screen, as Swift kept it in its defaults.
const WIDTHS_FILE: &str = "panel-widths.json";
const SIDEBAR_KEY: &str = "sidebarWidth";

pub(crate) fn widths_file() -> Option<PathBuf> {
    StatePaths::for_this_build().map(|paths| paths.directory().join(WIDTHS_FILE))
}

/// `None` for a machine that never moved the edge, or a file it cannot read.
pub(crate) fn saved_sidebar_width(file: &Path) -> Option<f32> {
    let text = std::fs::read_to_string(file).ok()?;
    let widths: serde_json::Value = serde_json::from_str(&text).ok()?;
    let width = widths.get(SIDEBAR_KEY)?.as_f64()? as f32;
    (width.is_finite() && width > 0.0).then_some(width)
}

pub(crate) fn save_sidebar_width(file: &Path, width: f32) -> std::io::Result<()> {
    let mut widths = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    widths[SIDEBAR_KEY] = serde_json::json!(width);
    std::fs::write(file, widths.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_sidebar_width_is_read_back_and_other_widths_are_kept() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let file = folder.path().join(WIDTHS_FILE);
        std::fs::write(&file, r#"{"filesPanelWidth": 320}"#).expect("a widths file");
        save_sidebar_width(&file, 301.0).expect("the width saved");
        assert_eq!(saved_sidebar_width(&file), Some(301.0));
        let text = std::fs::read_to_string(&file).expect("the file read");
        assert!(text.contains("filesPanelWidth"));
    }

    #[test]
    fn a_missing_or_broken_widths_file_gives_no_width() {
        let folder = tempfile::tempdir().expect("a scratch folder");
        let file = folder.path().join(WIDTHS_FILE);
        assert_eq!(saved_sidebar_width(&file), None);
        std::fs::write(&file, "{").expect("a broken file");
        assert_eq!(saved_sidebar_width(&file), None);
    }

    #[test]
    fn a_wide_window_lets_the_sidebar_reach_half_of_it() {
        assert_eq!(sidebar_width_range(1280.0), 180.0..=640.0);
    }

    #[test]
    fn a_window_too_narrow_for_the_minimum_keeps_the_minimum() {
        assert_eq!(sidebar_width_range(300.0), 180.0..=180.0);
    }

    #[test]
    fn a_drag_moves_the_edge_by_the_pointers_travel_within_the_range() {
        let range = sidebar_width_range(1280.0);
        assert_eq!(dragged_sidebar_width(248.0, 40.0, range.clone()), 288.0);
        assert_eq!(dragged_sidebar_width(248.0, -200.0, range.clone()), 180.0);
        assert_eq!(dragged_sidebar_width(248.0, 900.0, range), 640.0);
    }

    #[test]
    fn a_drag_from_a_width_the_window_has_since_outgrown_starts_from_the_range() {
        let range = sidebar_width_range(600.0);
        assert_eq!(dragged_sidebar_width(500.0, -10.0, range), 290.0);
    }
}
