//! What every find bar shares, over a file, All changes or a pane: its
//! actions, its field, the bar over the view and what the helper reports.

use gpui::{
    Action, App, AppContext, Context, Entity, IntoElement, Window, actions, div, prelude::*, px,
};
use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides};
use multishell_core::shared::cycle_direction::CycleDirection;

use crate::app::{OwnedShortcut, Shortcut};
use crate::appearance::Appearance;
use crate::components::find_bar::{
    FindBarButton, FindBarColors, FindBarParts, MatchCount, find_bar,
};
use crate::components::glyph_button::GlyphButtonColors;
use crate::components::text_field::{TextField, TextFieldColors};
use crate::settings::shortcuts::keystroke_text;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

const FIND_BAR_INSET: f32 = 12.0;

actions!(find, [OpenFind, FindNext, FindPrevious, CloseFind]);

/// The menus' own keys for them, over a pane, a file or All changes alike.
pub(crate) fn shortcuts(shortcuts: &ShortcutOverrides) -> Vec<OwnedShortcut> {
    let finds: [(ShortcutCommand, Box<dyn Action>); 4] = [
        (ShortcutCommand::Find, Box::new(OpenFind)),
        (ShortcutCommand::FindNext, Box::new(FindNext)),
        (ShortcutCommand::FindPrevious, Box::new(FindPrevious)),
        (ShortcutCommand::CloseFind, Box::new(CloseFind)),
    ];
    finds
        .into_iter()
        .filter_map(|(command, action)| Some((keystroke_text(shortcuts.keys(command)?), action)))
        .collect()
}

/// Return in the field steps on, and Shift+Return back.
pub(crate) fn field_shortcuts() -> Vec<Shortcut> {
    vec![("shift-enter", Box::new(FindPrevious))]
}

/// The selected text Cmd+F puts in the field, once: it stays selected, so a
/// second Cmd+F would take it back over what was typed since.
pub(crate) fn taken_once(selected: Option<String>, taken: &mut Option<String>) -> Option<String> {
    let is_new = selected != *taken;
    taken.clone_from(&selected);
    selected.filter(|_| is_new)
}

/// A find bar as the helper prints it: `total` and `selected`, from 0, are
/// `None` while there is nothing to count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindBarReport {
    pub(crate) text: String,
    pub(crate) total: Option<usize>,
    pub(crate) selected: Option<usize>,
}

/// Starts with `text` selected, so typing takes its place.
pub(crate) fn new_find_field<V: 'static>(
    text: &str,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<TextField> {
    let colors = find_field_colors(cx);
    cx.new(|cx| {
        TextField::new(colors, window, cx)
            .with_placeholder(t!("find-prompt").into())
            .with_text(text)
    })
}

pub(crate) fn find_field_colors(cx: &App) -> TextFieldColors {
    let theme = cx.global::<Appearance>().theme;
    let color = |key| theme.interface_color(key, InterfaceSection::FindBar);
    TextFieldColors {
        text: color(InterfaceColorKey::FieldText),
        placeholder: color(InterfaceColorKey::FieldTextSecondary),
        selection: color(InterfaceColorKey::SelectionBackground),
    }
}

/// The find bar floating over a searched view, its buttons sent to `view`.
pub(crate) fn find_overlay<V: 'static>(
    view: &Entity<V>,
    field: Entity<TextField>,
    count: Option<MatchCount>,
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
        field_border: color(InterfaceColorKey::FieldBorder),
        count: color(InterfaceColorKey::FieldTextSecondary),
        buttons: GlyphButtonColors {
            glyph: color(InterfaceColorKey::TextSecondary),
            hovered_glyph: color(InterfaceColorKey::Text),
            hover_fill: color(InterfaceColorKey::Fill),
        },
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
        .top_0()
        .left_0()
        .w_full()
        .p(px(FIND_BAR_INSET))
        .flex()
        .justify_end()
        .child(find_bar(parts, colors, metrics).occlude())
}
