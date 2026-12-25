//! A comment's card under its lines, and the composer's: a comment's lines,
//! state, text and buttons, or the field a comment is written in.

use gpui::{
    App, ClickEvent, Context, Div, Hsla, SharedString, Stateful, Window, div, prelude::*, px,
};
use multishell_core::model::review_comment::ReviewComment;
use multishell_ui::appearance::{Appearance, MONOSPACED_FAMILY, code_font};
use multishell_ui::components::context_menu::ContextMenuColors;
use multishell_ui::components::filled_button::{FilledButtonColors, filled_button};
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, sized_glyph_button,
};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::text_editor_box::{text_editor_box, text_editor_box_height};
use multishell_ui::components::text_field::TextFieldColors;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{Metrics, text_line_height};
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};

use super::composer::{HostsReviewCards, ReviewComposer};
use super::placement::CardKey;
use crate::review_comments::chip::{ReviewChip, chip_pill, remove_title};
use crate::review_comments::line_label::line_label;
use crate::review_comments::{comments_in, selected_comment};
use crate::words::t;

/// Kept clear at each side of a card in its column.
pub(crate) const CARD_SIDE_MARGIN: f32 = 16.0;
/// Kept clear above and below each card.
pub(crate) const CARD_MARGIN: f32 = 6.0;
const CARD_CORNER_RADIUS: f32 = 8.0;
const CARD_SIDE_PADDING: f32 = 14.0;
const CARD_PADDING: f32 = 10.0;
const CARD_SPACING: f32 = 8.0;
const BUTTON_SIDE_PADDING: f32 = 6.0;
const BUTTON_VERTICAL_PADDING: f32 = 2.0;
const BORDER_WIDTH: f32 = 1.0;
const SELECTED_BORDER_WIDTH: f32 = 2.0;
/// The composer's text, which scrolls past it at every font size.
const DRAFT_TEXT_HEIGHT: f32 = 64.0;
const COMPOSER_BUTTON_HEIGHT: f32 = 24.0;

#[derive(Clone, Copy)]
struct CardColors {
    background: Hsla,
    fill: Hsla,
    lit_button: Hsla,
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
            lit_button: theme.chip_on_fill(InterfaceSection::FileTab),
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
        caret: theme.file_color(FileColorKey::Text),
        placeholder: theme
            .interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::FileTab),
        selection: theme.file_color(FileColorKey::SelectionBackground),
        menu: ContextMenuColors::of(theme),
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
    let padding = |all: f32| px(all - border_width);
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
            .sized_text(metrics.caption())
            .child(div().text_color(colors.tertiary).child(heading))
            .child(
                div()
                    .font(code_font())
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
                .sized_text(metrics.secondary())
                .text_color(colors.text)
                .child(comment.text().to_owned()),
        )
        .children(quote)
}

/// The lines, then the state. One that does not fit wraps under the row's one
/// line, out of sight: a narrow card drops its chip, then its lines.
fn card_heading(lines: String, chip: Div, colors: CardColors, metrics: Metrics) -> Div {
    let row_height = text_line_height(metrics.caption()) + 2.0;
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
                .sized_text(metrics.caption())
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
    let glyph_side = metrics.body_size();
    let size = GlyphButtonSize {
        side: glyph_side + 2.0 * BUTTON_SIDE_PADDING,
        glyph_side,
        line_width: None,
    };
    let colors = GlyphButtonColors {
        glyph: colors.secondary,
        hovered_glyph: colors.text,
        hover_fill: colors.lit_button,
    };
    sized_glyph_button(id, icon, size, colors)
        .h(px(glyph_side + 2.0 * BUTTON_VERTICAL_PADDING))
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
    let button = |id: &'static str, label: String, fill, text, is_enabled| {
        let colors = FilledButtonColors { fill, text };
        filled_button(id, label, colors, metrics.secondary(), is_enabled)
            .h(px(COMPOSER_BUTTON_HEIGHT))
    };
    div()
        .id("review-composer")
        .debug_selector(|| "review-composer".to_owned())
        .role(gpui::Role::Group)
        .aria_label(composer.label())
        .child(
            div()
                .font_family(MONOSPACED_FAMILY)
                .sized_text(metrics.caption())
                .text_color(colors.secondary)
                .child(composer.label()),
        )
        .child(
            text_editor_box(
                composer.field.clone(),
                metrics.secondary(),
                colors.background,
                None,
            )
            .debug_selector(|| "review-composer-field".to_owned())
            .h(px(text_editor_box_height(DRAFT_TEXT_HEIGHT))),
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
                        true,
                    )
                    .on_click(cancel),
                )
                .child(
                    button(
                        "review-composer-commit",
                        composer.commit_title(),
                        colors.waiting,
                        colors.background,
                        can_commit,
                    )
                    .when(can_commit, |button| button.on_click(commit)),
                ),
        )
}
