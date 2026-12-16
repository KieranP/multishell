//! A settings page's layout: titled cards of rows down the page, each row's
//! label on the left and its control on the right, a caption under a row.

use gpui::{AnyElement, Div, ElementId, FontWeight, SharedString, div, prelude::*, px};

use super::colors::SettingsColors;
use super::controls::{GLYPH_BUTTON_SIDE, ROW_LINE_HEIGHT, info_button, title_info_button};
use crate::components::screen_reader::{ScreenReaderText, heading_text, read_text};
use crate::metrics::HAIRLINE_THICKNESS;

pub(crate) const PAGE_TOP_INSET: f32 = 18.0;
pub(crate) const PAGE_SIDE_INSET: f32 = 20.0;
pub(crate) const PAGE_BOTTOM_INSET: f32 = 26.0;
const GROUP_SPACING: f32 = 14.0;
pub(crate) const CONTROL_TEXT_SIZE: f32 = 12.0;
pub(crate) const SMALL_TEXT_SIZE: f32 = 11.0;
/// AppKit's line for 11 pt text.
pub(super) const SMALL_LINE_HEIGHT: f32 = 14.0;
pub(crate) const ROW_TEXT_SIZE: f32 = 13.0;
const GROUP_TITLE_INSET: f32 = 10.0;
const GROUP_TITLE_GAP: f32 = 6.0;
pub(crate) const CARD_RADIUS: f32 = 10.0;
pub(crate) const RULE_THICKNESS: f32 = 1.0;
pub(crate) const ROW_SIDE_INSET: f32 = 12.0;
pub(crate) const ROW_VERTICAL_INSET: f32 = 6.0;
const ROW_MIN_HEIGHT: f32 = 36.0;
pub(crate) const ROW_SPACING: f32 = 12.0;
pub(crate) const CONTROL_SPACING: f32 = 8.0;
const CONTROL_MAX_WIDTH: f32 = 260.0;
const CAPTION_BOTTOM_INSET: f32 = 8.0;
const LABEL_INFO_GAP: f32 = 4.0;
const TITLE_INFO_GAP: f32 = 6.0;

/// A card's entry: a ruled row, or a caption tucked under the row before it.
pub(crate) enum FormRow {
    Row(AnyElement),
    /// A row that can move among its siblings, which a screen reader follows by its id.
    Movable(SharedString, AnyElement),
    Caption(SharedString),
}

/// The page's groups down a column on the page colour.
pub(crate) fn form(groups: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(GROUP_SPACING))
        .pt(px(PAGE_TOP_INSET))
        .px(px(PAGE_SIDE_INSET))
        .pb(px(PAGE_BOTTOM_INSET))
        .children(
            groups
                .into_iter()
                .enumerate()
                .map(|(index, group)| div().id(("group", index)).child(group)),
        )
}

/// The white card and hairline a group of rows and the scope card share.
pub(crate) fn card_face(radius: f32, colors: SettingsColors) -> Div {
    div()
        .bg(colors.card)
        .rounded(px(radius))
        .relative()
        // Over the card, as a border of its own would stand the rows off it.
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .border(px(HAIRLINE_THICKNESS))
                .border_color(colors.rule),
        )
}

/// A titled card of rows, ruled between them. A caption opening the card is a row itself.
pub(crate) fn group(
    title: Option<SharedString>,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    let title = title.map(|title| read_text("title", title).into_any_element());
    group_under(title, rows, colors)
}

/// A card under a title with its help behind an (i).
pub(crate) fn group_with_info(
    id: &'static str,
    title: SharedString,
    info: SharedString,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    // Laid over the line, as the (i) is taller than the title and would push the card down.
    let info = div()
        .absolute()
        .left_full()
        .ml(px(TITLE_INFO_GAP))
        .top(px((SMALL_LINE_HEIGHT - GLYPH_BUTTON_SIDE) / 2.0))
        .child(title_info_button(id, info, colors));
    let title = div().flex().flex_row().child(
        div()
            .relative()
            .child(read_text("title", title))
            .child(info),
    );
    group_under(Some(title.into_any_element()), rows, colors)
}

fn group_under(
    title: Option<AnyElement>,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    let mut entries: Vec<AnyElement> = Vec::new();
    // Counted apart, as a press is lost where a row's id changes before its release.
    let mut fixed_rows = 0_usize;
    for (index, row) in rows.into_iter().enumerate() {
        let is_caption = index > 0 && matches!(row, FormRow::Caption(_));
        let (entry_id, content) = match row {
            FormRow::Row(element) => {
                fixed_rows += 1;
                (ElementId::from(("row", fixed_rows)), element)
            }
            FormRow::Movable(id, element) => (ElementId::Name(id), element),
            FormRow::Caption(text) => (("caption", index).into(), caption(text, colors)),
        };
        if index > 0 && !is_caption {
            entries.push(
                div()
                    .mx(px(ROW_SIDE_INSET))
                    .h(px(RULE_THICKNESS))
                    .bg(colors.rule)
                    .into_any_element(),
            );
        }
        entries.push(
            div()
                .id(entry_id)
                .flex()
                .flex_col()
                .justify_center()
                .px(px(ROW_SIDE_INSET))
                .when(!is_caption, |row| {
                    row.py(px(ROW_VERTICAL_INSET)).min_h(px(ROW_MIN_HEIGHT))
                })
                .when(is_caption, |row| row.pb(px(CAPTION_BOTTOM_INSET)))
                .child(content)
                .into_any_element(),
        );
    }
    div()
        .flex()
        .flex_col()
        .when_some(title, |group, title| {
            group.child(
                div()
                    .px(px(GROUP_TITLE_INSET))
                    .pb(px(GROUP_TITLE_GAP))
                    .text_size(px(SMALL_TEXT_SIZE))
                    .line_height(px(SMALL_LINE_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.secondary_text)
                    .child(title),
            )
        })
        .child(
            card_face(CARD_RADIUS, colors)
                .flex()
                .flex_col()
                .children(entries),
        )
        .into_any_element()
}

/// A value computed from the settings and shown live, such as a resolved path.
pub(crate) fn caption(text: SharedString, colors: SettingsColors) -> AnyElement {
    div()
        .id("caption-text")
        .reads_as(text.clone())
        .child(wrapping_paths_at_slashes(&text))
        .text_size(px(SMALL_TEXT_SIZE))
        .line_height(px(SMALL_LINE_HEIGHT))
        .text_color(colors.secondary_text)
        .into_any_element()
}

/// A wrapped path breaks after a slash and never at a hyphen, mid-folder.
fn wrapping_paths_at_slashes(text: &str) -> String {
    const ZERO_WIDTH_SPACE: char = '\u{200b}';
    const WORD_JOINER: char = '\u{2060}';
    let mut marked = String::with_capacity(text.len());
    for character in text.chars() {
        marked.push(character);
        match character {
            '/' => marked.push(ZERO_WIDTH_SPACE),
            '-' => marked.push(WORD_JOINER),
            _ => {}
        }
    }
    marked
}

/// The label, its (i) where it has help, then the controls at the right,
/// no wider than a field the mockup drew.
pub(crate) fn labeled(
    id: &'static str,
    label: impl Into<SharedString>,
    info: Option<SharedString>,
    controls: Vec<AnyElement>,
    colors: SettingsColors,
) -> FormRow {
    FormRow::Row(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(ROW_SPACING))
            .child(label_with_info(id, label.into(), info, colors))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(CONTROL_SPACING))
                    .max_w(px(CONTROL_MAX_WIDTH))
                    .flex_1()
                    .children(controls),
            )
            .into_any_element(),
    )
}

pub(crate) fn label_with_info(
    id: &'static str,
    label: SharedString,
    info: Option<SharedString>,
    colors: SettingsColors,
) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_INFO_GAP))
        .text_size(px(ROW_TEXT_SIZE))
        .line_height(px(ROW_LINE_HEIGHT))
        .text_color(colors.text)
        .whitespace_nowrap()
        .child(read_text("label", label))
        .children(info.map(|info| info_button(id, info, colors)))
        .into_any_element()
}

pub(super) const COLUMN_SPACING: f32 = 10.0;
pub(super) const GLOBAL_COLUMN_WIDTH: f32 = 140.0;
const OVERRIDE_COLUMN_WIDTH: f32 = 210.0;
const OVERRIDE_CELL_SPACING: f32 = 6.0;

/// A project's setting beside the global it overrides, or a command beside its
/// default keys, at widths every row and its card's heading share.
pub(crate) fn override_columns(
    setting: AnyElement,
    global: AnyElement,
    own: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_SPACING))
        .child(div().flex_1().min_w_0().child(setting))
        .child(
            div()
                .flex_none()
                .w(px(GLOBAL_COLUMN_WIDTH))
                .min_w_0()
                .overflow_hidden()
                .child(global),
        )
        .child(
            div()
                .flex_none()
                .w(px(OVERRIDE_COLUMN_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(OVERRIDE_CELL_SPACING))
                .children(own),
        )
        .into_any_element()
}

/// The heading row naming a table's columns.
pub(crate) fn column_headings(
    title: SharedString,
    global: SharedString,
    own: SharedString,
    colors: SettingsColors,
) -> FormRow {
    FormRow::Row(override_columns(
        column_heading("setting-heading", title, colors),
        column_heading("global-heading", global, colors),
        vec![column_heading("own-heading", own, colors)],
    ))
}

pub(crate) fn column_heading(
    id: &'static str,
    text: impl Into<SharedString>,
    colors: SettingsColors,
) -> AnyElement {
    heading_text(id, text)
        .text_size(px(SMALL_TEXT_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.secondary_text)
        .into_any_element()
}

/// A table row's setting name, bold where the row holds a change of its own.
pub(crate) fn setting_name(
    text: impl Into<SharedString>,
    is_changed: bool,
    colors: SettingsColors,
) -> AnyElement {
    read_text("setting-name", text)
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .when(is_changed, |name| name.font_weight(FontWeight::SEMIBOLD))
        .into_any_element()
}

/// What a table row's global column says, in the secondary colour.
pub(crate) fn global_value(text: impl Into<SharedString>, colors: SettingsColors) -> AnyElement {
    read_text("global-value", text)
        .truncate()
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.secondary_text)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{IndentAdjustment, LineFragment, TestAppContext, font};

    use super::*;

    #[test]
    fn a_wrapped_path_breaks_after_a_slash_and_not_at_a_folders_hyphen() {
        let path = wrapping_paths_at_slashes("/repos/widgets-worktrees/feature-tabs");
        let cx = TestAppContext::single();
        let first_line = cx.update(|cx| {
            let mut wrapper = cx
                .text_system()
                .line_wrapper(font(".SystemUIFont"), px(SMALL_TEXT_SIZE));
            let fragments = [LineFragment::text(&path)];
            let first = wrapper
                .wrap_line(&fragments, px(220.0), IndentAdjustment::NoIndent)
                .next()
                .unwrap();
            path[..first.ix].to_owned()
        });
        assert_eq!(
            first_line.replace(['\u{200b}', '\u{2060}'], ""),
            "/repos/widgets-worktrees/"
        );
    }
}
