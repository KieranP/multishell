//! A worktree's tabs: its groups side by side, the strip over each, and the
//! pane tree under it. See docs/design/tabs-and-groups/.

mod closing;
#[cfg(target_os = "macos")]
mod extra_mouse_buttons;
mod group_view;
mod keyed_changes;
mod navigation;
mod no_tabs_placeholder;
mod open_panes;
mod split_drag;
mod split_math;
mod strip_buttons;
mod strip_content;
mod strip_layout;
mod strip_metrics;
mod tab_area;
mod tab_drag;
mod tab_glyph;
mod tab_menus;
mod tab_state;
mod tab_strip;
mod tab_title;

#[cfg(target_os = "macos")]
pub(crate) use extra_mouse_buttons::follow_extra_mouse_buttons;
pub(crate) use navigation::{TabPosition, numbered_panes};
pub(crate) use open_panes::{OpenPanes, SessionLost};
pub(crate) use split_math::{
    MINIMUM_PANE_LENGTH, SPLIT_DIVIDER_THICKNESS, ShareRefusal, available as split_room,
    drawn_length, share_refusal, sizes as split_sizes,
};
pub(crate) use strip_layout::TabStripLayout;
#[cfg(test)]
pub(crate) use strip_metrics::strip_button_hover_inset;
pub(crate) use tab_area::{PanePlace, PaneRow, ShowTab, TabArea, show_tab_shortcuts};
pub(crate) use tab_drag::{DraggedTab, worktree_takes_dragged_tab};
pub(crate) use tab_state::{dot_color_key, dot_kind};
pub(crate) use tab_title::{pane_title, raw_pane_title};
