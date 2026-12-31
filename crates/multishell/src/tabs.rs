//! A worktree's tabs: its groups side by side, the strip over each, and the
//! pane tree under it. See docs/design/tabs-and-groups/.

mod closing;
mod drawn_group;
mod drop_bands;
#[cfg(target_os = "macos")]
mod extra_mouse_buttons;
mod file_views;
mod group_view;
mod keyboard_holder;
mod keyed_changes;
mod listed_pane;
mod navigation;
mod no_tabs_placeholder;
mod open_panes;
mod pane_tree_view;
mod split_drag;
mod split_math;
mod strip_buttons;
mod strip_content;
mod strip_layout;
mod strip_metrics;
mod strip_scroll;
mod tab_area;
mod tab_drag;
mod tab_drops;
mod tab_face;
mod tab_glyph;
mod tab_menus;
mod tab_rename;
mod tab_strip;
mod tab_title;

#[cfg(target_os = "macos")]
pub(crate) use extra_mouse_buttons::follow_extra_mouse_buttons;
pub(crate) use file_views::FileTabView;
#[cfg(test)]
pub(crate) use listed_pane::sample_pane_row;
pub(crate) use listed_pane::{PaneRow, listed_panes};
pub(crate) use navigation::TabPosition;
#[cfg(test)]
pub(crate) use open_panes::note_open_panes;
pub(crate) use open_panes::{OpenPaneIds, OpenPanes, SessionLost};
pub(crate) use split_math::{
    MINIMUM_PANE_LENGTH, ShareRefusal, drawn_length, share_refusal, split_room,
};
pub(crate) use strip_layout::TabStripLayout;
#[cfg(test)]
pub(crate) use strip_metrics::strip_button_hover_inset;
#[cfg(target_os = "macos")]
pub(crate) use tab_area::focus_group;
pub(crate) use tab_area::{ShowTab, TabArea, show_tab_shortcuts};
pub(crate) use tab_drag::{DraggedTab, worktree_takes_dragged_tab};
pub(crate) use tab_title::{pane_title, raw_pane_title};
