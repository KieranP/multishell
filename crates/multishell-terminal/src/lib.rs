//! The window's terminal: libghostty's screen fed with a session's output, the
//! user's Ghostty settings, and the painting of the grid. It knows no session.
#![cfg_attr(
    test,
    allow(
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

pub mod active_keybinds;
pub mod background_image;
mod cell_sprites;
pub mod composed_text;
pub mod config;
mod cursor_place;
mod font_lines;
pub mod frame;
pub mod grid_geometry;
pub mod input;
mod line_metrics;
pub mod links;
pub mod loaded_settings;
pub mod named_faces;
pub mod pane_fonts;
pub mod pane_layout;
pub mod pane_painter;
mod path_links;
pub mod pointer_routing;
pub mod pointer_style;
mod row_layout;
mod row_lines;
pub mod screen;
mod shaped_characters;
mod svg_path;
mod symbols;
pub mod terminal_colors;
pub mod terminal_font;
#[cfg(test)]
mod test_support;
pub mod wheel_scroll;
