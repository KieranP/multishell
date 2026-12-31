//! The desktop where GPUI does not reach it, each system's way behind one function.
// `make lint` checks the crate without the stand-ins too.
#![cfg_attr(
    feature = "test-support",
    allow(
        dead_code,
        unreachable_pub,
        reason = "a stand-in leaves what it stands in for uncalled"
    )
)]
#![cfg_attr(
    test,
    allow(
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

use std::fmt::Display;

mod about_panel;
mod accent_color;
mod banners;
mod beep;
#[cfg(target_os = "macos")]
mod bring_all_to_front;
mod bring_app_forward;
mod clock;
mod command_failure;
pub mod command_line_tool;
mod composited_glyph;
mod composited_rectangle;
mod composition;
mod control_click;
mod copied_images;
#[cfg(feature = "test-support")]
mod desktop_asks;
mod dictionary_words;
mod dock_badge;
mod double_click;
#[cfg(target_os = "macos")]
mod help_menu;
mod key_characters;
#[cfg(target_os = "macos")]
mod key_panel;
mod keyboard_navigation;
#[cfg(all(target_os = "macos", any(test, not(feature = "test-support"))))]
mod layers_over_window;
#[cfg(target_os = "macos")]
mod light_or_dark;
#[cfg(any(not(target_os = "macos"), test))]
mod locale_conventions;
#[cfg(target_os = "macos")]
mod minimize_all;
mod modifier_side;
mod native_key;
mod native_window;
mod notification_permission;
mod number_separators;
mod opening;
#[cfg(target_os = "macos")]
mod option_items;
mod pasteable_types;
#[cfg(target_os = "macos")]
mod picture_decoding;
mod quitting;
#[cfg(target_os = "macos")]
mod raised_alert;
mod reduce_motion;
pub mod resource_usage;
#[cfg(target_os = "macos")]
mod secure_event_input;
mod secure_keyboard;
pub mod selection_clipboard;
#[cfg(target_os = "linux")]
mod settings_portal;
#[cfg(target_os = "macos")]
mod shared_application;
mod signpost;
#[cfg(target_os = "macos")]
mod standard_about_panel;
#[cfg(target_os = "macos")]
mod system_quit;
mod title_bar_double_click;
#[cfg(target_os = "macos")]
mod undocumented_window_actions;
#[cfg(target_os = "macos")]
mod unheard_input;
#[cfg(target_os = "macos")]
pub mod web_page;
mod window_capture;

pub use about_panel::show_about_panel;
#[cfg(feature = "test-support")]
pub use accent_color::choose_accent_color_for_test;
pub use accent_color::{accent_color, focus_ring_color};
pub use banners::{Banner, dismiss_banner, dismiss_every_banner, init_banners, show_banner};
pub use beep::beep;
#[cfg(target_os = "macos")]
pub use bring_all_to_front::bring_all_to_front;
pub use bring_app_forward::bring_app_forward;
pub use clock::{local_moment, written_moment, written_moment_to_the_second};
pub use command_failure::CommandFailure;
#[cfg(feature = "test-support")]
pub use composited_glyph::composited_glyphs_for_test;
pub use composited_glyph::{CompositedGlyph, GlyphMotion, GlyphStroke, PlacedGlyph};
#[cfg(feature = "test-support")]
pub use composited_rectangle::composited_rectangles_for_test;
pub use composited_rectangle::{CompositedRectangle, PlacedRectangle};
pub use composition::discard_composition;
#[cfg(feature = "test-support")]
pub use control_click::hold_control_click_for_test;
pub use control_click::is_control_click;
pub use copied_images::{CopiedImages, copied_images};
#[cfg(feature = "test-support")]
pub use desktop_asks::{
    application_opens_for_test, beeps_for_test, brings_forward_for_test, browser_opens_for_test,
    default_application_opens_for_test, discarded_compositions_for_test, opened_urls_for_test,
    quits_for_test, revealed_paths_for_test, text_editor_opens_for_test,
};
pub use dictionary_words::dictionary_words;
pub use dock_badge::show_badge;
pub use double_click::double_click_interval;
#[cfg(target_os = "macos")]
pub use help_menu::name_help_menu;
pub use key_characters::{key_character, only_character};
#[cfg(target_os = "macos")]
pub use key_panel::close_key_panel;
pub use keyboard_navigation::is_keyboard_navigation_on;
#[cfg(feature = "test-support")]
pub use keyboard_navigation::turn_keyboard_navigation_on_for_test;
#[cfg(target_os = "macos")]
pub use minimize_all::minimize_all;
pub use modifier_side::{KeySide, moved_modifier_side};
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub use native_key::hold_native_key_for_test;
pub use native_key::{KeyMotion, NativeKey, native_key};
#[cfg(feature = "test-support")]
pub use native_window::{
    are_native_controls_dark_for_test, is_close_button_enabled_for_test, minimize_for_test,
    places_asked_for_test, spare_buffer_releases_for_test,
};
pub use native_window::{
    is_minimized, place_window, prepare_drawn_layer, release_spare_buffers,
    set_close_button_enabled, set_native_controls_dark,
};
pub use notification_permission::{
    NotificationPermission, PermissionAnswer, PermissionDesk, SystemPermissionDesk,
};
pub use number_separators::{decimal_separator, grouped_thousands, grouping_separator};
pub use opening::OpenFailure;
pub use opening::applications::{has_application, open_in_application};
#[cfg(any(target_os = "linux", feature = "test-support"))]
pub use opening::browser::open_in_browser;
#[cfg(feature = "test-support")]
pub use opening::browser::refuse_browser_for_test;
#[cfg(feature = "test-support")]
pub use opening::default_application::REFUSED_HOST_FOR_TEST;
pub use opening::default_application::{
    open_in_default_application, open_url, reveal_in_file_browser,
};
pub use opening::text_editor::open_in_text_editor;
#[cfg(target_os = "macos")]
pub use option_items::show_with_option;
pub use pasteable_types::has_something_to_paste;
#[cfg(target_os = "macos")]
pub use picture_decoding::{DecodedPicture, decode_picture};
pub use quitting::{keep_running, quit};
#[cfg(target_os = "macos")]
pub use raised_alert::RaisedAlert;
pub use reduce_motion::refresh_reduce_motion;
pub use secure_keyboard::SecureKeyboard;
pub use signpost::signpost;
#[cfg(target_os = "macos")]
pub use system_quit::take_system_quits;
#[cfg(feature = "test-support")]
pub use title_bar_double_click::count_title_bar_double_clicks_for_test;
pub use title_bar_double_click::title_bar_double_clicked;
#[cfg(target_os = "macos")]
pub use undocumented_window_actions::{arrange_in_front, zoom_all};
#[cfg(target_os = "macos")]
pub use unheard_input::{UnheardButton, hear_unheard_input};
pub use window_capture::{
    CaptureError, CapturedWindow, SHOWS_WINDOW_FOR_CAPTURE, capture_window, is_capturing_window,
    when_capturable,
};

/// Takes a failure that comes once the call has returned: what was being done, and the error.
type Logger = fn(&str, &dyn Display);
