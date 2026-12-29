//! The words a control says whatever it is for, which the app gives in its own language as it
//! starts.

use gpui::Global;

pub struct ControlWords {
    pub copy: String,
    pub cut: String,
    pub paste: String,
    pub more_info: String,
    /// Under a sheet's text while its end is out of sight.
    pub more_below: String,
}

impl Global for ControlWords {}
