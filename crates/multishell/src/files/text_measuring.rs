//! How wide text is as a file's rows draw it, and how wide a file's widest line is.

use gpui::{Font, Window, px};
use multishell_ui::text_width::shaped_line;

/// How far apart two advances of one fixed-pitch font round.
const FIXED_PITCH_TOLERANCE: f32 = 0.01;
/// The widest glyph measured, U+FDFD, is 5.3 monospaced advances in one UTF-16 unit.
const WIDEST_UNIT_IN_ASCII_ADVANCES: f32 = 6.0;
/// Shaping rounds, so lines of as many wide characters differ by less than this.
const TOO_NEAR_TO_MEASURE: f32 = 1.0;

pub(super) fn measured_width(window: &Window, font: &Font, size: f32, text: &str) -> f32 {
    f32::from(shaped_line(window.text_system(), font.clone(), size, text).width)
}

/// How wide a font draws the characters that make up most lines. An ideograph comes from a fallback
/// font, 0.94 of the size beside the system's own face and the whole of it beside Menlo.
#[derive(Clone, Copy)]
pub(super) struct Advances {
    widest_ascii: f32,
    is_fixed_pitch: bool,
    ideograph: f32,
    hangul: f32,
}

impl Advances {
    pub(super) fn of(font: &Font, size: f32, window: &Window) -> Advances {
        let ideograph = measured_width(window, font, size, "\u{6F22}");
        let hangul = measured_width(window, font, size, "\u{AC00}");
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(font);
        let advances: Option<Vec<f32>> = (' '..='~')
            .map(|character| {
                let advance = text_system.advance(font_id, px(size), character).ok()?;
                Some(f32::from(advance.width))
            })
            .collect();
        let Some(advances) = advances else {
            return Advances {
                widest_ascii: size,
                is_fixed_pitch: false,
                ideograph,
                hangul,
            };
        };
        let widest = advances.iter().copied().fold(0.0, f32::max);
        let narrowest = advances.iter().copied().fold(f32::INFINITY, f32::min);
        Advances {
            widest_ascii: widest,
            is_fixed_pitch: widest - narrowest < FIXED_PITCH_TOLERANCE,
            ideograph,
            hangul,
        }
    }

    /// No less than `character` is drawn across.
    fn bound_of(self, character: char) -> f32 {
        match character {
            ' '..='~' => self.widest_ascii,
            '\u{3000}'..='\u{3029}'
            | '\u{3041}'..='\u{3096}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{FF01}'..='\u{FF60}' => self.ideograph,
            '\u{AC00}'..='\u{D7A3}' => self.hangul,
            other => other.len_utf16() as f32 * WIDEST_UNIT_IN_ASCII_ADVANCES * self.widest_ascii,
        }
    }
}

/// How wide the widest of `lines` is drawn. Measuring is slow, so a plain line
/// in a fixed-pitch font is counted, and one that could not be widest is skipped.
pub(super) fn widest_line<'a>(
    lines: impl Iterator<Item = &'a str>,
    advances: Advances,
    width_of: impl Fn(&str) -> f32,
) -> f32 {
    let mut widest: f32 = 0.0;
    let mut unmeasured: Vec<(f32, &str)> = Vec::new();
    for line in lines {
        if line.bytes().all(|it| matches!(it, b' '..=b'~')) {
            let width = line.len() as f32 * advances.widest_ascii;
            if advances.is_fixed_pitch {
                widest = widest.max(width);
            } else {
                unmeasured.push((width, line));
            }
            continue;
        }
        let bound = line.chars().map(|it| advances.bound_of(it)).sum();
        unmeasured.push((bound, line));
    }
    unmeasured.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    for (bound, line) in unmeasured {
        if bound <= widest + TOO_NEAR_TO_MEASURE {
            break;
        }
        widest = widest.max(width_of(line));
    }
    widest
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[cfg(target_os = "macos")]
    const FONT_SIZE: f32 = 12.0;
    const WIDE: &str = "\u{6F22}";

    fn advances(widest_ascii: f32, is_fixed_pitch: bool) -> Advances {
        Advances {
            widest_ascii,
            is_fixed_pitch,
            ideograph: 20.0,
            hangul: 18.0,
        }
    }

    fn measured(lines: &[&str], advances: Advances) -> (f32, Vec<String>) {
        let asked = RefCell::new(Vec::new());
        let widest = widest_line(lines.iter().copied(), advances, |text| {
            asked.borrow_mut().push(text.to_owned());
            (text.chars().count() + text.matches(WIDE).count()) as f32 * 10.0
        });
        (widest, asked.into_inner())
    }

    #[test]
    fn only_a_line_that_could_be_the_widest_is_measured() {
        let fixed = advances(10.0, true);
        let (two_accents, three_accents) = ("\u{E9}".repeat(2), "\u{E9}".repeat(3));

        let (widest, asked) = measured(&["abcdefghijkl", &two_accents, &three_accents], fixed);
        assert_eq!((widest, asked), (120.0, vec![three_accents]));

        let (widest, _) = measured(&["abc", &WIDE.repeat(2)], fixed);
        assert_eq!(widest, 40.0);
    }

    #[test]
    fn of_many_lines_of_wide_characters_one_of_the_widest_is_measured() {
        let lines: Vec<String> = (0..9).map(|line| WIDE.repeat(4 + line % 3)).collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

        let (widest, asked) = measured(&lines, advances(10.0, true));

        assert_eq!((widest, asked), (120.0, vec![WIDE.repeat(6)]));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn no_wide_character_is_drawn_wider_than_its_bound_in_a_macs_fonts() {
        let text_system = std::sync::Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let dispatcher = gpui::TestDispatcher::new(0);
        let mut cx = gpui::TestAppContext::build_with_text_system(dispatcher, None, text_system);
        let window = cx.add_window(|_, _| gpui::Empty);
        for family in [multishell_ui::fonts::MONOSPACED_FAMILY, "Menlo", "Monaco"] {
            let font = gpui::font(family);
            let wider: Vec<char> = window
                .update(&mut cx, |_, window, _| {
                    let advances = Advances::of(&font, FONT_SIZE, window);
                    ('\u{3000}'..='\u{FF60}')
                        .step_by(11)
                        .filter(|character| {
                            let text = character.to_string();
                            let width = measured_width(window, &font, FONT_SIZE, &text);
                            width > advances.bound_of(*character) + FIXED_PITCH_TOLERANCE
                        })
                        .collect()
                })
                .unwrap();
            assert!(wider.is_empty(), "{family}: {wider:?}");
        }
    }

    #[test]
    fn a_proportional_fonts_plain_lines_are_measured_too() {
        let (widest, asked) = measured(&["abcd", "ab"], advances(15.0, false));

        assert_eq!((widest, asked), (40.0, vec!["abcd".to_owned()]));
    }
}
