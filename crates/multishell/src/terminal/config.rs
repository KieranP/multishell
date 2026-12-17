//! The user's Ghostty configuration: found and read by Ghostty's rules, then
//! turned into the settings a pane honours.

mod allow_list;
mod background_image;
mod bold_color;
mod cell_color;
mod clipboard_access;
mod config_files;
mod config_line;
mod copy_on_select;
mod cursor_shape;
mod font_settings;
mod key_remaps;
mod key_trigger;
mod keybind_action;
mod keybind_set;
mod keybinds;
mod metric_adjustments;
mod middle_click_action;
mod mouse_shift_capture;
mod padding;
mod padding_balance;
mod right_click_action;
mod scroll_multiplier;
mod scroll_to_bottom;
mod setting;
mod shell_integration_features;
mod terminal_settings;
mod value;
mod window_action;

pub(crate) use background_image::{BackgroundImage, ImageFit};
pub(crate) use bold_color::BoldColor;
pub(crate) use cell_color::CellColor;
pub(crate) use clipboard_access::ClipboardAccess;
#[cfg(test)]
pub(crate) use copy_on_select::CopyOnSelect;
#[cfg(test)]
pub(crate) use font_settings::CodePointFont;
pub(crate) use font_settings::{ByFace, FaceStyle, FontSettings};
pub(crate) use keybind_action::{FileUse, KeybindAction, WrittenFile, WrittenPart};
pub(crate) use keybind_set::{Binding, Keybind, KeybindSet};
pub(crate) use keybinds::Keybinds;
#[cfg(test)]
pub(crate) use metric_adjustments::MetricAdjustment;
pub(crate) use metric_adjustments::{MetricAdjustments, adjusted};
pub(crate) use middle_click_action::MiddleClickAction;
pub(crate) use mouse_shift_capture::MouseShiftCapture;
pub(crate) use padding_balance::{PaddingBalance, PaddingColor};
pub(crate) use right_click_action::RightClickAction;
pub(crate) use scroll_multiplier::ScrollMultiplier;
pub(crate) use terminal_settings::TerminalSettings;
pub(crate) use window_action::WindowAction;
