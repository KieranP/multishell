//! The field's text, caret and selection, painted from what it holds and clipped to its box, and
//! the place the platform's input system is handed the keyboard.

use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, InspectorElementId, LayoutId, MouseMoveEvent, PaintQuad, Pixels, Point,
    SharedString, Style, TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};

use super::field_layout::FieldLayout;
use super::field_scroll::{scroll_revealing, scroll_within};
use super::{CARET_WIDTH, TextField};

pub(super) struct FieldText {
    pub(super) field: Entity<TextField>,
}

pub(super) struct FieldPaint {
    layout: Rc<FieldLayout>,
    origin: Point<Pixels>,
    caret: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

/// What the field shows, its placeholder while empty, in runs that underline
/// what an input method is composing.
fn shown_text(field: &TextField, window: &Window) -> (SharedString, Vec<TextRun>, Pixels) {
    let edited = &field.edited;
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let (shown, color) = if edited.text().is_empty() {
        (field.placeholder.clone(), field.colors.placeholder)
    } else {
        (
            SharedString::from(edited.text().to_owned()),
            field.colors.text,
        )
    };
    let run = TextRun {
        len: shown.len(),
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = match edited.marked() {
        Some(marked) if !edited.text().is_empty() => [
            TextRun {
                len: marked.start,
                ..run.clone()
            },
            TextRun {
                len: marked.len(),
                underline: Some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            },
            TextRun {
                len: shown.len() - marked.end,
                ..run
            },
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect(),
        _ => vec![run],
    };
    (shown, runs, font_size)
}

/// What lines wrap at in a field `width` wide. One that ends at the right edge
/// leaves the caret room there.
fn wrap_width_of(field_width: Pixels, is_aligned_right: bool) -> Pixels {
    match is_aligned_right {
        true => field_width - px(CARET_WIDTH),
        false => field_width,
    }
}

impl Element for FieldText {
    type RequestLayoutState = ();
    type PrepaintState = FieldPaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    /// A multi-line field is as tall as its wrapped lines, held to its limits.
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let field = self.field.read(cx);
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let Some(limits) = field.line_limits.clone() else {
            style.size.height = line_height.into();
            return (window.request_layout(style, [], cx), ());
        };
        if field.fills_height {
            style.size.height = relative(1.).into();
            return (window.request_layout(style, [], cx), ());
        }
        let (shown, runs, font_size) = shown_text(field, window);
        let is_aligned_right = field.is_aligned_right;
        let measure = move |known: gpui::Size<Option<Pixels>>,
                            available: gpui::Size<AvailableSpace>,
                            window: &mut Window,
                            _: &mut App| {
            let field_width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let layout = FieldLayout::shape(
                shown.clone(),
                &runs,
                font_size,
                line_height,
                field_width.map(|width| wrap_width_of(width, is_aligned_right)),
                window,
            );
            let lines = layout
                .visual_line_count()
                .clamp(*limits.start(), *limits.end());
            size(
                field_width.unwrap_or(layout.width()),
                line_height * lines as f32,
            )
        };
        (window.request_measured_layout(style, measure), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> FieldPaint {
        let field = self.field.read(cx);
        let has_keyboard = field.focus_handle.is_focused(window);
        if has_keyboard && (field.reveals_caret || !field.had_keyboard) {
            window.request_autoscroll(bounds);
        }
        let is_multi_line = field.line_limits.is_some();
        let (shown, runs, font_size) = shown_text(field, window);
        let line_height = window.line_height();
        let wrap_width =
            is_multi_line.then(|| wrap_width_of(bounds.size.width, field.is_aligned_right));
        let layout = FieldLayout::shape(shown, &runs, font_size, line_height, wrap_width, window)
            .aligned_right(field.is_aligned_right);
        let selection = field.edited.selection();
        let caret_at = layout.position_of(field.edited.caret());
        let follow = |scroll: Pixels, shown: Pixels, length: Pixels, view: Pixels, content| {
            let scroll = f32::from(scroll);
            let shown = f32::from(shown)..f32::from(shown + length);
            px(match field.reveals_caret {
                true => scroll_revealing(scroll, shown, f32::from(view), content),
                false => scroll_within(scroll, f32::from(view), content),
            })
        };
        let scroll = if is_multi_line {
            let content = f32::from(layout.height());
            let y = follow(
                field.scroll.y,
                caret_at.y,
                line_height,
                bounds.size.height,
                content,
            );
            point(px(0.0), y)
        } else {
            let content = f32::from(layout.width()) + CARET_WIDTH;
            let x = follow(
                field.scroll.x,
                caret_at.x,
                px(CARET_WIDTH),
                bounds.size.width,
                content,
            );
            let x = field.aligned(f32::from(x), f32::from(bounds.size.width), content);
            point(x, px(0.0))
        };
        let origin = bounds.origin - scroll;
        let selection_quads = layout
            .range_boxes(selection.clone())
            .into_iter()
            .map(|it| {
                let moved = Bounds::new(it.origin + origin, it.size);
                fill(moved, field.colors.selection)
            })
            .collect();
        let shows_caret = has_keyboard
            && window.is_window_active()
            && selection.is_empty()
            && !field.is_read_only;
        let caret = fill(
            Bounds::new(caret_at + origin, size(px(CARET_WIDTH), line_height)),
            field.colors.caret,
        );
        let layout = Rc::new(layout);
        let kept = layout.clone();
        let is_caret_lit = self.field.update(cx, |field, cx| {
            field.scroll = scroll;
            field.reveals_caret = false;
            field.had_keyboard = has_keyboard;
            field.has_left_since_drawn = false;
            field.last_layout = Some(kept);
            field.last_bounds = Some(bounds);
            field.caret_blink.follow_draw(shows_caret, cx)
        });
        FieldPaint {
            layout,
            origin,
            caret: is_caret_lit.then_some(caret),
            selection: selection_quads,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        paint: &mut FieldPaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let field = self.field.read(cx);
        let focus_handle = field.focus_handle.clone();
        if !field.is_read_only {
            window.handle_input(
                &focus_handle,
                ElementInputHandler::new(bounds, self.field.clone()),
                cx,
            );
        }
        if field.pointer_selection.is_some() {
            let field = self.field.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    field.update(cx, |field, cx| field.pointer_moved(event, window, cx));
                }
            });
        }
        let is_focused = focus_handle.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if is_focused {
                for quad in paint.selection.drain(..) {
                    window.paint_quad(quad);
                }
            }
            paint.layout.paint(paint.origin, window, cx);
            if let Some(caret) = paint.caret.take() {
                window.paint_quad(caret);
            }
        });
    }
}
