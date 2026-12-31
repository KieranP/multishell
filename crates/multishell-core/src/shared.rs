//! What the model and the catalogues are built from, knowing neither: plain
//! values and serde verbs, such as ids, dates and layouts.

pub(crate) mod choice;
pub mod command_word;
pub mod continuous_instant;
pub mod cycle_direction;
pub mod decoding;
mod empty_object_enum;
pub(crate) mod file_url;
pub mod files_panel;
pub mod hex_digest;
pub mod id;
pub mod json;
pub mod layout;
pub mod listed_paths;
pub mod mode_changes;
pub mod path_id;
pub(crate) mod platform;
pub mod printable_text;
pub mod printed_position;
pub(crate) mod seconds_since_2001;
pub mod system_words;
pub mod terminal;
pub mod text;
pub mod utc_time;
pub mod wire_path;
