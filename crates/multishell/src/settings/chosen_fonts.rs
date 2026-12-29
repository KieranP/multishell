//! The font and size of the terminal, the file tabs and the interface, as the Appearance page and
//! the helper's requests both change them.

use gpui::App;
use multishell_ui::appearance::Appearance;
use multishell_ui::fonts::chosen_ui_font_family;
use multishell_ui::metrics::Metrics;

use super::page_controls::write_store;

#[derive(Clone, Copy)]
pub(crate) enum FontUse {
    Terminal,
    File,
    Interface,
}

pub(crate) fn write_font(font_use: FontUse, name: Option<&str>, size: f64, cx: &mut App) {
    match font_use {
        FontUse::Terminal => write_store(|store| store.set_terminal_font(name, size), cx),
        FontUse::File => write_store(|store| store.set_file_font(name, size), cx),
        FontUse::Interface => {
            write_store(|store| store.set_ui_font(name, size), cx);
            let family = chosen_ui_font_family(name, cx);
            let appearance = cx.global_mut::<Appearance>();
            appearance.metrics = Metrics::new(size as f32);
            appearance.ui_font_family = family;
            cx.refresh_windows();
        }
    }
}
