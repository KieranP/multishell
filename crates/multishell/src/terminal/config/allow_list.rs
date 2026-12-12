/// What a user's file may set. An allow list, since a deny list would have to
/// grow with Ghostty; see Docs/design/terminals/engine-and-config.md.
const PREFIXES: &[&str] = &[
    "adjust-",
    "background",
    "bell-",
    "clipboard-",
    "cursor-",
    "font-",
    "link",
    "mouse-",
    "palette",
    "resize-overlay",
    "scrollback-",
    "search-",
    "selection-",
    "window-padding-",
];

/// `env` is left off deliberately: a file setting one of the variables naming
/// a session would break its reports.
const KEYS: &[&str] = &[
    "abnormal-command-exit-runtime",
    "alpha-blending",
    "bold-color",
    "click-repeat-interval",
    "copy-on-select",
    "enquiry-response",
    "faint-opacity",
    "focus-follows-mouse",
    "foreground",
    "freetype-load-flags",
    "grapheme-width-method",
    "image-storage-limit",
    "key-remap",
    "keybind",
    "language",
    "macos-auto-secure-input",
    "macos-option-as-alt",
    "middle-click-action",
    "minimum-contrast",
    "osc-color-report-format",
    "progress-style",
    "right-click-action",
    "scroll-to-bottom",
    "scrollbar",
    "shell-integration-features",
    "term",
    "title-report",
    "vt-kam-allowed",
    "window-colorspace",
    "window-vsync",
];

pub(crate) fn is_allowed(key: &str) -> bool {
    KEYS.contains(&key) || PREFIXES.iter().any(|prefix| key.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_key_and_a_key_in_a_listed_family_are_allowed() {
        assert!(is_allowed("keybind"));
        assert!(is_allowed("cursor-style"));
        assert!(is_allowed("palette"));
        assert!(is_allowed("window-padding-x"));
    }

    #[test]
    fn keys_that_shape_the_window_or_the_session_are_not_allowed() {
        assert!(!is_allowed("command"));
        assert!(!is_allowed("env"));
        assert!(!is_allowed("window-decoration"));
        assert!(!is_allowed("custom-shader"));
        assert!(!is_allowed("shell-integration"));
    }
}
