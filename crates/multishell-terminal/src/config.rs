//! The user's Ghostty configuration: found and read by Ghostty's rules, then
//! turned into the settings a pane honours.

mod background_image;
mod bold_color;
mod cell_color;
mod clipboard_access;
mod code_points;
mod config_files;
mod config_line;
mod copy_on_select;
mod copy_replacements;
mod cursor_shape;
mod font_settings;
mod key_remaps;
mod key_trigger;
mod keybind_action;
mod keybind_set;
mod keybinds;
mod metric_adjustments;
mod middle_click_action;
mod modifier;
mod mouse_shift_capture;
mod padding;
mod padding_balance;
mod padding_color;
mod right_click_action;
mod scroll_multiplier;
mod scroll_to_bottom;
mod setting;
mod shell_integration_features;
mod string_escapes;
mod terminal_settings;
mod value;
mod window_action;

pub(crate) use background_image::{BackgroundImage, ImageFit};
pub(crate) use bold_color::BoldColor;
pub(crate) use cell_color::CellColor;
pub use clipboard_access::ClipboardAccess;
pub use copy_on_select::CopyOnSelect;
#[cfg(test)]
pub(crate) use font_settings::CodePointFont;
pub(crate) use font_settings::{ByFace, FaceStyle, FontSettings};
pub use keybind_action::{FileUse, KeybindAction, WrittenFile, WrittenPart};
pub(crate) use keybind_set::{Binding, Keybind, KeybindSet};
pub(crate) use keybinds::Keybinds;
#[cfg(test)]
pub(crate) use metric_adjustments::MetricAdjustment;
pub(crate) use metric_adjustments::{MetricAdjustments, adjusted, adjusted_length};
pub use middle_click_action::MiddleClickAction;
pub(crate) use mouse_shift_capture::MouseShiftCapture;
pub(crate) use padding_balance::PaddingBalance;
pub(crate) use padding_color::PaddingColor;
pub use right_click_action::RightClickAction;
pub(crate) use scroll_multiplier::ScrollMultiplier;
pub(crate) use setting::Setting;
pub(crate) use terminal_settings::ReadSettings;
pub use terminal_settings::TerminalSettings;
pub use window_action::WindowAction;
