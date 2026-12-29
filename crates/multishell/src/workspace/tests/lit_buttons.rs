use gpui::{Hsla, Modifiers, VisualTestContext, div, point};
use multishell_ui::components::drawn_alert;
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_button};
use multishell_ui::icons::Icon;

use super::keyed::Keyed;
use super::*;
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::show_alert;
use crate::words::t;

const ALERTING: &str = "alerting-button";
const FILL: Hsla = gpui::red();

impl Keyed {
    fn is_sidebar_button_lit(&mut self, button: &str) -> bool {
        let fill = self.color(InterfaceColorKey::Fill, InterfaceSection::ProjectsPanel);
        let bounds = self.bounds(button);
        self.is_filled(bounds, fill)
    }

    fn move_pointer_to(&mut self, at: gpui::Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn light_sidebar_button(&mut self, button: &str) {
        assert!(!self.is_sidebar_button_lit(button));
        let at = self.center(button);
        self.move_pointer_to(at);
        assert!(self.is_sidebar_button_lit(button));
    }
}

#[test]
fn a_button_goes_out_under_the_sheet_it_opened_and_stays_out_as_the_sheet_closes() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.light_sidebar_button("new-remote-project");

    keyed.click("new-remote-project");
    assert!(keyed.has_sheet());
    assert!(!keyed.is_sidebar_button_lit("new-remote-project"));

    keyed.move_pointer_to(point(px(400.0), px(200.0)));
    keyed.cx.simulate_keystrokes("escape");
    keyed.cx.run_until_parked();
    assert!(!keyed.has_sheet());
    assert!(!keyed.is_sidebar_button_lit("new-remote-project"));
}

#[test]
fn a_button_goes_out_as_it_opens_the_folder_picker() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.light_sidebar_button("new-project");

    keyed.click("new-project");

    assert!(!keyed.is_sidebar_button_lit("new-project"));
}

struct AlertingButton;

impl Render for AlertingButton {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = GlyphButtonColors {
            glyph: gpui::white(),
            hovered_glyph: gpui::white(),
            hover_fill: FILL,
        };
        let button = glyph_button(ALERTING, Icon::Plus, "Alert", colors);
        div()
            .size_full()
            .flex()
            .child(button.on_click(|_, window, cx| {
                let words = AlertWords::new("Sorry".to_owned(), "Why.".to_owned());
                drop(show_alert(&words, window, cx));
            }))
    }
}

fn is_alerting_button_lit(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|window, _| {
        let mut quads = window.painted_quads().into_iter();
        quads.any(|quad| quad.background == FILL.into())
    })
}

#[test]
fn a_button_goes_out_under_the_alert_it_raised_be_it_the_systems_or_drawn_by_the_app() {
    for is_drawn in [false, true] {
        let mut cx = TestAppContext::single();
        if is_drawn {
            cx.update(drawn_alert::init);
        }
        let (_, cx) = cx.add_window_view(|_, _| AlertingButton);
        let at = cx.debug_bounds(ALERTING).unwrap().center();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        assert!(is_alerting_button_lit(cx));

        cx.simulate_click(at, Modifiers::none());
        assert!(!is_alerting_button_lit(cx), "drawn: {is_drawn}");

        if is_drawn {
            cx.simulate_mouse_move(point(px(300.0), px(300.0)), None, Modifiers::none());
            cx.update(|_, cx| drawn_alert::answer_for_test("Sorry", 0, cx));
        } else {
            cx.simulate_prompt_answer(&t!("action-ok"));
        }
        assert!(!is_alerting_button_lit(cx), "drawn: {is_drawn}, put away");

        cx.simulate_mouse_move(at, None, Modifiers::none());
        assert!(is_alerting_button_lit(cx), "drawn: {is_drawn}, back");
    }
}
