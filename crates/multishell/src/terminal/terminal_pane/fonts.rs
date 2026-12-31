//! The fonts a pane is drawn in, kept to those chosen in Settings and those installed.

use std::rc::Rc;

use gpui::{App, Context, Window};
use multishell_terminal::config::TerminalSettings;
use multishell_terminal::named_faces::named_face;
use multishell_terminal::terminal_font::{
    ChosenFont, TerminalFonts, terminal_fonts, wanted_families,
};
use multishell_ui::installed_families::installed_families;

use super::TerminalPane;
use crate::workspace_state::saved_workspace;

impl TerminalPane {
    /// The next layout measures the new cells and resizes the session to them.
    pub(super) fn follow_chosen_font(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let chosen = saved_font(cx);
        if chosen == self.chosen_font {
            return;
        }
        self.fonts
            .change_to(drawn_fonts(&chosen, &self.settings, cx));
        self.chosen_font = chosen;
        cx.notify();
    }

    /// A family or a face the user names was found among those installed.
    pub(super) fn follow_found_fonts(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let fonts = drawn_fonts(&self.chosen_font, &self.settings, cx);
        if fonts != *self.fonts.chosen() {
            self.fonts.change_to(fonts);
            cx.notify();
        }
    }
}

/// The terminal's font as Settings > Appearance has it saved.
pub(super) fn saved_font(cx: &App) -> ChosenFont {
    let saved = saved_workspace(cx)
        .map(|workspace| workspace.appearance.clone())
        .unwrap_or_default();
    ChosenFont {
        family: saved.terminal_font_name,
        size: saved.terminal_font_size as f32,
    }
}

pub(super) fn drawn_fonts(
    chosen: &ChosenFont,
    settings: &TerminalSettings,
    cx: &mut App,
) -> Rc<TerminalFonts> {
    let installed = installed_families(&wanted_families(chosen, &settings.font), cx);
    Rc::new(terminal_fonts(
        chosen,
        &settings.font,
        &installed,
        |family, name| named_face(family, name, cx),
    ))
}
