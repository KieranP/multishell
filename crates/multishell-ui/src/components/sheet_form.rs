//! A form in a sheet, as macOS groups one: ruled rows on cards, each row's label at its left
//! and its control at its right. The sizes and tints are read off AppKit's on macOS 27.

use gpui::{
    AnyElement, Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px, relative,
    svg,
};

use super::screen_reader::read_text;
use super::sheet::{NOTE_SIZE, sheet_color};
use super::system_colors::ink;
use crate::icons::Icon;
use crate::theme::{InterfaceColorKey, Theme};

/// AppKit's line at 13 points is about 16 tall, where GPUI's default is 21.
const FORM_LINE_HEIGHT: f32 = 1.25;
const CARD_GAP: f32 = 10.0;
const CARD_RADIUS: f32 = 12.0;
const CARD_OPACITY: f32 = 0.03;
const RULE_THICKNESS: f32 = 1.0;
const RULE_OPACITY: f32 = 0.05;
const ROW_SIDE_INSET: f32 = 10.0;
const ROW_VERTICAL_INSET: f32 = 10.0;
const ROW_MIN_HEIGHT: f32 = 36.0;
/// Around a control taller than a line of text.
const CONTROL_VERTICAL_INSET: f32 = 7.0;
const LABEL_GAP: f32 = 16.0;
const WRAPPED_TEXT_GAP: f32 = 6.0;
const NOTE_ICON_SIZE: f32 = 14.0;
const NOTE_ICON_GAP: f32 = 11.0;
const POP_UP_ICON_GAP: f32 = 9.5;
const POP_UP_CHEVRON_GAP: f32 = 12.0;
const POP_UP_CHEVRON_WELL_SIDE: f32 = 20.0;
const POP_UP_CHEVRON_WELL_OPACITY: f32 = 0.08;
const POP_UP_CHEVRON_SIZE: f32 = 12.0;
const POP_UP_HEIGHT: f32 = 24.0;
const POP_UP_END_INSET: f32 = 3.5;

fn tint(theme: &Theme, opacity: f32) -> Hsla {
    ink(theme.is_dark()).opacity(opacity)
}

/// One card a group of rows, down a column; a group with none has no card.
pub fn sheet_form(groups: Vec<Vec<AnyElement>>, theme: &Theme) -> Div {
    let groups = groups.into_iter().filter(|rows| !rows.is_empty());
    div()
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .children(groups.map(|rows| card(rows, theme)))
}

fn card(rows: Vec<AnyElement>, theme: &Theme) -> Div {
    let rule = tint(theme, RULE_OPACITY);
    let rows = rows.into_iter().enumerate().map(|(index, row)| {
        div()
            .when(index > 0, |entry| {
                entry.child(div().h(px(RULE_THICKNESS)).bg(rule))
            })
            .child(row)
    });
    div()
        .flex()
        .flex_col()
        .px(px(ROW_SIDE_INSET))
        .rounded(px(CARD_RADIUS))
        .bg(tint(theme, CARD_OPACITY))
        .children(rows)
}

/// A label and the control at the row's right, on one line.
pub fn form_row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_GAP))
        .min_h(px(ROW_MIN_HEIGHT))
        .py(px(CONTROL_VERTICAL_INSET))
        .child(row_label(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .child(control),
        )
}

/// A label level with the first line of a field several lines tall.
pub fn tall_form_row(label: impl Into<SharedString>, field: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(LABEL_GAP))
        .py(px(ROW_VERTICAL_INSET))
        .line_height(relative(FORM_LINE_HEIGHT))
        .child(row_label(label))
        .child(div().flex_1().min_w_0().child(field))
}

/// A label and text at the row's right, which takes the lines below where it does not fit beside.
pub fn wrapping_form_row(label: impl Into<SharedString>, text: impl Styled + IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(LABEL_GAP))
        .gap_y(px(WRAPPED_TEXT_GAP))
        .py(px(ROW_VERTICAL_INSET))
        .line_height(relative(FORM_LINE_HEIGHT))
        .child(row_label(label))
        .child(text.flex_none().max_w_full().ml_auto().text_right())
}

/// A control from one end of the row to the other, which says itself what it is.
pub fn unlabelled_form_row(control: impl IntoElement) -> Div {
    div().py(px(ROW_VERTICAL_INSET)).child(control)
}

fn row_label(label: impl Into<SharedString>) -> Stateful<Div> {
    let label = label.into();
    read_text(label.clone(), label)
        .flex_none()
        .whitespace_nowrap()
}

/// A line standing in for what there is nothing to pick or fill in for, or
/// saying why the sheet cannot go on.
pub fn form_note(
    icon: Icon,
    icon_color: Hsla,
    text: impl Into<SharedString>,
    text_color: Hsla,
) -> Div {
    let text = text.into();
    let icon_beside_first_line = div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(NOTE_SIZE * FORM_LINE_HEIGHT))
        .child(
            svg()
                .path(icon.path())
                .w(px(NOTE_ICON_SIZE * icon.aspect_ratio()))
                .h(px(NOTE_ICON_SIZE))
                .text_color(icon_color),
        );
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(NOTE_ICON_GAP))
        .py(px(ROW_VERTICAL_INSET))
        .text_size(px(NOTE_SIZE))
        .line_height(relative(FORM_LINE_HEIGHT))
        .text_color(text_color)
        .child(icon_beside_first_line)
        .child(read_text(text.clone(), text).flex_1().min_w_0())
}

/// The chosen value and a chevron in a round well, with no box around them. The
/// caller opens its menu on a press and draws it under the value.
pub fn form_pop_up(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: impl Into<SharedString>,
    icon: Option<AnyElement>,
    theme: &Theme,
) -> Stateful<Div> {
    let chosen = chosen.into();
    let text = sheet_color(theme, InterfaceColorKey::Text);
    let chevron = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(POP_UP_CHEVRON_WELL_SIDE))
        .rounded_full()
        .bg(tint(theme, POP_UP_CHEVRON_WELL_OPACITY))
        .child(
            svg()
                .path(Icon::UpDownChevron.path())
                .size(px(POP_UP_CHEVRON_SIZE))
                .text_color(text),
        );
    div()
        .id(id)
        .role(Role::ComboBox)
        .aria_label(label.into())
        .aria_value(chosen.clone())
        .relative()
        .min_w_0()
        .h(px(POP_UP_HEIGHT))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(POP_UP_CHEVRON_GAP))
        .pr(px(POP_UP_END_INSET))
        .text_color(text)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(POP_UP_ICON_GAP))
                .children(icon)
                .child(div().min_w_0().truncate().child(chosen)),
        )
        .child(chevron)
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, Context, Pixels, TestAppContext, VisualTestContext, Window};

    use super::*;

    struct OneRow(&'static str);

    impl Render for OneRow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let text = div().debug_selector(|| "text".to_owned()).child(self.0);
            div()
                .w(px(300.0))
                .text_size(px(13.0))
                .child(wrapping_form_row("Location:", text).debug_selector(|| "row".to_owned()))
        }
    }

    fn row_and_text(text: &'static str) -> [Bounds<Pixels>; 2] {
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneRow(text));
        let cx: &mut VisualTestContext = cx;
        ["row", "text"].map(|selector| cx.debug_bounds(selector).unwrap())
    }

    #[test]
    fn text_too_long_to_stand_beside_its_label_goes_under_it_whole() {
        let [short_row, short] = row_and_text("/code/widgets");
        let [long_row, long] = row_and_text("/code/widgets-worktrees/ranking");

        assert_eq!(short.right(), short_row.right());
        assert_eq!(long.right(), long_row.right());
        assert!(short_row.size.height < px(ROW_MIN_HEIGHT + 1.0));
        assert_eq!(
            long_row.size.height,
            short_row.size.height + short.size.height + px(WRAPPED_TEXT_GAP)
        );
        assert!(long.left() >= long_row.left());
    }
}
