//! What a file tab draws: its bar over the file's rows, its image or a
//! notice, and the find bar floating over the rows.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, Hsla, IntoElement, Render, SharedString,
    StyledText, Window, div, img, prelude::*, px, svg,
};
use multishell_core::model::settings::{ChangeScope, FileTabLayout};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::change_steps::{change_at, changes};
use super::diff_rows::LineCounts;
use super::diff_view::{RowColors, RowsLook, columns, furthest_offset_x, row_height, widest_chars};
use super::file_tab::{FileTab, Shown, shows_split};
use super::image_copies::ImageCopy;
use super::{
    CloseFind, CopySelection, FindInFile, FindNext, FindPrevious, KEY_CONTEXT, SelectAll, file_font,
};
use crate::appearance::Appearance;
use crate::components::find_bar::{FindBarButton, FindBarColors, FindBarParts, find_bar};
use crate::components::segmented_control::{Segment, SegmentedControlColors, segmented_control};
use crate::components::text_field::TextField;
use crate::components::tooltip::WithTooltip;
use crate::git_state;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

pub(crate) const BAR_HEIGHT: f32 = 30.0;
pub(super) const BAR_LEADING: f32 = 12.0;
pub(super) const BAR_TRAILING: f32 = 8.0;
pub(super) const BAR_SPACING: f32 = 6.0;
const STEP_BUTTON_WIDTH: f32 = 28.0;
const STEP_BUTTON_HEIGHT: f32 = 20.0;
const STEP_GLYPH_SIDE: f32 = 12.0;
const FIND_BAR_INSET: f32 = 8.0;
const IMAGE_INSET: f32 = 16.0;
const IMAGE_CAPTION_GAP: f32 = 8.0;

/// The folder a path sits in, leading to its name in the bar; `None` at the top.
pub(crate) fn folder_crumb(path: &str) -> Option<String> {
    let (folder, _) = path.rsplit_once('/')?;
    Some(format!("{} ›", folder.replace('/', " › ")))
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// `+8 −2`, a side with nothing left out.
pub(crate) fn count_parts(counts: LineCounts) -> (Option<String>, Option<String>) {
    (
        (counts.added > 0).then(|| format!("+{}", counts.added)),
        (counts.removed > 0).then(|| format!("−{}", counts.removed)),
    )
}

impl FileTab {
    fn bar(&self, window: &mut Window, cx: &mut Context<FileTab>) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let rows = match &self.shown {
            Shown::Text(rows) => Some(rows.clone()),
            _ => None,
        };
        let counts = rows
            .as_ref()
            .map(|rows| rows.counts)
            .filter(|counts| !counts.is_empty());
        let (added, removed) = counts.map(count_parts).unwrap_or_default();
        let git = |key| theme.interface_color(key, InterfaceSection::Git);
        let offers_scope = saved_workspace(cx)
            .and_then(|workspace| workspace.worktree(&self.worktree))
            .is_some_and(|worktree| {
                git_state::default_branch_of(&worktree.project_id, cx).is_some()
            });
        let offers_layout = rows.as_ref().is_some_and(|rows| rows.offers_split());
        let (can_go_up, can_go_down) = self.step_ends(cx);
        let switch_colors = bar_switch_colors(theme);
        let location = div()
            .flex()
            .flex_row()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .children(folder_crumb(&self.path).map(|folder| {
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis_start()
                    .pr(px(BAR_SPACING))
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(folder)
            }))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .when(self.is_file_gone, |name| name.line_through())
                    .child(file_name(&self.path).to_owned()),
            );
        let _ = window;
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(BAR_SPACING))
            .w_full()
            .h(px(BAR_HEIGHT))
            .pl(px(BAR_LEADING))
            .pr(px(BAR_TRAILING))
            .overflow_hidden()
            .text_size(px(metrics.secondary()))
            .bg(color(InterfaceColorKey::Background))
            .border_b(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .child(location)
            .when(counts.is_some(), |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(4.0))
                        .text_size(px(metrics.caption()))
                        .children(added.map(|text| {
                            div().text_color(git(InterfaceColorKey::Added)).child(text)
                        }))
                        .children(removed.map(|text| {
                            div()
                                .text_color(git(InterfaceColorKey::Removed))
                                .child(text)
                        })),
                )
            })
            .when(
                rows.as_ref().is_some_and(|rows| rows.has_mode_change),
                |bar| {
                    bar.child(
                        div()
                            .flex_none()
                            .text_color(color(InterfaceColorKey::TextTertiary))
                            .child(t!("file-mode-changed")),
                    )
                },
            )
            .child(div().flex_1().min_w(px(8.0)))
            .when(counts.is_some(), |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                        .bg(switch_colors.background)
                        .child(self.step_button(CycleDirection::Previous, can_go_up, theme, cx))
                        .child(self.step_button(CycleDirection::Next, can_go_down, theme, cx)),
                )
            })
            .when(offers_scope, |bar| {
                bar.child(scope_switch(switch_colors, metrics, cx))
            })
            .when(offers_layout, |bar| {
                bar.child(layout_switch(switch_colors, metrics, cx))
            })
    }

    fn step_button(
        &self,
        direction: CycleDirection,
        is_enabled: bool,
        theme: &Theme,
        cx: &mut Context<FileTab>,
    ) -> impl IntoElement + use<> {
        let entity = cx.entity();
        step_button(direction, is_enabled, theme, move |_, cx| {
            entity.update(cx, |view, cx| view.step_change(direction, cx));
        })
    }

    fn text_body(&mut self, window: &mut Window, cx: &mut Context<FileTab>) -> AnyElement {
        let Shown::Text(rows) = &self.shown else {
            return div().into_any_element();
        };
        let theme = cx.global::<Appearance>().theme;
        let (family, size) = file_font(cx);
        let height = row_height(size);
        let digit_width = measured_width(window, &family, size, "0");
        let split = shows_split(rows, cx);
        let matches = (!self.find.matches.is_empty()).then(|| Arc::new(self.find.matches.clone()));
        let mut columns = columns(
            rows,
            split,
            digit_width,
            height,
            matches,
            self.find.selected_match().cloned(),
        );
        if let Some(selection) = self.shown_selection(cx)
            && let Some(column) = columns.get_mut(selection.column.index())
        {
            column.selected = Some(selection.range.clone());
        }
        let searched = columns.last().map(|column| column.rows.clone());
        let stepped = self.stepped.and_then(|start| {
            let rows = searched.as_ref()?;
            change_at(&changes(rows.iter().map(|row| row.kind)), start)
        });
        let widest_text = widest_chars(&columns) as f32 * digit_width;
        // A re-read or a saved scroll can leave the offset past a narrower file's text.
        let viewport_width = f32::from(window.viewport_size().width);
        let furthest = furthest_offset_x(widest_text, viewport_width, columns.len() as f32);
        self.offset_x = self.offset_x.clamp(0.0, furthest);
        let look = RowsLook {
            colors: RowColors::of(theme),
            font_family: family,
            font_size: size,
            row_height: height,
            offset_x: self.offset_x,
            stepped,
        };
        self.rows_view(columns, look, widest_text, cx)
    }

    fn find_overlay(&self, cx: &mut Context<FileTab>) -> Option<impl IntoElement + use<>> {
        let field = self.find_field.clone()?;
        Some(find_overlay(
            &cx.entity(),
            field,
            self.find.count_label(),
            FileTab::step_find,
            FileTab::close_find,
            cx,
        ))
    }
}

/// The find bar floating over a searched view, its buttons sent to `view`.
pub(super) fn find_overlay<V: 'static>(
    view: &Entity<V>,
    field: Entity<TextField>,
    count: Option<String>,
    step: fn(&mut V, CycleDirection, &mut Context<V>),
    close: fn(&mut V, &mut Window, &mut Context<V>),
    cx: &App,
) -> impl IntoElement + use<V> {
    let appearance = cx.global::<Appearance>();
    let (theme, metrics) = (appearance.theme, appearance.metrics);
    let color = |key| theme.interface_color(key, InterfaceSection::FindBar);
    let colors = FindBarColors {
        background: color(InterfaceColorKey::Background),
        border: color(InterfaceColorKey::Border),
        field_background: color(InterfaceColorKey::FieldBackground),
        text_secondary: color(InterfaceColorKey::TextSecondary),
        glyph: color(InterfaceColorKey::TextSecondary),
        hover_fill: color(InterfaceColorKey::Fill),
    };
    let stepper = |direction: CycleDirection| {
        let view = view.clone();
        Box::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| step(view, direction, cx));
        })
    };
    let closing = view.clone();
    let parts = FindBarParts {
        field,
        count,
        previous: FindBarButton {
            label: t!("find-previous"),
            on_click: stepper(CycleDirection::Previous),
        },
        next: FindBarButton {
            label: t!("find-next"),
            on_click: stepper(CycleDirection::Next),
        },
        close: FindBarButton {
            label: t!("find-close"),
            on_click: Box::new(move |_, window, cx| {
                closing.update(cx, |view, cx| close(view, window, cx));
            }),
        },
    };
    // Occluding, or a click on the bar would also press in the rows under it.
    div()
        .absolute()
        .top(px(FIND_BAR_INSET))
        .right(px(FIND_BAR_INSET + 12.0))
        .occlude()
        .child(find_bar(parts, colors, metrics.secondary()))
}

/// The bar's switches drawn on its fill, the chosen segment on its ground.
pub(super) fn bar_switch_colors(theme: &Theme) -> SegmentedControlColors {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    SegmentedControlColors {
        background: color(InterfaceColorKey::Fill),
        border: color(InterfaceColorKey::Fill),
        chosen_background: color(InterfaceColorKey::Background),
        text: color(InterfaceColorKey::TextSecondary),
        chosen_text: color(InterfaceColorKey::Text),
    }
}

/// An arrow stepping to the previous or next change, dimmed with none there.
pub(super) fn step_button<F: Fn(&mut Window, &mut App) + 'static>(
    direction: CycleDirection,
    is_enabled: bool,
    theme: &Theme,
    on_step: F,
) -> impl IntoElement + use<F> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let glyph = if is_enabled {
        color(InterfaceColorKey::TextSecondary)
    } else {
        color(InterfaceColorKey::TextTertiary)
    };
    let fill = color(InterfaceColorKey::Fill);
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
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(STEP_BUTTON_WIDTH))
        .h(px(STEP_BUTTON_HEIGHT))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_enabled, |button| {
            button.hover(move |button| button.bg(fill))
        })
        .child(
            svg()
                .path(icon.path())
                .size(px(STEP_GLYPH_SIDE))
                .text_color(glyph),
        )
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(label.clone()))
        .with_tooltip(label)
        .when(is_enabled, |button| {
            button.on_click(move |_, window, cx| on_step(window, cx))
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

pub(super) fn scope_switch(
    colors: SegmentedControlColors,
    metrics: Metrics,
    cx: &App,
) -> impl IntoElement {
    let scope = saved_workspace(cx)
        .map(|it| it.change_scope)
        .unwrap_or_default();
    let segment = |label: String, value: ChangeScope| Segment {
        label: label.into(),
        is_chosen: scope == value,
        on_click: Box::new(move |_, _, cx| {
            change(cx, |store| store.set_change_scope(value));
        }),
    };
    div()
        .id("file-change-scope")
        .flex_none()
        .w(px(150.0))
        .with_tooltip(t!("files-panel-change-scope-help"))
        .child(segmented_control(
            "file-change-scope-segments",
            vec![
                segment(t!("files-panel-modified"), ChangeScope::Modified),
                segment(t!("files-panel-branch"), ChangeScope::Branch),
            ],
            metrics.secondary(),
            colors,
        ))
}

pub(super) fn layout_switch(
    colors: SegmentedControlColors,
    metrics: Metrics,
    cx: &App,
) -> impl IntoElement {
    let layout = saved_workspace(cx)
        .map(|it| it.file_tab_layout)
        .unwrap_or_default();
    let segment = |label: String, value: FileTabLayout| Segment {
        label: label.into(),
        is_chosen: layout == value,
        on_click: Box::new(move |_, _, cx| {
            change(cx, |store| store.set_file_tab_layout(value));
        }),
    };
    div()
        .id("file-layout")
        .flex_none()
        .w(px(130.0))
        .with_tooltip(t!("file-layout"))
        .child(segmented_control(
            "file-layout-segments",
            vec![
                segment(t!("file-unified"), FileTabLayout::Unified),
                segment(t!("file-split"), FileTabLayout::Split),
            ],
            metrics.secondary(),
            colors,
        ))
}

/// Before beside After where the committed copy differs, else the one copy.
/// Each copy sized a point to a pixel at most, its caption under it.
fn image_body(copies: &[ImageCopy], theme: &Theme, metrics: Metrics) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let captioned = |copy: &ImageCopy| {
        div()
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
                    .child(copy.caption()),
            )
    };
    let divider = color(InterfaceColorKey::Border);
    div()
        .flex()
        .flex_row()
        .size_full()
        .children(copies.iter().enumerate().flat_map(|(index, copy)| {
            let line = (index > 0).then(|| div().flex_none().w(px(1.0)).h_full().bg(divider));
            line.into_iter()
                .map(IntoElement::into_any_element)
                .chain([captioned(copy).into_any_element()])
        }))
        .into_any_element()
}

fn notice(text: &str, theme: &Theme, metrics: Metrics) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(IMAGE_INSET))
        .text_size(px(metrics.body_size()))
        .text_color(color(InterfaceColorKey::TextSecondary))
        .child(StyledText::new(text.to_owned()))
        .into_any_element()
}

impl Render for FileTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<FileTab>) -> impl IntoElement {
        self.follow_layout(cx);
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let background = RowColors::of(theme).background();
        let body = match &self.shown {
            Shown::Text(_) => None,
            Shown::Image(copies) => Some(image_body(copies, theme, metrics)),
            Shown::Notice(text) => Some(notice(text, theme, metrics)),
            Shown::Nothing => Some(div().into_any_element()),
        };
        let body = body.unwrap_or_else(|| self.text_body(window, cx));
        let takes_find = matches!(self.shown, Shown::Text(_) | Shown::Notice(_));
        let overlay = self.find_overlay(cx);
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .when(takes_find, |view| {
                view.on_action(cx.listener(|view, _: &FindInFile, window, cx| {
                    view.open_find(None, window, cx);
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
            .on_action(cx.listener(|view, _: &CopySelection, _, cx| view.copy_selection(cx)))
            .on_action(cx.listener(|view, _: &SelectAll, _, cx| view.select_all(cx)))
            .flex()
            .flex_col()
            .size_full()
            .bg(background)
            .child(self.bar(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .children(overlay),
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

    #[test]
    fn a_count_leaves_out_a_side_with_nothing() {
        assert_eq!(
            count_parts(LineCounts {
                added: 8,
                removed: 0
            }),
            (Some("+8".to_owned()), None)
        );
    }
}
