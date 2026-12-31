//! What every part of the window is drawn with, such as its theme, sizes and
//! glyphs. Nothing here knows a feature of the app.
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

pub mod appearance;
pub mod autoscroll;
pub mod clipboard;
pub mod components;
pub mod control_words;
pub mod cursor_blink;
pub mod fonts;
pub mod icons;
pub mod installed_faces;
pub mod installed_families;
pub mod key_binding;
pub mod keyboard_layout;
pub mod line_breaks;
pub mod metrics;
pub mod motion;
#[cfg(any(test, feature = "test-support"))]
pub mod nodes_for_test;
pub mod path_fit;
pub mod periodic_redraw;
pub mod picker_glyphs;
pub mod selection_keys;
pub mod sized_text;
mod state_dot_rings;
pub mod text_width;
pub mod theme;
