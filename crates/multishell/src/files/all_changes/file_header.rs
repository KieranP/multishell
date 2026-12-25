//! Each file's header in the All changes tab: its chevron, its change, name and
//! counts, and the button to its own tab. See docs/design/files/all-changes-tab.md.

use gpui::{
    AnyElement, Div, Entity, FontWeight, Role, SharedString, Stateful, div, prelude::*, px, svg,
};
use multishell_git::ChangeKind;
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, sized_glyph_button,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::theme::InterfaceSection;

use super::super::all_changes_view::{ItemColors, ItemsLook};
use super::super::bar_parts::{BAR_HEIGHT, chevron_side};
use super::super::{change_color_key, change_letter, split_path};
use super::file_box::{BOX_MARGIN, header_face};
use super::{AllChangesTab, ChangedFile};
use crate::git_state::line_counts::line_counts;
use crate::review_comments::count_badge::{review_count_badge, spoken_with_pending};
use crate::spoken::{self, SpokenFileRow};
use crate::words::t;
use crate::workspace::open_file_in_tab;

pub(in crate::files) const HEADER_HEIGHT: f32 = BAR_HEIGHT;
const HEADER_SPACING: f32 = 8.0;
const HEADER_LEADING_INSET: f32 = 2.0;
const HEADER_TRAILING_INSET: f32 = 6.0;
const HEADER_BUTTON_SIDE: f32 = 24.0;
const CHIP_CORNER_RADIUS: f32 = 4.0;
const CHIP_OVER_BODY: f32 = 3.0;
const OPEN_GLYPH_OVER_BODY: f32 = 2.0;

/// A glyph of a file's header, its square lit under the pointer where it
/// takes clicks.
fn header_button(
    id: String,
    icon: Icon,
    glyph_side: f32,
    takes_clicks: bool,
    colors: ItemColors,
) -> Stateful<Div> {
    if takes_clicks {
        let size = GlyphButtonSize {
            side: HEADER_BUTTON_SIDE,
            glyph_side,
            line_width: None,
        };
        let colors = GlyphButtonColors {
            glyph: colors.text_secondary,
            hovered_glyph: colors.text,
            hover_fill: colors.chip,
        };
        return sized_glyph_button(id, icon, size, colors);
    }
    let id = SharedString::from(id);
    div()
        .id(id.clone())
        .debug_selector(|| id.to_string())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(HEADER_BUTTON_SIDE))
        .child(
            svg()
                .debug_selector(|| format!("{id} glyph"))
                .path(icon.path())
                .size(px(glyph_side))
                .text_color(colors.text_secondary),
        )
}

pub(in crate::files) fn file_header(
    index: usize,
    file: &ChangedFile,
    is_collapsed: bool,
    takes_clicks: bool,
    is_spoken: bool,
    look: &ItemsLook,
    entity: &Entity<AllChangesTab>,
) -> AnyElement {
    let colors = look.colors;
    let metrics = look.metrics;
    let change = &file.change;
    let (folder, name) = split_path(&change.path);
    let lines = look.line_counts.get(index).copied().flatten();
    let counts = lines.filter(|(added, removed)| added + removed > 0);
    let counts = counts.map(|(added, removed)| {
        line_counts(added, removed, false, look.theme, metrics.caption())
            .debug_selector(|| format!("all-changes-counts {index}"))
    });
    let pending_comments = look.pending_comments.get(&change.path);
    let pending_comments = pending_comments.copied().unwrap_or(0);
    let collapsing = entity.clone();
    let opening = entity.clone();
    let path = change.path.clone();
    let toggle_label = if is_collapsed {
        t!("all-changes-expand")
    } else {
        t!("all-changes-collapse")
    };
    let has_spoken_buttons = is_spoken && takes_clicks;
    let spoken = spoken::file_row(SpokenFileRow {
        name: &name,
        folder: folder.as_deref(),
        is_expanded: None,
        holds_changes: false,
        is_selected: false,
        change: Some(change.kind),
        lines,
    });
    div()
        .px(px(BOX_MARGIN))
        .child(
            div()
                .id(("all-changes-header", index))
                .when(is_spoken, |header| {
                    header
                        .role(Role::Group)
                        .aria_label(spoken_with_pending(&spoken, pending_comments))
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(HEADER_SPACING))
                .h(px(HEADER_HEIGHT))
                .pl(px(HEADER_LEADING_INSET))
                .pr(px(HEADER_TRAILING_INSET))
                .bg(colors.background)
                .child(header_face(colors.border, colors.header))
                .relative()
                .text_size(px(metrics.secondary()))
                .whitespace_nowrap()
                .child(
                    header_button(
                        format!("all-changes-collapse {index}"),
                        if is_collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        chevron_side(metrics.small()),
                        takes_clicks,
                        colors,
                    )
                    .when(has_spoken_buttons, |chevron| {
                        chevron
                            .role(Role::Button)
                            .aria_label(toggle_label.clone())
                            .aria_expanded(!is_collapsed)
                    })
                    .when(takes_clicks, |chevron| {
                        chevron
                            .with_tooltip(toggle_label)
                            .on_click(move |_, _, cx| {
                                collapsing.update(cx, |view, cx| view.toggle_collapsed(index, cx));
                            })
                    }),
                )
                .child(change_chip(change.kind, look))
                .child(folder_and_name(index, folder, name, change.kind, colors))
                .children(counts)
                .children(review_count_badge(pending_comments, look.theme, metrics))
                .child(div().flex_1())
                .child(
                    header_button(
                        format!("all-changes-open {index}"),
                        Icon::ExternalLink,
                        metrics.body_size() + OPEN_GLYPH_OVER_BODY,
                        takes_clicks,
                        colors,
                    )
                    .when(has_spoken_buttons, |button| {
                        button
                            .role(Role::Button)
                            .aria_label(t!("all-changes-open-file"))
                    })
                    .when(takes_clicks, |button| {
                        button.with_tooltip(t!("all-changes-open-file")).on_click(
                            move |_, _, cx| {
                                let worktree = opening.read(cx).worktree.clone();
                                open_file_in_tab(&worktree, &path, cx);
                            },
                        )
                    }),
                ),
        )
        .into_any_element()
}

/// The change's letter on a square of its own.
fn change_chip(kind: ChangeKind, look: &ItemsLook) -> Div {
    let letter_color = look
        .theme
        .interface_color(change_color_key(kind), InterfaceSection::Git);
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(look.metrics.body_size() + CHIP_OVER_BODY))
        .rounded(px(CHIP_CORNER_RADIUS))
        .bg(look.colors.chip)
        .text_size(px(look.metrics.badge()))
        .font_weight(FontWeight::BOLD)
        .text_color(letter_color)
        .child(change_letter(kind))
}

/// The folder cut from its start before any of the name is.
fn folder_and_name(
    index: usize,
    folder: Option<String>,
    name: String,
    kind: ChangeKind,
    colors: ItemColors,
) -> Div {
    let folder = folder.map(|folder| {
        div()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis_start()
            .text_color(colors.text_tertiary)
            .child(folder)
    });
    let name = div()
        .debug_selector(|| format!("all-changes-name {index}"))
        .flex_none()
        .max_w_full()
        .overflow_hidden()
        .text_ellipsis()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text)
        .when(kind == ChangeKind::Deleted, |name| name.line_through())
        .child(name);
    div()
        .flex()
        .flex_row()
        .min_w_0()
        .overflow_hidden()
        .children(folder)
        .child(name)
}
