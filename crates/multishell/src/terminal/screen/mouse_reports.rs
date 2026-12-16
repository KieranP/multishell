//! What a program that asked for the mouse is sent, in the tracking mode and
//! format it chose, through libghostty's encoder.

use libghostty_vt::key::Mods;
use libghostty_vt::mouse::{Action, Button, EncoderSize, Event, Position, Shape};

use super::Screen;

/// One mouse event for the program, at a place in the pane's device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PointerReport {
    pub(crate) action: Action,
    pub(crate) button: Option<Button>,
    pub(crate) mods: Mods,
    pub(crate) x: f32,
    pub(crate) y: f32,
    /// A button is down, this one included, so a drag out of the pane
    /// still reports.
    pub(crate) any_button_pressed: bool,
}

impl Screen {
    pub(crate) fn program_tracks_mouse(&self) -> bool {
        self.terminal.is_mouse_tracking().unwrap_or(false)
    }

    /// The pointer the program names (OSC 22). Until it does, text, or an arrow while
    /// it holds the mouse, which libghostty-vt leaves to its host.
    pub(crate) fn pointer_shape(&self) -> Shape {
        match self.terminal.mouse_shape() {
            Ok(Shape::Text) | Err(_) if self.program_tracks_mouse() => Shape::Default,
            named => named.unwrap_or(Shape::Text),
        }
    }

    /// Empty where the program's mode leaves the event out, or where a
    /// motion stays in the cell last reported.
    pub(crate) fn encode_mouse(&mut self, report: PointerReport) -> Vec<u8> {
        let surface = self.surface;
        let grid_width = u32::from(self.size.columns) * self.size.cell_width;
        let grid_height = u32::from(self.size.rows) * self.size.cell_height;
        let size = EncoderSize {
            screen_width: surface.width,
            screen_height: surface.height,
            cell_width: self.size.cell_width,
            cell_height: self.size.cell_height,
            padding_top: surface.padding_top,
            padding_bottom: surface
                .height
                .saturating_sub(surface.padding_top + grid_height),
            padding_right: surface
                .width
                .saturating_sub(surface.padding_left + grid_width),
            padding_left: surface.padding_left,
        };
        self.mouse
            .set_options_from_terminal(&self.terminal)
            .set_any_button_pressed(report.any_button_pressed);
        if self.mouse.set_size(size).is_err() {
            return Vec::new();
        }
        let Ok(mut event) = Event::new() else {
            return Vec::new();
        };
        event
            .set_action(report.action)
            .set_button(report.button)
            .set_mods(report.mods)
            .set_position(Position {
                x: report.x,
                y: report.y,
            });
        let mut bytes = Vec::new();
        match self.mouse.encode_to_vec(&event, &mut bytes) {
            Ok(()) => bytes,
            Err(_) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::grid_geometry::SurfaceSize;
    use crate::terminal::screen::tests::screen_of;

    fn report(action: Action, button: Option<Button>, column: f32, row: f32) -> PointerReport {
        PointerReport {
            action,
            button,
            mods: Mods::empty(),
            x: 16.0 + column * 8.0 + 2.0,
            y: 12.0 + row * 16.0 + 2.0,
            any_button_pressed: button.is_some(),
        }
    }

    fn screen_with_padding() -> Screen {
        let mut screen = screen_of(20, 4, &TerminalSettings::default());
        screen.set_surface(SurfaceSize {
            width: 16 + 20 * 8 + 16,
            height: 12 + 4 * 16 + 12,
            padding_left: 16,
            padding_top: 12,
        });
        screen
    }

    #[test]
    fn nothing_is_reported_until_the_program_asks_for_the_mouse() {
        let mut screen = screen_with_padding();
        assert!(!screen.program_tracks_mouse());
        let press = report(Action::Press, Some(Button::Left), 2.0, 1.0);
        assert_eq!(screen.encode_mouse(press), b"");
    }

    #[test]
    fn a_click_reports_its_cell_past_the_padding_in_the_programs_format() {
        let mut screen = screen_with_padding();
        screen.write(b"\x1b[?1000h\x1b[?1006h");
        assert!(screen.program_tracks_mouse());
        let press = report(Action::Press, Some(Button::Left), 2.0, 1.0);
        assert_eq!(screen.encode_mouse(press), b"\x1b[<0;3;2M");
        let release = report(Action::Release, Some(Button::Left), 2.0, 1.0);
        assert_eq!(screen.encode_mouse(release), b"\x1b[<0;3;2m");
    }

    #[test]
    fn a_wheel_turn_is_reported_as_button_four_or_five() {
        let mut screen = screen_with_padding();
        screen.write(b"\x1b[?1000h\x1b[?1006h");
        let up = report(Action::Press, Some(Button::Four), 0.0, 0.0);
        assert_eq!(screen.encode_mouse(up), b"\x1b[<64;1;1M");
        let down = report(Action::Press, Some(Button::Five), 0.0, 0.0);
        assert_eq!(screen.encode_mouse(down), b"\x1b[<65;1;1M");
    }

    #[test]
    fn motion_is_reported_only_in_the_modes_that_ask_and_once_a_cell() {
        let mut screen = screen_with_padding();
        screen.write(b"\x1b[?1000h\x1b[?1006h");
        let hover = report(Action::Motion, None, 3.0, 1.0);
        assert_eq!(screen.encode_mouse(hover), b"");
        screen.write(b"\x1b[?1003h");
        assert_eq!(screen.encode_mouse(hover), b"\x1b[<35;4;2M");
        assert_eq!(screen.encode_mouse(hover), b"");
    }

    #[test]
    fn a_drag_out_of_the_pane_still_reports_while_a_button_is_down() {
        let mut screen = screen_with_padding();
        screen.write(b"\x1b[?1002h\x1b[?1006h");
        let mut outside = report(Action::Motion, Some(Button::Left), 0.0, 0.0);
        outside.y = -30.0;
        assert_eq!(screen.encode_mouse(outside), b"\x1b[<32;1;1M");
        outside.any_button_pressed = false;
        outside.button = None;
        outside.x += 8.0;
        assert_eq!(screen.encode_mouse(outside), b"");
    }
}
