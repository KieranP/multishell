//! What a file tab draws: its bar over the file's rows, its image or a
//! notice, and the find bar floating over the rows or the page.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Div, Hsla, IntoElement, Render, SharedString, Stateful, StyledText,
    Window, div, img, prelude::*, px, svg,
};
use multishell_core::model::settings::{ChangeScope, FileTabLayout, FileTabRendering};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::diff_rows::LineCounts;
use super::diff_view::{RowColors, RowsLook};
use super::file_tab::{FileTab, Shown, shows_split};
use super::file_tab_menus::FileTabMenu;
use super::image_copies::{ImageCopies, ImageCopy, ImageSide};
use super::notice::file_tab_button;
use super::sideways_scroll::{ColumnsLook, MeasuredColumns};
use super::text_selection::SelectedColumn;
use super::{KEY_CONTEXT, file_font};
use crate::appearance::Appearance;
use crate::components::line_counts::{line_counts, line_counts_in};
use crate::components::screen_reader::{DisabledControl, ScreenReaderText};
use crate::components::segmented_control::{
    DISABLED_OPACITY, SEGMENT_HEIGHT, Segment, SegmentedControlColors, disabled_segmented_control,
    segment_well, segment_well_width, segmented_control,
};
use crate::components::text_field::{Copy, SelectAll};
use crate::components::tooltip::WithTooltip;
use crate::find::{CloseFind, FindNext, FindPrevious, OpenFind, find_overlay};
use crate::git_state;
use crate::hosts::is_on_this_machine;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::spoken;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

pub(crate) const BAR_HEIGHT: f32 = 30.0;
pub(super) const BAR_LEADING: f32 = 12.0;
pub(super) const BAR_TRAILING: f32 = 8.0;
pub(super) const BAR_SPACING: f32 = 6.0;
const STEP_BUTTON_WIDTH: f32 = 28.5;
const STEP_GLYPH_SIDE: f32 = 12.0;
const IMAGE_INSET: f32 = 16.0;
const IMAGE_CAPTION_GAP: f32 = 8.0;
const NOTICE_BUTTON_GAP: f32 = 10.0;
const NOTICE_SIDE_INSET: f32 = 24.0;
const NOTICE_TOP_INSET: f32 = 40.0;

/// The folder a path sits in, leading to its name in the bar; `None` at the top.
pub(crate) fn folder_crumb(path: &str) -> Option<String> {
    let (folder, _) = path.rsplit_once('/')?;
    Some(format!("{} ›", folder.replace('/', " › ")))
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Spoken in words, as a bar's counts are no part of another label. Faded over a page, which
/// draws none of the changes counted.
pub(super) fn bar_line_counts(
    counts: LineCounts,
    is_faded: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let LineCounts { added, removed } = counts;
    let size = metrics.caption();
    let drawn = if is_faded {
        let faded =
            theme.interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::FileTab);
        line_counts_in([faded; 2], added, removed, false, size)
    } else {
        line_counts(added, removed, false, theme, size)
    };
    div()
        .id("line-counts")
        .debug_selector(|| "line-counts".to_owned())
        .when_some(
            spoken::line_counts(added, removed),
            ScreenReaderText::reads_as,
        )
        .flex_none()
        .child(drawn)
}

/// Branch has something to count against once the project's base is known.
pub(super) fn offers_change_scope(worktree: &WorktreeId, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .is_some_and(|worktree| git_state::default_branch_of(&worktree.project_id, cx).is_some())
}

impl FileTab {
    fn text_body(&mut self, window: &mut Window, cx: &mut Context<FileTab>) -> AnyElement {
        let Shown::Text(rows) = &self.shown else {
            return div().into_any_element();
        };
        let rows = &rows.clone();
        self.settle_cards(rows, window, cx);
        let theme = cx.global::<Appearance>().theme;
        let (family, size) = file_font(cx);
        let split = shows_split(rows, cx);
        let columns_look = ColumnsLook {
            font_family: family.clone(),
            font_size: size,
            is_split: split,
        };
        self.measured_columns
            .take_if(|kept| !kept.are_of(rows, &columns_look));
        let measured = self
            .measured_columns
            .get_or_insert_with(|| MeasuredColumns::new(rows, columns_look, window));
        let mut columns = measured.columns.clone();
        let furthest_offset_x = measured.furthest_offset_x(self.width);
        if let Some(text) = self.text_to_show.take() {
            self.offset_x = measured.offset_x_showing(&text, self.offset_x, self.width, window);
        }
        if let Some(searched) = columns.last_mut()
            && !self.find.matches.is_empty()
        {
            searched.matches = Some(Arc::new(self.find.matches.clone()));
            searched.selected_match = self.find.selected_match().cloned();
        }
        if let Some(selection) = self.shown_selection(cx)
            && let Some(column) = columns.get_mut(selection.column.index())
        {
            column.selected = Some(selection.range.clone());
        }
        for (index, column) in columns.iter_mut().enumerate() {
            let side = SelectedColumn::at(index, split);
            column.gutter_mark = self.gutter.mark_in(side);
        }
        let stepped = self.stepped_rows(cx);
        // A re-read or a saved scroll can leave the offset past a narrower file's text.
        self.offset_x = self.offset_x.clamp(0.0, furthest_offset_x);
        let look = RowsLook {
            offset_x: self.offset_x,
            stepped,
            ..RowsLook::new(theme, family, size, window)
        };
        self.rows_view(columns, look, furthest_offset_x, window, cx)
    }

    fn find_overlay(&self, cx: &mut Context<FileTab>) -> Option<impl IntoElement + use<>> {
        if self.shows_page_in_browser(cx) {
            return None;
        }
        let field = self.find_field.clone()?;
        Some(find_overlay(
            &cx.entity(),
            field,
            self.find_count(cx),
            FileTab::step_find,
            FileTab::close_find,
            cx,
        ))
    }
}

/// The arrows stepping to the previous and the next change, in one well, each
/// dimmed with none there.
pub(super) fn step_buttons<F: Fn(CycleDirection, &mut App) + Clone + 'static>(
    (can_go_up, can_go_down): (bool, bool),
    theme: &Theme,
    on_step: F,
) -> Div {
    let fill = theme.interface_color(InterfaceColorKey::Fill, InterfaceSection::FileTab);
    segment_well(fill)
        .flex_none()
        .child(step_button(
            CycleDirection::Previous,
            can_go_up,
            theme,
            on_step.clone(),
        ))
        .child(step_button(
            CycleDirection::Next,
            can_go_down,
            theme,
            on_step,
        ))
}

pub(super) fn step_buttons_width() -> f32 {
    segment_well_width(&[STEP_BUTTON_WIDTH; 2])
}

fn step_button<F: Fn(CycleDirection, &mut App) + 'static>(
    direction: CycleDirection,
    is_enabled: bool,
    theme: &Theme,
    on_step: F,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let glyph = if is_enabled {
        color(InterfaceColorKey::TextSecondary)
    } else {
        color(InterfaceColorKey::TextTertiary).opacity(DISABLED_OPACITY)
    };
    let (id, icon, label) = match direction {
        CycleDirection::Previous => (
            "previous-change",
            Icon::ChevronUp,
            t!("file-previous-change"),
        ),
        CycleDirection::Next => ("next-change", Icon::ChevronDown, t!("file-next-change")),
    };
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(STEP_BUTTON_WIDTH))
        .h(px(SEGMENT_HEIGHT))
        .child(
            svg()
                .path(icon.path())
                .size(px(STEP_GLYPH_SIDE))
                .text_color(glyph),
        )
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(label.clone()))
        .with_tooltip(label)
        .map(|button| match is_enabled {
            true => button.on_click(move |_, _, cx| on_step(direction, cx)),
            false => button.reads_as_disabled(),
        })
}

pub(super) fn measured_width(window: &Window, family: &SharedString, size: f32, text: &str) -> f32 {
    f32::from(shaped_line(window, family, size, text).width)
}

/// `text` laid out in one run of the file font, as a row draws it.
pub(super) fn shaped_line(
    window: &Window,
    family: &SharedString,
    size: f32,
    text: &str,
) -> gpui::ShapedLine {
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::font(family.clone()),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), px(size), &[run], None)
}

/// In the order a switch and a menu list them.
pub(super) const CHANGE_SCOPES: [ChangeScope; 2] = [ChangeScope::Modified, ChangeScope::Branch];
pub(super) const FILE_TAB_LAYOUTS: [FileTabLayout; 2] =
    [FileTabLayout::Unified, FileTabLayout::Split];
pub(super) const FILE_TAB_RENDERINGS: [FileTabRendering; 2] =
    [FileTabRendering::Source, FileTabRendering::Rendered];

pub(super) fn change_scope_name(scope: ChangeScope) -> String {
    match scope {
        ChangeScope::Modified => t!("files-panel-modified"),
        ChangeScope::Branch => t!("files-panel-branch"),
    }
}

pub(super) fn layout_name(layout: FileTabLayout) -> String {
    match layout {
        FileTabLayout::Unified => t!("file-unified"),
        FileTabLayout::Split => t!("file-split"),
    }
}

pub(super) fn rendering_name(rendering: FileTabRendering) -> String {
    match rendering {
        FileTabRendering::Source => t!("file-source"),
        FileTabRendering::Rendered => t!("file-rendered"),
    }
}

pub(super) fn chosen_change_scope(cx: &App) -> ChangeScope {
    saved_workspace(cx)
        .map(|it| it.change_scope)
        .unwrap_or_default()
}

pub(super) fn chosen_layout(cx: &App) -> FileTabLayout {
    saved_workspace(cx)
        .map(|it| it.file_tab_layout)
        .unwrap_or_default()
}

pub(super) fn chosen_rendering(cx: &App) -> FileTabRendering {
    saved_workspace(cx)
        .map(|it| it.file_tab_rendering)
        .unwrap_or_default()
}

/// Modified and Branch for a switch, the Files panel's included.
pub(crate) fn change_scope_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_change_scope(cx);
    CHANGE_SCOPES
        .into_iter()
        .map(|scope| Segment {
            label: change_scope_name(scope).into(),
            is_chosen: scope == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_change_scope(scope));
            }),
        })
        .collect()
}

pub(super) fn layout_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_layout(cx);
    FILE_TAB_LAYOUTS
        .into_iter()
        .map(|layout| Segment {
            label: layout_name(layout).into(),
            is_chosen: layout == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_file_tab_layout(layout));
            }),
        })
        .collect()
}

pub(super) fn rendering_segments(cx: &App) -> Vec<Segment> {
    let chosen = chosen_rendering(cx);
    FILE_TAB_RENDERINGS
        .into_iter()
        .map(|rendering| Segment {
            label: rendering_name(rendering).into(),
            is_chosen: rendering == chosen,
            on_click: Box::new(move |_, _, cx| {
                change(cx, |store| store.set_file_tab_rendering(rendering));
            }),
        })
        .collect()
}

/// What a bar's switches size their words by.
pub(super) fn switch_text_size(metrics: Metrics) -> f32 {
    metrics.caption()
}

fn bar_switch(
    id: &'static str,
    label: String,
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let colors = SegmentedControlColors::of(theme, InterfaceSection::FileTab);
    let size = switch_text_size(metrics);
    labelled_switch(
        id,
        label,
        segmented_control(id, segments, size, colors, false),
    )
}

fn labelled_switch(id: &'static str, label: String, control: Div) -> Stateful<Div> {
    div()
        .id(id)
        .role(gpui::Role::RadioGroup)
        .aria_label(label)
        .flex_none()
        .child(control)
}

pub(super) fn scope_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let label = t!("files-panel-change-scope");
    bar_switch("file-change-scope", label, segments, theme, metrics)
        .with_tooltip(t!("files-panel-change-scope-help"))
}

pub(super) fn layout_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    bar_switch("file-layout", t!("file-layout"), segments, theme, metrics)
}

/// Over a page, which shows changes in neither layout; kept so the bar keeps its width.
pub(super) fn disabled_layout_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let (id, size) = ("file-layout", switch_text_size(metrics));
    let colors = SegmentedControlColors::disabled(theme, InterfaceSection::FileTab);
    let control = disabled_segmented_control(id, segments, size, colors);
    labelled_switch(id, t!("file-layout"), control)
}

pub(super) fn rendering_switch(
    segments: Vec<Segment>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let label = t!("file-rendering");
    bar_switch("file-rendering", label, segments, theme, metrics)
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
                    .flex_shrink(1.0)
                    .min_h_0()
                    .w_full()
                    .max_w(px(copy.width as f32))
                    .h(px(copy.height as f32))
                    .child(
                        img(copy.image.clone())
                            .size_full()
                            .object_fit(gpui::ObjectFit::Contain),
                    ),
            )
            .child(
                div()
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
                    let line =
                        (index > 0).then(|| div().flex_none().w(px(1.0)).h_full().bg(divider));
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
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .when(self.takes_find(cx), |view| {
                view.on_action(cx.listener(|view, _: &OpenFind, window, cx| {
                    view.open_find_on_selection(window, cx);
                }))
                .on_action(cx.listener(|view, _: &FindNext, _, cx| {
                    view.step_find(CycleDirection::Next, cx);
                }))
                .on_action(cx.listener(|view, _: &FindPrevious, _, cx| {
                    view.step_find(CycleDirection::Previous, cx);
                }))
                .on_action(cx.listener(|view, _: &CloseFind, window, cx| {
                    view.close_find(window, cx);
                }))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crumb_is_the_folder_leading_to_the_name_and_a_top_level_file_has_none() {
        assert_eq!(
            folder_crumb("src/tabs/strip.rs").as_deref(),
            Some("src › tabs ›")
        );
        assert_eq!(folder_crumb("README.md"), None);
        assert_eq!(file_name("src/tabs/strip.rs"), "strip.rs");
    }
}
