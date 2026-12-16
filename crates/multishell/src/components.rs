//! Controls GPUI lacks, drawn in the app's theme and reused across features.

pub(crate) mod block_button;
pub(crate) mod breadcrumb_chevron;
pub(crate) mod check_box;
pub(crate) mod context_menu;
pub(crate) mod corner_badge;
pub(crate) mod cover_header;
pub(crate) mod dashed_outline;
pub(crate) mod disclosure_chevron;
#[cfg(any(target_os = "linux", test))]
pub(crate) mod drawn_alert;
pub(crate) mod empty_drag_preview;
pub(crate) mod empty_page;
pub(crate) mod field_well;
pub(crate) mod filled_button;
pub(crate) mod find_bar;
pub(crate) mod glyph_button;
pub(crate) mod glyph_tabs;
pub(crate) mod grouped_form;
pub(crate) mod hover_popover;
pub(crate) mod knob_toggle;
pub(crate) mod line_counts;
pub(crate) mod middle_cut_text;
pub(crate) mod panel_footer;
pub(crate) mod placeholder;
pub(crate) mod pop_up_button;
pub(crate) mod popover;
pub(crate) mod progress_spinner;
pub(crate) mod row_insertion;
pub(crate) mod screen_reader;
pub(crate) mod scroll_bar;
pub(crate) mod segmented_control;
pub(crate) mod sheet;
pub(crate) mod sheet_text;
pub(crate) mod slider;
pub(crate) mod split_divider;
pub(crate) mod state_dot;
pub(crate) mod system_button;
pub(crate) mod system_colors;
pub(crate) mod text_field;
pub(crate) mod text_highlight;
pub(crate) mod title_bar;
pub(crate) mod tooltip;

/// What a control runs on a click, boxed so a list of them can differ.
pub(crate) type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)>;
