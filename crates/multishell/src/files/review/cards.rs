//! A comment's card under its lines, and the composer's: a comment's lines,
//! state, text and buttons, or the field a comment is written in.

use gpui::{
    App, ClickEvent, Context, Div, Hsla, SharedString, Stateful, Window, div, prelude::*, px,
    relative, svg,
};
use multishell_core::model::review_comment::ReviewComment;

use super::composer::{HostsReviewCards, ReviewComposer};
use super::placement::CardKey;
use crate::appearance::Appearance;
use crate::components::screen_reader::ScreenReaderText;
use crate::components::text_field::TextFieldColors;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use crate::review_comments::chip::{ReviewChip, chip_pill, remove_title};
use crate::review_comments::line_label::line_label;
use crate::review_comments::{comments_in, selected_comment};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

/// Kept clear at each side of a card in its column.
pub(crate) const CARD_SIDE_MARGIN: f32 = 16.0;
/// Kept clear above and below each card.
pub(crate) const CARD_MARGIN: f32 = 6.0;
const CARD_CORNER_RADIUS: f32 = 8.0;
const CARD_SIDE_PADDING: f32 = 14.0;
const CARD_PADDING: f32 = 10.0;
const CARD_SPACING: f32 = 8.0;
const LINE_HEIGHT: f32 = 1.35;
const BORDER_WIDTH: f32 = 1.0;
const SELECTED_BORDER_WIDTH: f32 = 2.0;
/// The composer's field, which scrolls past these lines.
pub(super) const DRAFT_LINES: usize = 4;
const DRAFT_LINE_HEIGHT: f32 = 16.0;
const DRAFT_PADDING: f32 = 6.0;
const DRAFT_CORNER_RADIUS: f32 = 5.0;
const BUTTON_HEIGHT: f32 = 24.0;
const BUTTON_SIDE_PADDING: f32 = 10.0;
const BUTTON_CORNER_RADIUS: f32 = 5.0;
const DISABLED_OPACITY: f32 = 0.4;

#[derive(Clone, Copy)]
struct CardColors {
    background: Hsla,
    fill: Hsla,
    border: Hsla,
    text: Hsla,
    secondary: Hsla,
    tertiary: Hsla,
    waiting: Hsla,
}

impl CardColors {
    fn of(theme: &Theme) -> CardColors {
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        CardColors {
            background: color(InterfaceColorKey::Background),
            fill: color(InterfaceColorKey::Fill),
            border: color(InterfaceColorKey::Border),
            text: color(InterfaceColorKey::Text),
            secondary: color(InterfaceColorKey::TextSecondary),
            tertiary: color(InterfaceColorKey::TextTertiary),
            waiting: theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
        }
    }
}

pub(super) fn draft_colors(cx: &App) -> TextFieldColors {
    let theme = cx.global::<Appearance>().theme;
    TextFieldColors {
        text: theme.file_color(FileColorKey::Text),
        placeholder: theme
            .interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::FileTab),
        selection: theme.file_color(FileColorKey::SelectionBackground),
    }
}

/// As wide as its content until the caller says; `None` for a comment gone
/// since the card was placed.
pub(crate) fn card<V: HostsReviewCards>(
    view: &V,
    key: CardKey,
    cx: &mut Context<V>,
) -> Option<Stateful<Div>> {
    let appearance = cx.global::<Appearance>();
    let (colors, metrics) = (CardColors::of(appearance.theme), appearance.metrics);
    let font_family = appearance.ui_font_family.clone();
    let is_selected = match key {
        CardKey::Comment(id) => selected_comment(view.review_worktree(), cx) == Some(id),
        CardKey::Composer => false,
    };
    let (border_width, border) = if is_selected {
        (SELECTED_BORDER_WIDTH, colors.waiting)
    } else {
        (BORDER_WIDTH, colors.border)
    };
    // The outline grows into the padding, so the text stays put as it comes.
    let padding = |all: f32| px(all + BORDER_WIDTH - border_width);
    let content = match key {
        CardKey::Comment(id) => {
            let comment = comments_in(view.review_worktree(), cx)
                .iter()
                .find(|it| it.id == id)?
                .clone();
            comment_content(&comment, colors, metrics, cx)
        }
        CardKey::Composer => composer_content(view.composer()?, colors, metrics, cx),
    };
    Some(
        content
            .block_mouse_except_scroll()
            .cursor_default()
            .px(padding(CARD_SIDE_PADDING))
            .py(padding(CARD_PADDING))
            .flex()
            .flex_col()
            .gap(px(CARD_SPACING))
            .rounded(px(CARD_CORNER_RADIUS))
            .border(px(border_width))
            .border_color(border)
            .bg(colors.fill)
            .font_family(font_family)
            .line_height(relative(LINE_HEIGHT))
            .whitespace_normal(),
    )
}

fn comment_content<V: HostsReviewCards>(
    comment: &ReviewComment,
    colors: CardColors,
    metrics: Metrics,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let theme = cx.global::<Appearance>().theme;
    let chip = ReviewChip::of(comment);
    let id = comment.id;
    let lines = line_label(comment.side, comment.lines());
    let spoken = t!("review-card", lines = lines.as_str(), state = chip.title());
    let name = |part: &str| SharedString::from(format!("review-{part}-{id}"));
    let edit = comment.is_pending().then(|| {
        let edit = cx.listener(move |view: &mut V, _: &ClickEvent, window, cx| {
            view.edit_comment(id, window, cx);
        });
        card_button(
            name("edit"),
            Icon::Pencil,
            t!("review-edit"),
            colors,
            metrics,
        )
        .on_click(edit)
    });
    let glyph = if comment.is_pending() {
        Icon::Trash
    } else {
        Icon::Close
    };
    let remove = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        view.remove_comment(id, cx);
    });
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(CARD_SPACING))
        .child(card_heading(
            lines,
            chip_pill(&chip, colors.tertiary, theme, metrics),
            colors,
            metrics,
        ))
        .children(edit)
        .child(
            card_button(
                name("remove"),
                glyph,
                remove_title(comment),
                colors,
                metrics,
            )
            .on_click(remove),
        );
    let quote = chip.shows_quote().then(|| {
        let (heading, lines) = (t!("review-quote-heading"), comment.quote.join("\n"));
        div()
            .id(name("quote"))
            .reads_as(format!("{heading} {lines}"))
            .flex()
            .flex_col()
            .gap(px(CARD_SPACING))
            .text_size(px(metrics.caption()))
            .child(div().text_color(colors.tertiary).child(heading))
            .child(
                div()
                    .font_family(MONOSPACED_FAMILY)
                    .text_color(colors.secondary)
                    .child(lines),
            )
    });
    div()
        .id(name("card"))
        .debug_selector(move || format!("review-card-{id}"))
        .role(gpui::Role::Group)
        .aria_label(SharedString::from(spoken))
        .child(header)
        .child(
            div()
                .id(name("text"))
                .reads_as(comment.text().to_owned())
                .text_size(px(metrics.secondary()))
                .text_color(colors.text)
                .child(comment.text().to_owned()),
        )
        .children(quote)
}

/// The lines, then the state. One that does not fit wraps under the row's one
/// line, out of sight: a narrow card drops its chip, then its lines.
fn card_heading(lines: String, chip: Div, colors: CardColors, metrics: Metrics) -> Div {
    let row_height = (metrics.caption() * LINE_HEIGHT).ceil() + 2.0;
    let part = || {
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(row_height))
            .whitespace_nowrap()
    };
    div()
        .flex_1()
        .min_w_0()
        .h(px(row_height))
        .overflow_hidden()
        .flex()
        .flex_row()
        .flex_wrap()
        .content_start()
        // The first part of a row never wraps, so an empty one goes before the lines.
        .child(part())
        .child(
            part()
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(metrics.caption()))
                .text_color(colors.secondary)
                .child(lines),
        )
        .child(part().pl(px(CARD_SPACING)).child(chip))
}

fn card_button(
    id: SharedString,
    icon: Icon,
    label: String,
    colors: CardColors,
    metrics: Metrics,
) -> Stateful<Div> {
    let selector = id.to_string();
    div()
        .id(id.clone())
        .debug_selector(move || selector)
        .group(id.clone())
        .flex_none()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        // The card is already on the fill.
        .hover(move |button| button.bg(colors.background))
        .child(
            svg()
                .path(icon.path())
                .size(px(metrics.body_size()))
                .text_color(colors.secondary)
                .group_hover(id, move |glyph| glyph.text_color(colors.text)),
        )
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(label.clone()))
        .with_tooltip(label)
}

fn composer_content<V: HostsReviewCards>(
    composer: &ReviewComposer,
    colors: CardColors,
    metrics: Metrics,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let draft_colors = draft_colors(cx);
    composer
        .field
        .update(cx, |field, cx| field.set_colors(draft_colors, cx));
    let can_commit = composer.has_text;
    let cancel = cx.listener(|view: &mut V, _: &ClickEvent, window: &mut Window, cx| {
        view.close_composer(window, cx);
    });
    let commit = cx.listener(|view: &mut V, _: &ClickEvent, window: &mut Window, cx| {
        view.commit_composer(window, cx);
    });
    let button = |id: &'static str, label: String, fill: Hsla, text: Hsla| {
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .flex_none()
            .flex()
            .items_center()
            .h(px(BUTTON_HEIGHT))
            .px(px(BUTTON_SIDE_PADDING))
            .rounded(px(BUTTON_CORNER_RADIUS))
            .bg(fill)
            .text_size(px(metrics.secondary()))
            .text_color(text)
            .role(gpui::Role::Button)
            .aria_label(label.clone())
            .child(label)
    };
    div()
        .id("review-composer")
        .debug_selector(|| "review-composer".to_owned())
        .role(gpui::Role::Group)
        .aria_label(composer.label())
        .child(
            div()
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(metrics.caption()))
                .text_color(colors.secondary)
                .child(composer.label()),
        )
        .child(
            div()
                .p(px(DRAFT_PADDING))
                .rounded(px(DRAFT_CORNER_RADIUS))
                .bg(colors.background)
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(metrics.secondary()))
                .line_height(px(DRAFT_LINE_HEIGHT))
                .child(composer.field.clone()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(CARD_SPACING))
                .child(
                    button(
                        "review-composer-cancel",
                        t!("action-cancel"),
                        colors.fill,
                        colors.text,
                    )
                    .on_click(cancel),
                )
                .child(
                    button(
                        "review-composer-commit",
                        composer.commit_title(),
                        colors.waiting,
                        colors.background,
                    )
                    .map(|button| match can_commit {
                        true => button.on_click(commit),
                        false => button
                            .opacity(DISABLED_OPACITY)
                            .a11y_synthetic_children(|it| it.parent_node().set_disabled()),
                    }),
                ),
        )
}
