use gpui::{Hsla, Rgba};

/// A colour as a theme file writes one: three channels and an alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Rgb {
    red: u8,
    green: u8,
    blue: u8,
    /// 255 is opaque.
    alpha: u8,
}

impl Rgb {
    pub(crate) const BLACK: Rgb = Rgb::new(0, 0, 0);

    pub(crate) const fn new(red: u8, green: u8, blue: u8) -> Rgb {
        Rgb::with_alpha(red, green, blue, 255)
    }

    pub(crate) const fn with_alpha(red: u8, green: u8, blue: u8, alpha: u8) -> Rgb {
        Rgb {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// Red, green and blue, for a consumer that takes no alpha.
    pub(crate) fn channels(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }

    pub(crate) fn opaque(self) -> Rgb {
        Rgb::new(self.red, self.green, self.blue)
    }

    /// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, the `#` optional. Read on
    /// every render, so it scans the bytes in place; see appearance/themes.md.
    pub(crate) fn parse_hex(text: &str) -> Option<Rgb> {
        // Hand-edited theme files pick up stray spaces; the base theme's
        // colour in place of the one written would be a harsh price for one.
        let text = text.trim_matches([' ', '\t']);
        let digits = text.strip_prefix('#').unwrap_or(text).as_bytes();
        if !matches!(digits.len(), 3 | 4 | 6 | 8) {
            return None;
        }
        let mut nibbles = [0_u8; 8];
        for (slot, byte) in nibbles.iter_mut().zip(digits) {
            *slot = nibble(*byte)?;
        }
        Some(if digits.len() <= 4 {
            let doubled = |index: usize| nibbles[index] << 4 | nibbles[index];
            let alpha = if digits.len() == 4 { doubled(3) } else { 255 };
            Rgb::with_alpha(doubled(0), doubled(1), doubled(2), alpha)
        } else {
            let pair = |index: usize| nibbles[2 * index] << 4 | nibbles[2 * index + 1];
            let alpha = if digits.len() == 8 { pair(3) } else { 255 };
            Rgb::with_alpha(pair(0), pair(1), pair(2), alpha)
        })
    }
}

impl From<Rgb> for Hsla {
    fn from(rgb: Rgb) -> Hsla {
        let channel = |value: u8| f32::from(value) / 255.0;
        Rgba {
            r: channel(rgb.red),
            g: channel(rgb.green),
            b: channel(rgb.blue),
            a: channel(rgb.alpha),
        }
        .into()
    }
}

/// One hex digit's value; `None` for anything else, a sign included.
fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKY: Rgb = Rgb::new(0x5a, 0xa9, 0xf8);

    fn parse(text: &str) -> Option<Rgb> {
        Rgb::parse_hex(text)
    }

    #[test]
    fn a_six_digit_colour_reads_the_same_with_or_without_a_hash() {
        assert_eq!(parse("#5aa9f8"), Some(SKY));
        assert_eq!(parse("5aa9f8"), Some(SKY));
    }

    #[test]
    fn a_three_digit_colour_doubles_each_digit() {
        assert_eq!(parse("#f0a"), Some(Rgb::new(0xff, 0x00, 0xaa)));
    }

    #[test]
    fn an_empty_short_or_non_hex_colour_is_refused() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("#12345"), None);
        assert_eq!(parse("#gggggg"), None);
    }

    #[test]
    fn surrounding_whitespace_is_forgiven_but_not_a_space_inside() {
        assert_eq!(parse(" #5aa9f8 "), Some(SKY));
        assert_eq!(parse("\t5aa9f8"), Some(SKY));
        assert_eq!(parse("#5a a9f8"), None);
    }

    #[test]
    fn a_leading_sign_is_not_a_colour() {
        assert_eq!(parse("#+abcde"), None);
        assert_eq!(parse("+abcde"), None);
        assert_eq!(parse("-abcde"), None);
    }

    #[test]
    fn an_eight_digit_colour_carries_its_alpha() {
        assert_eq!(
            parse("#5aa9f880"),
            Some(Rgb::with_alpha(0x5a, 0xa9, 0xf8, 0x80))
        );
        assert_eq!(parse("5aa9f800").map(|it| it.alpha), Some(0));
        assert_eq!(parse("#5aa9f8ff"), Some(SKY));
    }

    #[test]
    fn a_four_digit_colour_doubles_its_alpha_digit_too() {
        assert_eq!(
            parse("#f0f8"),
            Some(Rgb::with_alpha(0xff, 0x00, 0xff, 0x88))
        );
    }

    #[test]
    fn other_lengths_and_bad_alpha_digits_are_still_refused() {
        for text in [
            "#5aa9f8f",
            "#5aa9f8fff",
            "#5aa9f8zz",
            "#f0fz",
            "#ab",
            "#abcde",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_colour_with_alpha_loses_it_when_made_opaque() {
        let faint = Rgb::with_alpha(0x5a, 0xa9, 0xf8, 0x80);
        assert_eq!(faint.opaque(), SKY);
    }

    #[test]
    fn a_colour_reaches_the_window_with_its_channels_and_alpha() {
        let drawn = Rgba::from(Hsla::from(Rgb::with_alpha(0xff, 0x00, 0x00, 0x80)));
        assert!((drawn.r - 1.0).abs() < 1e-4, "{drawn:?}");
        assert!(drawn.g.abs() < 1e-4 && drawn.b.abs() < 1e-4, "{drawn:?}");
        assert!((drawn.a - 128.0 / 255.0).abs() < 1e-4, "{drawn:?}");
    }
}
