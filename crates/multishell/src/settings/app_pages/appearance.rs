//! All Projects' Appearance page: the theme, and a font and size for each of
//! the terminal, the file tabs and the interface.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, Context, FontFeatures, SharedString, prelude::*, px};
use multishell_core::model::settings::SavedAppearance;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::ContextMenuItem;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    SettingsButtonStyle, glyph_button, glyph_slot, text_button,
};
use multishell_ui::components::settings_style::form::{FormRow, ROW_TEXT_SIZE, labelled_row};
use multishell_ui::components::slider::{SliderColors, slider};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;

use super::titled;
use crate::settings::fonts::{SuitedFamilies, find_fonts, font_options, known_fonts};
use crate::settings::window::{ChoiceWrite, SettingsView, write_store};
use crate::themes::{
    apply_theme, every_theme, open_themes_folder, reload_user_themes, theme_or_default,
};
use crate::words::t;

const POINTS_WIDTH: f32 = 40.0;

fn slider_colors(colors: SettingsColors) -> SliderColors {
    SliderColors {
        track: colors.switch_off,
        filled: colors.accent,
        knob: gpui::white(),
        tick: colors.faint_text.opacity(0.75),
    }
}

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
            let family = multishell_ui::appearance::chosen_ui_font_family(name, cx);
            let appearance = cx.global_mut::<Appearance>();
            appearance.metrics = Metrics::new(size as f32);
            appearance.ui_font_family = family;
            cx.refresh_windows();
        }
    }
}

fn font_rows(
    view: &mut SettingsView,
    font_use: FontUse,
    saved_font: (Option<String>, f64),
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<FormRow> {
    let (name, size) = saved_font;
    let (font_id, size_id, font_label, size_label, font_info, size_info, default_label, sizes) =
        match font_use {
            FontUse::Terminal => (
                "appearance-terminal-font",
                "appearance-terminal-size",
                t!("appearance-terminal-font"),
                t!("appearance-terminal-size"),
                t!("appearance-font-info"),
                t!("appearance-terminal-size-info"),
                t!("option-system-monospace"),
                SavedAppearance::TERMINAL_FONT_SIZES,
            ),
            FontUse::File => (
                "appearance-file-font",
                "appearance-file-size",
                t!("appearance-file-font"),
                t!("appearance-file-size"),
                t!("appearance-file-font-info"),
                t!("appearance-file-size-info"),
                t!("option-system-monospace"),
                SavedAppearance::FILE_FONT_SIZES,
            ),
            FontUse::Interface => (
                "appearance-ui-font",
                "appearance-ui-size",
                t!("appearance-ui-font"),
                t!("appearance-ui-size"),
                t!("appearance-ui-font-info"),
                t!("appearance-ui-size-info"),
                t!("option-system-font"),
                SavedAppearance::UI_FONT_SIZES,
            ),
        };
    let suited = match font_use {
        FontUse::Terminal | FontUse::File => SuitedFamilies::Monospaced,
        FontUse::Interface => SuitedFamilies::Proportional,
    };
    let options = font_options(default_label, name.as_deref(), suited, known_fonts(cx));
    let title = options
        .suited
        .iter()
        .chain(&options.others)
        .find(|(_, family)| *family == name)
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    let write: ChoiceWrite<Option<String>> = Rc::new(move |name, cx| {
        write_font(font_use, name.as_deref(), size, cx);
    });
    let mut items = view.choices(options.suited, &name, write.clone(), colors, cx);
    if !options.others.is_empty() {
        items.push(ContextMenuItem::Separator);
        items.extend(view.choices(options.others, &name, write, colors, cx));
    }
    let refresh = glyph_button(
        SharedString::from(format!("{font_id}-refresh")),
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| find_fonts(cx))
    .into_any_element();
    let kept_name = name.clone();
    let size_slider = slider(
        size_id,
        size_label.clone(),
        size,
        sizes,
        slider_colors(colors),
        Rc::new(move |size, _, cx| write_font(font_use, kept_name.as_deref(), size, cx)),
    )
    .flex_1()
    .into_any_element();
    let points = read_text(
        "points",
        t!("appearance-points", size = size.round() as i64),
    )
    .flex_none()
    .w(px(POINTS_WIDTH))
    .text_right()
    .font_features(FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)])))
    .text_size(px(ROW_TEXT_SIZE))
    .text_color(colors.text)
    .into_any_element();
    vec![
        labelled_row(
            font_id,
            font_label.clone(),
            Some(font_info.into()),
            vec![
                view.pop_up(font_id, font_label, title, true, items, colors, cx),
                refresh,
            ],
            colors,
        ),
        labelled_row(
            size_id,
            size_label,
            Some(size_info.into()),
            vec![size_slider, points],
            colors,
        ),
    ]
}

pub(super) fn groups(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let themes = every_theme(cx);
    let chosen = workspace.appearance.theme_id.clone();
    let options: Vec<(String, String)> = themes
        .iter()
        .map(|it| (it.name().to_owned(), it.id().to_owned()))
        .collect();
    let title = theme_or_default(&chosen, cx).name().to_owned();
    let items = view.choices(
        options,
        &chosen,
        Rc::new(|id: String, cx: &mut App| {
            apply_theme(theme_or_default(&id, cx), cx);
        }),
        colors,
        cx,
    );
    let theme_row = labelled_row(
        "appearance-theme",
        t!("appearance-theme"),
        Some(t!("appearance-theme-info").into()),
        vec![
            view.pop_up(
                "appearance-theme",
                t!("appearance-theme"),
                title,
                true,
                items,
                colors,
                cx,
            ),
            glyph_slot(),
        ],
        colors,
    );
    let open_folder = text_button(
        "appearance-open-folder",
        t!("appearance-open-folder"),
        SettingsButtonStyle::Plain,
        true,
        colors,
    )
    .on_click(|_, _, cx| open_themes_folder(cx))
    .into_any_element();
    let reload = glyph_button(
        "appearance-reload-themes",
        Icon::Refresh,
        t!("appearance-reload-themes"),
        colors,
    )
    .on_click(|_, _, cx| reload_user_themes(cx))
    .into_any_element();
    let files_row = labelled_row(
        "appearance-theme-files",
        t!("appearance-theme-files"),
        Some(t!("appearance-theme-files-info").into()),
        vec![open_folder, reload],
        colors,
    );
    let saved = &workspace.appearance;
    let terminal = font_rows(
        view,
        FontUse::Terminal,
        (saved.terminal_font_name.clone(), saved.terminal_font_size),
        colors,
        cx,
    );
    let file = font_rows(
        view,
        FontUse::File,
        (saved.file_font_name.clone(), saved.file_font_size),
        colors,
        cx,
    );
    let interface = font_rows(
        view,
        FontUse::Interface,
        (saved.ui_font_name.clone(), saved.ui_font_size),
        colors,
        cx,
    );
    vec![
        titled(
            t!("appearance-section-theme"),
            vec![theme_row, files_row],
            colors,
        ),
        titled(t!("appearance-section-terminal"), terminal, colors),
        titled(t!("appearance-section-file-tabs"), file, colors),
        titled(t!("appearance-section-interface"), interface, colors),
    ]
}
