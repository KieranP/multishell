//! All Projects' Appearance page: the theme, and a font and size for each of
//! the terminal, the file tabs and the interface.

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, prelude::*, px};
use multishell_core::model::settings::SavedAppearance;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::components::context_menu::ContextMenuItem;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    SettingsButtonStyle, glyph_button, glyph_slot, text_button,
};
use multishell_ui::components::settings_style::form::{FormRow, ROW_TEXT_SIZE, labelled_row};
use multishell_ui::components::slider::slider;
use multishell_ui::icons::Icon;
use multishell_ui::text_width::tabular_digits;

use crate::settings::choice_options::title_of;
use crate::settings::chosen_fonts::{FontUse, write_font};
use crate::settings::fonts::{SuitedFamilies, find_fonts, font_options, known_fonts};
use crate::settings::page_controls::ChoiceWrite;
use crate::settings::page_rows::{PopUpSetting, pop_up_row, titled};
use crate::settings::window::SettingsView;
use crate::themes::{
    apply_theme, every_theme, open_themes_folder, reload_user_themes, theme_or_default,
};
use crate::words::t;

const POINTS_WIDTH: f32 = 40.0;

/// What the font and size rows of one use say, and what they offer.
struct FontRowsContent {
    font_id: &'static str,
    font_label: String,
    font_info: String,
    /// The entry for no font of the user's own.
    system_font: String,
    suited: SuitedFamilies,
    size_id: &'static str,
    size_label: String,
    size_info: String,
    sizes: RangeInclusive<f64>,
}

impl FontRowsContent {
    fn of(font_use: FontUse) -> FontRowsContent {
        match font_use {
            FontUse::Terminal => FontRowsContent {
                font_id: "appearance-terminal-font",
                font_label: t!("appearance-terminal-font"),
                font_info: t!("appearance-font-info"),
                system_font: t!("option-system-monospace"),
                suited: SuitedFamilies::Monospaced,
                size_id: "appearance-terminal-size",
                size_label: t!("appearance-terminal-size"),
                size_info: t!("appearance-terminal-size-info"),
                sizes: SavedAppearance::TERMINAL_FONT_SIZES,
            },
            FontUse::File => FontRowsContent {
                font_id: "appearance-file-font",
                font_label: t!("appearance-file-font"),
                font_info: t!("appearance-file-font-info"),
                system_font: t!("option-system-monospace"),
                suited: SuitedFamilies::Monospaced,
                size_id: "appearance-file-size",
                size_label: t!("appearance-file-size"),
                size_info: t!("appearance-file-size-info"),
                sizes: SavedAppearance::FILE_FONT_SIZES,
            },
            FontUse::Interface => FontRowsContent {
                font_id: "appearance-ui-font",
                font_label: t!("appearance-ui-font"),
                font_info: t!("appearance-ui-font-info"),
                system_font: t!("option-system-font"),
                suited: SuitedFamilies::Proportional,
                size_id: "appearance-ui-size",
                size_label: t!("appearance-ui-size"),
                size_info: t!("appearance-ui-size-info"),
                sizes: SavedAppearance::UI_FONT_SIZES,
            },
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
    let FontRowsContent {
        font_id,
        font_label,
        font_info,
        system_font,
        suited,
        size_id,
        size_label,
        size_info,
        sizes,
    } = FontRowsContent::of(font_use);
    let options = font_options(system_font, name.as_deref(), suited, known_fonts(cx));
    let title = title_of(options.suited.iter().chain(&options.others), &name);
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
    let size_slider = slider(
        size_id,
        size_label.clone(),
        size,
        sizes,
        colors.slider(),
        Rc::new(move |size, _, cx| write_font(font_use, name.as_deref(), size, cx)),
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
    .font_features(tabular_digits())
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
    let chosen = theme_or_default(&workspace.appearance.theme_id, cx)
        .id()
        .to_owned();
    let options: Vec<(String, String)> = themes
        .iter()
        .map(|it| (it.name().to_owned(), it.id().to_owned()))
        .collect();
    let theme_row = pop_up_row(
        PopUpSetting {
            id: "appearance-theme",
            label: t!("appearance-theme"),
            info: t!("appearance-theme-info"),
            options,
            chosen: &chosen,
            is_enabled: true,
            write: Rc::new(|id: String, cx: &mut App| {
                apply_theme(theme_or_default(&id, cx), cx);
            }),
            beside: Some(glyph_slot()),
        },
        view,
        colors,
        cx,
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
