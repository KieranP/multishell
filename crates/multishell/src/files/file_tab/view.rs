//! What a file tab draws: its bar over the file's rows, its image or a
//! notice, and the find bar floating over the rows or the page.

use gpui::{
    AnyElement, App, Context, Div, IntoElement, Render, Stateful, StyledText, Window, div, img,
    prelude::*, px,
};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::tab_stepping::moving_on_from;
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_ui::metrics::{HAIRLINE_THICKNESS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::super::diff_view::RowsLook;
use super::super::drag_selecting::DragSelecting;
use super::super::file_reads::shows_split;
use super::super::image_copies::{ImageCopies, ImageCopy, ImageSide};
use super::super::notice::file_tab_button;
use super::super::row_colors::RowColors;
use super::super::sideways_scroll::{ColumnsLook, MeasuredColumns, dress_columns};
use super::super::{KEY_CONTEXT, file_font};
use super::menus::FileTabMenu;
use super::{FileTab, Shown};
use crate::find::{HasFindBar, find_overlay, hears_find_actions};
use crate::hosts::is_on_this_machine;

const IMAGE_INSET: f32 = 16.0;
const IMAGE_CAPTION_GAP: f32 = 8.0;
const NOTICE_BUTTON_GAP: f32 = 10.0;
const NOTICE_SIDE_INSET: f32 = 24.0;
const NOTICE_TOP_INSET: f32 = 40.0;

impl FileTab {
    /// The columns of the rows shown, measured again only where they or their look changed;
    /// `None` with no rows.
    pub(super) fn measure_columns(
        &mut self,
        window: &Window,
        cx: &App,
    ) -> Option<&MeasuredColumns> {
        let rows = self.rows()?.clone();
        let (font, font_size) = file_font(cx);
        let look = ColumnsLook {
            font,
            font_size,
            is_split: shows_split(&rows, cx),
        };
        self.measured_columns
            .take_if(|kept| !kept.are_of(&rows, &look));
        let measured = self
            .measured_columns
            .get_or_insert_with(|| MeasuredColumns::new(&rows, look, window));
        Some(measured)
    }

    fn text_body(&mut self, window: &mut Window, cx: &mut Context<FileTab>) -> AnyElement {
        let Some(rows) = &self.rows().cloned() else {
            return div().into_any_element();
        };
        self.settle_cards(rows, window, cx);
        let theme = cx.global::<Appearance>().theme;
        let (font, size) = file_font(cx);
        let Some(measured) = &self.measured_columns else {
            return div().into_any_element();
        };
        let mut columns = measured.columns.clone();
        let furthest_offset_x = measured.furthest_offset_x(self.width);
        if let Some(text) = self.text_to_show.take() {
            self.offset_x = measured.offset_x_showing(&text, self.offset_x, self.width, window);
        }
        dress_columns(
            &mut columns,
            Some((
                self.find.matches.clone(),
                self.find.selected_match().cloned(),
            )),
            |column| self.gutter.mark_in(column),
            self.shown_selection(cx),
        );
        let stepped = self.stepped_rows(cx);
        // A re-read or a saved scroll can leave the offset past a narrower file's text.
        self.offset_x = self.offset_x.clamp(0.0, furthest_offset_x);
        let look = RowsLook {
            offset_x: self.offset_x,
            stepped,
            ..RowsLook::new(theme, font, size, window)
        };
        self.rows_view(columns, look, furthest_offset_x, window, cx)
    }

    fn find_overlay(&self, cx: &mut Context<FileTab>) -> Option<impl IntoElement + use<>> {
        let field = self
            .find_field()
            .filter(|_| self.draws_find_bar(cx))?
            .clone();
        Some(find_overlay(&cx.entity(), field, self.find_count(cx), cx))
    }
}

/// Before beside After where the committed copy differs, else the one copy.
/// Each copy sized a point to a pixel at most, its caption under it.
fn image_body(copies: &ImageCopies, theme: &Theme, metrics: Metrics) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let captioned = |index: usize, copy: &ImageCopy, side: Option<ImageSide>| {
        let caption = copy.caption(side);
        div()
            .id(("image-copy", index))
            .role(gpui::Role::Image)
            .aria_label(caption.clone())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(IMAGE_CAPTION_GAP))
            .p(px(IMAGE_INSET))
            .child(
                div()
                    .debug_selector(|| "image-picture".to_owned())
                    .flex_shrink(1.0)
                    .min_h_0()
                    .w_full()
                    .max_w(px(copy.width as f32))
                    .aspect_ratio(copy.width as f32 / copy.height.max(1) as f32)
                    .child(
                        img(copy.image.clone())
                            .size_full()
                            .object_fit(gpui::ObjectFit::Contain),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "image-caption".to_owned())
                    .flex_none()
                    .max_w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .text_size(px(metrics.caption()))
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(caption),
            )
    };
    let divider = color(InterfaceColorKey::Border);
    div()
        .flex()
        .flex_row()
        .size_full()
        .children(
            copies
                .drawn()
                .into_iter()
                .enumerate()
                .flat_map(|(index, (copy, side))| {
                    let line = (index > 0).then(|| {
                        div()
                            .flex_none()
                            .w(px(HAIRLINE_THICKNESS))
                            .h_full()
                            .bg(divider)
                    });
                    line.into_iter()
                        .map(IntoElement::into_any_element)
                        .chain([captioned(index, copy, side).into_any_element()])
                }),
        )
        .into_any_element()
}

pub(super) fn notice(
    text: &str,
    button: Option<Stateful<Div>>,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(NOTICE_BUTTON_GAP))
        .px(px(NOTICE_SIDE_INSET))
        .py(px(NOTICE_TOP_INSET))
        .text_size(px(metrics.secondary()))
        .text_color(color(InterfaceColorKey::TextTertiary))
        .child(
            div()
                .id("notice-text")
                .debug_selector(|| "notice-text".to_owned())
                .max_w_full()
                .reads_as(text.to_owned())
                .child(StyledText::new(text.to_owned())),
        )
        .children(button)
        .into_any_element()
}

impl Render for FileTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<FileTab>) -> impl IntoElement {
        self.follow_layout(cx);
        self.settle_find_bar(window, cx);
        self.forget_scrolled_gutter();
        let content = self.bar_content(cx);
        let fit = self.bar_fit(&content, window, cx);
        // Its button leaves the bar as the switches come back to it.
        if !fit.moves_switches_to_menu && self.bar_menu == Some(FileTabMenu::ViewOptions) {
            self.bar_menu = None;
        }
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let background = RowColors::of(theme).background();
        let page = self.page_body(window, cx);
        let body = match &self.shown {
            Shown::Text(_) => page,
            Shown::Image(copies) => Some(image_body(copies, theme, metrics)),
            Shown::Notice(shown) => {
                let is_local = is_on_this_machine(&self.worktree, cx);
                let button = shown
                    .action
                    .filter(|action| action.is_offered(is_local))
                    .map(|action| {
                        let button = file_tab_button("file-tab-notice", action.label(), theme);
                        action.opened_by(button, &self.worktree, &self.path)
                    });
                Some(notice(&shown.text, button, theme, metrics))
            }
            Shown::Nothing => Some(div().into_any_element()),
        };
        let body = body.unwrap_or_else(|| self.text_body(window, cx));
        self.take_keyboard_from_undrawn_composer(window, cx);
        let overlay = self.find_overlay(cx);
        let menu = self.open_bar_menu(content.offered(), theme, metrics, cx);
        let text_menu = self.open_text_menu(theme, metrics, cx);
        div()
            .key_context(moving_on_from(KEY_CONTEXT))
            .track_focus(&self.focus_handle)
            .takes_keyboard_as_controls_are_pressed(&self.focus_handle)
            .when(self.takes_find(cx), |tab| {
                hears_find_actions(tab, FileTab::open_find_on_selection, cx)
            })
            .on_action(cx.listener(|view, _: &Copy, _, cx| view.copy_shown_selection(cx)))
            .on_action(cx.listener(|view, _: &SelectAll, _, cx| view.select_all_shown(cx)))
            .on_action(cx.listener(FileTab::scroll_text))
            .on_action(cx.listener(FileTab::grow_selection))
            .flex()
            .flex_col()
            .size_full()
            .bg(background)
            .child(self.bar(content, fit, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .children(overlay)
                    .children(menu)
                    .children(text_menu),
            )
    }
}
