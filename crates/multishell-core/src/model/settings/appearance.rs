use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// Multishell Dark: what a new state file starts with, and what a saved id
/// that no longer resolves falls back on.
pub const DEFAULT_THEME_ID: &str = "multishell.dark";
const DEFAULT_TERMINAL_FONT_SIZE: f64 = 13.0;
/// The chrome's text size where the user has set none.
pub const DEFAULT_UI_FONT_SIZE: f64 = 13.0;
/// What file tabs drew at the default UI size before they had their own.
pub const DEFAULT_FILE_FONT_SIZE: f64 = 12.0;

/// The app-wide look. The terminal font keeps `fontName` and `fontSize`, the keys it was
/// saved under before the UI font had its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredAppearance")]
pub struct SavedAppearance {
    #[serde(rename = "themeID")]
    pub theme_id: String,
    /// `None` uses the platform's default monospace face.
    #[serde(rename = "fontName", skip_serializing_if = "Option::is_none")]
    pub terminal_font_name: Option<String>,
    #[serde(rename = "fontSize")]
    pub terminal_font_size: f64,
    /// The family of every chrome text; `None` uses the system font.
    #[serde(rename = "uiFontName", skip_serializing_if = "Option::is_none")]
    pub ui_font_name: Option<String>,
    /// Sidebar, tabs and header. Every chrome measurement scales from it.
    #[serde(rename = "uiFontSize")]
    pub ui_font_size: f64,
    /// A file or All changes tab's text; `None` uses the platform's default
    /// monospace face.
    #[serde(rename = "fileFontName", skip_serializing_if = "Option::is_none")]
    pub file_font_name: Option<String>,
    #[serde(rename = "fileFontSize")]
    pub file_font_size: f64,
}

impl SavedAppearance {
    pub const TERMINAL_FONT_SIZES: RangeInclusive<f64> = 9.0..=24.0;
    pub const UI_FONT_SIZES: RangeInclusive<f64> = 10.0..=18.0;
    pub const FILE_FONT_SIZES: RangeInclusive<f64> = 9.0..=24.0;
}

impl Default for SavedAppearance {
    fn default() -> SavedAppearance {
        SavedAppearance {
            theme_id: DEFAULT_THEME_ID.to_owned(),
            terminal_font_name: None,
            terminal_font_size: DEFAULT_TERMINAL_FONT_SIZE,
            ui_font_name: None,
            ui_font_size: DEFAULT_UI_FONT_SIZE,
            file_font_name: None,
            file_font_size: DEFAULT_FILE_FONT_SIZE,
        }
    }
}

/// The state file's shape: each key may be absent or `null`, read as its
/// default, and a size out of range is brought into it on load.
#[derive(Deserialize)]
struct StoredAppearance {
    #[serde(rename = "themeID")]
    theme_id: Option<String>,
    #[serde(rename = "fontName")]
    terminal_font_name: Option<String>,
    #[serde(rename = "fontSize")]
    terminal_font_size: Option<f64>,
    #[serde(rename = "uiFontName")]
    ui_font_name: Option<String>,
    #[serde(rename = "uiFontSize")]
    ui_font_size: Option<f64>,
    #[serde(rename = "fileFontName")]
    file_font_name: Option<String>,
    #[serde(rename = "fileFontSize")]
    file_font_size: Option<f64>,
}

impl From<StoredAppearance> for SavedAppearance {
    fn from(saved: StoredAppearance) -> SavedAppearance {
        let size = |size: Option<f64>, default: f64, range: RangeInclusive<f64>| {
            size.unwrap_or(default).clamp(*range.start(), *range.end())
        };
        SavedAppearance {
            theme_id: saved
                .theme_id
                .unwrap_or_else(|| DEFAULT_THEME_ID.to_owned()),
            terminal_font_name: saved.terminal_font_name,
            terminal_font_size: size(
                saved.terminal_font_size,
                DEFAULT_TERMINAL_FONT_SIZE,
                SavedAppearance::TERMINAL_FONT_SIZES,
            ),
            ui_font_name: saved.ui_font_name,
            ui_font_size: size(
                saved.ui_font_size,
                DEFAULT_UI_FONT_SIZE,
                SavedAppearance::UI_FONT_SIZES,
            ),
            file_font_name: saved.file_font_name,
            file_font_size: size(
                saved.file_font_size,
                DEFAULT_FILE_FONT_SIZE,
                SavedAppearance::FILE_FONT_SIZES,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::shared::json::file_bytes;

    fn read(json: &str) -> SavedAppearance {
        serde_json::from_str(json).unwrap()
    }

    fn written(appearance: &SavedAppearance) -> Value {
        serde_json::to_value(appearance).unwrap()
    }

    #[test]
    fn an_appearance_without_a_ui_font_size_gets_the_default() {
        let appearance = read(r#"{ "themeID": "multishell.light", "fontSize": 15 }"#);
        assert_eq!(appearance.theme_id, "multishell.light");
        assert_eq!(appearance.terminal_font_size, 15.0);
        assert_eq!(appearance.ui_font_size, DEFAULT_UI_FONT_SIZE);
        assert_eq!(appearance.terminal_font_name, None);
    }

    #[test]
    fn the_terminal_font_is_read_and_written_under_the_keys_earlier_builds_wrote() {
        let saved = read(r#"{ "fontName": "Menlo", "fontSize": 15 }"#);
        assert_eq!(saved.terminal_font_name.as_deref(), Some("Menlo"));
        assert_eq!(saved.terminal_font_size, 15.0);
        let written = written(&saved);
        assert_eq!(written["fontName"], "Menlo");
        assert_eq!(written["fontSize"], 15.0);
    }

    #[test]
    fn the_file_font_is_its_own_setting_apart_from_the_ui_size() {
        let older = read(r#"{ "uiFontSize": 16 }"#);
        assert_eq!(older.file_font_name, None);
        assert_eq!(older.file_font_size, DEFAULT_FILE_FONT_SIZE);

        let saved = read(r#"{ "fileFontName": "Menlo", "fileFontSize": 15 }"#);
        assert_eq!(saved.file_font_name.as_deref(), Some("Menlo"));
        assert_eq!(saved.file_font_size, 15.0);
        assert_eq!(written(&saved)["fileFontName"], "Menlo");
    }

    #[test]
    fn font_sizes_outside_their_range_are_brought_into_it_on_load() {
        let saved = read(r#"{ "fontSize": 200, "uiFontSize": 0, "fileFontSize": -4 }"#);
        assert_eq!(
            saved.terminal_font_size,
            *SavedAppearance::TERMINAL_FONT_SIZES.end()
        );
        assert_eq!(saved.ui_font_size, *SavedAppearance::UI_FONT_SIZES.start());
        assert_eq!(
            saved.file_font_size,
            *SavedAppearance::FILE_FONT_SIZES.start()
        );
    }

    #[test]
    fn the_ui_font_family_is_kept_and_an_older_file_has_none() {
        assert_eq!(read(r#"{ "uiFontSize": 16 }"#).ui_font_name, None);
        let saved = read(r#"{ "uiFontName": "Avenir Next" }"#);
        assert_eq!(saved.ui_font_name.as_deref(), Some("Avenir Next"));
        assert_eq!(written(&saved)["uiFontName"], "Avenir Next");
    }

    #[test]
    fn a_value_of_the_wrong_type_fails_the_read_and_null_reads_as_the_default() {
        assert!(serde_json::from_str::<SavedAppearance>(r#"{ "fontSize": "big" }"#).is_err());
        assert!(serde_json::from_str::<SavedAppearance>(r#"{ "themeID": 3 }"#).is_err());
        assert_eq!(
            read(r#"{ "themeID": null, "fontSize": null }"#),
            SavedAppearance::default()
        );
    }

    #[test]
    fn the_default_is_written_with_its_sizes_and_theme_and_no_font_names() {
        let bytes = String::from_utf8(file_bytes(&SavedAppearance::default()).unwrap()).unwrap();
        assert_eq!(
            bytes,
            "{\n  \"fileFontSize\" : 12,\n  \"fontSize\" : 13,\n  \"themeID\" : \"multishell.dark\",\n  \"uiFontSize\" : 13\n}"
        );
        assert_eq!(
            written(&read(r#"{ "fontName": "Menlo" }"#))["fontName"],
            json!("Menlo")
        );
    }
}
