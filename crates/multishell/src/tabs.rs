//! A worktree's tabs: their order and rules, the strip that draws them, and
//! the area under it. See Docs/design/tabs-and-groups/.

mod no_tabs_placeholder;
mod strip_layout;
mod tab_area;
mod tab_state;
mod tab_strip;
mod tab_title;
mod worktree_tabs;

pub(crate) use strip_layout::TabStripWidths;
pub(crate) use tab_area::{KEY_CONTEXT, PanePlace, PaneRow, TabArea, shortcuts};
pub(crate) use tab_state::{dot_color_key, dot_kind};
