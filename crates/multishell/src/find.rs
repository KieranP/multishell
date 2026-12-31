//! What every find bar shares, over a file, All changes or a pane: its
//! actions, its field, the bar over the view and what the helper reports.

use gpui::{
    Action, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    Subscription, Window, actions, div, prelude::*, px,
};
use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::find_bar::{
    FindBarButton, FindBarColors, FindBarCount, FindBarParts, MatchCount, find_bar,
};
use multishell_ui::components::glyph_button::GlyphButtonColors;
use multishell_ui::components::text_field::{
    TextField, TextFieldColors, TextFieldEvent, recolor_with_theme,
};
use multishell_ui::key_binding::{OwnedShortcut, Shortcut};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::menus::keystroke_text;
use crate::spoken;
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

/// Return in the field steps on, and Shift+Return back. Bound after a text field's own keys, in
/// which Shift+Return is Return.
pub(crate) fn field_shortcuts() -> Vec<Shortcut> {
    vec![("shift-enter", Box::new(FindPrevious))]
}

/// The selected text Cmd+F puts in the field, once: it stays selected, so a
/// second Cmd+F would take it back over what was typed since.
fn taken_once(selected: Option<String>, taken: &mut Option<String>) -> Option<String> {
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

impl FindBarReport {
    pub(crate) fn new(text: &str, count: Option<MatchCount>) -> FindBarReport {
        FindBarReport {
            text: text.to_owned(),
            total: count.map(|count| count.total),
            selected: count.and_then(|count| count.selected),
        }
    }
}

/// The field of a find bar that is up, and what the view hears while it is.
pub(crate) struct OpenFindField {
    field: Entity<TextField>,
    _heard: [Subscription; 2],
}

/// A view with a find bar over it, whose text outlives a close.
pub(crate) trait HasFindBar: Focusable + Sized + 'static {
    /// `None` while the bar is down.
    fn open_find_field(&self) -> Option<&OpenFindField>;
    fn find_field_slot(&mut self) -> &mut Option<OpenFindField>;
    fn find_text(&self) -> &str;
    /// What Cmd+F would find of the view's selection.
    fn selected_text_to_find(&self, cx: &App) -> Option<String>;
    /// The selection Cmd+F last put in the field.
    fn taken_find_text_slot(&mut self) -> &mut Option<String>;
    /// Another find text than the last, or the same over what is shown now.
    fn search_for(&mut self, text: &str, cx: &mut Context<Self>);
    fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<Self>);
    /// The bar has gone, and what it found goes with it.
    fn forget_matches(&mut self);

    /// The user typed `text` over what was searched for before.
    fn search_typed_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.search_for(text, cx);
    }

    /// As text typed into the bar, which opens if down; the keyboard stays
    /// where it is, as only Cmd+F claims the field.
    fn show_find_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.set_text(text, cx));
        self.search_for(text, cx);
    }

    /// The selected text the first time Cmd+F is pressed over it, `None` from
    /// the field itself.
    fn take_selected_text(&mut self, window: &Window, cx: &App) -> Option<String> {
        if self.is_find_field_focused(window, cx) {
            return None;
        }
        let selected = self.selected_text_to_find(cx);
        taken_once(selected, self.taken_find_text_slot())
    }

    fn find_selected_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let taken = self.take_selected_text(window, cx);
        if let Some(text) = taken.filter(|text| text != self.find_text()) {
            self.show_find_text(&text, window, cx);
        }
    }

    fn find_field(&self) -> Option<&Entity<TextField>> {
        self.open_find_field().map(|open| &open.field)
    }

    /// The find text while the bar is up.
    fn find_bar_text(&self) -> Option<&str> {
        self.open_find_field().map(|_| self.find_text())
    }

    fn is_find_field_focused(&self, window: &Window, cx: &App) -> bool {
        let field = self.find_field();
        field.is_some_and(|field| field.focus_handle(cx).is_focused(window))
    }

    /// The bar's field, brought up with the text found last, all of it
    /// selected, so typing takes its place.
    fn bring_up_find_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextField> {
        if let Some(field) = self.find_field() {
            return field.clone();
        }
        let colors = find_field_colors(cx.global::<Appearance>().theme);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_placeholder(t!("find-prompt").into())
                .with_text(self.find_text())
        });
        let events = cx.subscribe_in(&field, window, |view, _, event, window, cx| match event {
            // Text set from code arrives here after its search already ran.
            TextFieldEvent::Changed(text) if text != view.find_text() => {
                view.search_typed_text(text, cx);
            }
            TextFieldEvent::Changed(_) => {}
            TextFieldEvent::Commit(_) => view.step_find(CycleDirection::Next, cx),
            TextFieldEvent::Cancel => view.close_find(window, cx),
        });
        let theme_changes = recolor_with_theme(&field, find_field_colors, cx);
        *self.find_field_slot() = Some(OpenFindField {
            field: field.clone(),
            _heard: [events, theme_changes],
        });
        field
    }

    /// The user's own close, which gives the keyboard to the view, whatever
    /// had it.
    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_find_field().is_some() {
            self.dismiss_find(cx);
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    /// The helper's and a keybind's, which may be for a view with no keyboard:
    /// it moves only out of the field that goes.
    fn close_find_where_it_is(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keyboard = self.is_find_field_focused(window, cx);
        self.dismiss_find(cx);
        if had_keyboard {
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    fn dismiss_find(&mut self, cx: &mut Context<Self>) {
        *self.find_field_slot() = None;
        self.forget_matches();
        cx.notify();
    }
}

/// `element` hearing the menus' and the keys' find actions for the view it
/// draws, whose Cmd+F is `open`.
pub(crate) fn hears_find_actions<V: HasFindBar, E: InteractiveElement>(
    element: E,
    open: fn(&mut V, &mut Window, &mut Context<V>),
    cx: &Context<V>,
) -> E {
    element
        .on_action(cx.listener(move |view, _: &OpenFind, window, cx| open(view, window, cx)))
        .on_action(cx.listener(|view, _: &FindNext, _, cx| {
            view.step_find(CycleDirection::Next, cx);
        }))
        .on_action(cx.listener(|view, _: &FindPrevious, _, cx| {
            view.step_find(CycleDirection::Previous, cx);
        }))
        .on_action(cx.listener(|view, _: &CloseFind, window, cx| view.close_find(window, cx)))
}

fn find_field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::in_well(theme, InterfaceSection::FindBar)
}

/// The find bar floating over a searched view, its buttons sent to `view`.
pub(crate) fn find_overlay<V: HasFindBar>(
    view: &Entity<V>,
    field: Entity<TextField>,
    count: Option<MatchCount>,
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
        buttons: GlyphButtonColors::of(theme, InterfaceSection::FindBar),
    };
    let stepper = |direction: CycleDirection| {
        let view = view.clone();
        Box::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.step_find(direction, cx));
        })
    };
    let closing = view.clone();
    let parts = FindBarParts {
        field,
        count: count.map(|matches| FindBarCount {
            matches,
            spoken: spoken::match_count(matches),
        }),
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
                closing.update(cx, |view, cx| view.close_find(window, cx));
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
        .child(
            find_bar(parts, colors, metrics)
                .debug_selector(|| "find-bar".to_owned())
                .occlude(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_with_nothing_to_count_reports_its_text_alone() {
        let matches = MatchCount {
            selected: Some(1),
            total: 2,
        };
        let counted = FindBarReport {
            text: "a".to_owned(),
            total: Some(2),
            selected: Some(1),
        };
        assert_eq!(FindBarReport::new("a", Some(matches)), counted);
        let uncounted = FindBarReport {
            total: None,
            selected: None,
            ..counted
        };
        assert_eq!(FindBarReport::new("a", None), uncounted);
    }
}
