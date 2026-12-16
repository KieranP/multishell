//! The `font-` keys: the fonts that draw a terminal's text, and which
//! characters go to a font of their own.

use std::ops::RangeInclusive;

use super::value::parse_flags;

/// One of something for each of the faces text is drawn in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ByFace<T> {
    pub(crate) regular: T,
    pub(crate) bold: T,
    pub(crate) italic: T,
    pub(crate) bold_italic: T,
}

impl<T> ByFace<T> {
    pub(crate) fn of(&self, is_bold: bool, is_italic: bool) -> &T {
        match (is_bold, is_italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }
}

/// `font-style` and its siblings: which of a family's faces a style takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum FaceStyle {
    /// The one whose weight and slant are asked for.
    #[default]
    Matched,
    /// The regular face draws this style too.
    Disabled,
    /// The one the font itself gives this name, such as `Heavy`.
    Named(String),
}

impl FaceStyle {
    fn parse(value: &str) -> FaceStyle {
        match value {
            "" | "default" => FaceStyle::Matched,
            "false" => FaceStyle::Disabled,
            name => FaceStyle::Named(name.to_owned()),
        }
    }
}

/// `font-codepoint-map`: characters drawn in another font wherever it has them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CodePointFont {
    pub(crate) code_points: RangeInclusive<u32>,
    pub(crate) family: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FontSettings {
    /// The first of a list is the face; later ones fill in characters it lacks.
    pub(crate) families: ByFace<Vec<String>>,
    pub(crate) styles: ByFace<FaceStyle>,
    pub(crate) features: Vec<(String, u32)>,
    pub(crate) code_point_fonts: Vec<CodePointFont>,
    /// `font-shaping-break`: a ligature comes apart under the cursor.
    pub(crate) breaks_at_cursor: bool,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            families: ByFace::default(),
            styles: ByFace::default(),
            features: Vec::new(),
            code_point_fonts: Vec::new(),
            breaks_at_cursor: true,
        }
    }
}

impl FontSettings {
    /// An empty value puts the key back to its default, as in Ghostty.
    pub(super) fn apply(&mut self, key: &str, value: &str) -> Option<()> {
        match key {
            "font-family" => add_family(&mut self.families.regular, value),
            "font-family-bold" => add_family(&mut self.families.bold, value),
            "font-family-italic" => add_family(&mut self.families.italic, value),
            "font-family-bold-italic" => add_family(&mut self.families.bold_italic, value),
            "font-style" => self.styles.regular = FaceStyle::parse(value),
            "font-style-bold" => self.styles.bold = FaceStyle::parse(value),
            "font-style-italic" => self.styles.italic = FaceStyle::parse(value),
            "font-style-bold-italic" => self.styles.bold_italic = FaceStyle::parse(value),
            "font-feature" if value.is_empty() => self.features.clear(),
            "font-feature" => self.features.extend(font_features(value)),
            "font-codepoint-map" if value.is_empty() => self.code_point_fonts.clear(),
            "font-codepoint-map" => self.code_point_fonts.extend(code_point_fonts(value)?),
            "font-shaping-break" if value.is_empty() => self.breaks_at_cursor = true,
            "font-shaping-break" => {
                let mut flags = [self.breaks_at_cursor];
                parse_flags(value, &["cursor"], &mut flags)?;
                [self.breaks_at_cursor] = flags;
            }
            _ => return None,
        }
        Some(())
    }
}

fn add_family(families: &mut Vec<String>, family: &str) {
    if family.is_empty() {
        families.clear();
    } else {
        families.push(family.to_owned());
    }
}

/// `U+E000-U+F8FF,U+2500=Symbols Nerd Font`.
fn code_point_fonts(value: &str) -> Option<Vec<CodePointFont>> {
    let (ranges, family) = value.split_once('=')?;
    ranges
        .split(',')
        .map(|range| {
            Some(CodePointFont {
                code_points: code_point_range(range)?,
                family: family.trim().to_owned(),
            })
        })
        .collect()
}

fn code_point_range(text: &str) -> Option<RangeInclusive<u32>> {
    let (start, end) = text.split_once('-').unwrap_or((text, text));
    let (start, end) = (code_point(start)?, code_point(end)?);
    (start <= end).then_some(start..=end)
}

fn code_point(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix("U+")?;
    let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
}

/// A comma list, as Ghostty reads it; a setting it cannot read costs only itself.
fn font_features(value: &str) -> Vec<(String, u32)> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .filter_map(font_feature)
        .collect()
}

/// `feat`, `+feat`, `feat on` and `feat=1` turn a feature on; `-feat`,
/// `feat off` and `feat=0` off; `feat=2` or `feat 2` set it. Quotes are allowed.
fn font_feature(item: &str) -> Option<(String, u32)> {
    let (is_off, rest) = match item.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, item.strip_prefix('+').unwrap_or(item)),
    };
    let rest = rest.trim_start();
    let (tag, after) = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let inner = &rest[1..];
            let end = inner.find(quote)?;
            (&inner[..end], &inner[end + 1..])
        }
        _ => {
            let end = rest
                .find(|it: char| it == '=' || it.is_whitespace())
                .unwrap_or(rest.len());
            (&rest[..end], &rest[end..])
        }
    };
    let after = after.trim();
    let after = after.strip_prefix('=').map_or(after, str::trim_start);
    let setting = match (is_off, after) {
        (true, "") => 0,
        (true, _) => return None,
        (false, "" | "on") => 1,
        (false, "off") => 0,
        (false, number) => number.parse().ok()?,
    };
    (tag.len() == 4 && tag.is_ascii()).then(|| (tag.to_owned(), setting))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(lines: &[(&str, &str)]) -> FontSettings {
        let mut read = FontSettings::default();
        for (key, value) in lines {
            let _ = read.apply(key, value);
        }
        read
    }

    #[test]
    fn each_style_has_families_and_a_face_of_its_own() {
        let read = settings(&[
            ("font-family", "Menlo"),
            ("font-family-italic", "Monaco"),
            ("font-family-italic", "Courier"),
            ("font-style", "Light"),
            ("font-style-bold", "false"),
            ("font-style-bold-italic", "Heavy"),
            ("font-style-bold-italic", "default"),
        ]);

        assert_eq!(read.families.of(false, true), &["Monaco", "Courier"]);
        assert!(read.families.of(true, false).is_empty());
        assert_eq!(
            read.styles,
            ByFace {
                regular: FaceStyle::Named("Light".to_owned()),
                bold: FaceStyle::Disabled,
                ..ByFace::default()
            }
        );
    }

    #[test]
    fn a_code_point_map_takes_single_characters_and_ranges_and_refuses_what_ghostty_does() {
        let read = settings(&[
            ("font-codepoint-map", "U+E000-U+F8FF, U+41 = Symbols"),
            ("font-codepoint-map", "U+50-U+40=Backwards"),
            ("font-codepoint-map", "U+50,=Trailing"),
            ("font-codepoint-map", "E000=Unmarked"),
            ("font-codepoint-map", "U+E000"),
        ]);

        let map: Vec<_> = read
            .code_point_fonts
            .iter()
            .map(|it| (it.code_points.clone(), it.family.as_str()))
            .collect();
        assert_eq!(
            map,
            [(0xE000..=0xF8FF, "Symbols"), (0x41..=0x41, "Symbols")]
        );
    }

    #[test]
    fn ligatures_break_under_the_cursor_unless_the_user_says_not_to() {
        assert!(settings(&[]).breaks_at_cursor);
        assert!(!settings(&[("font-shaping-break", "no-cursor")]).breaks_at_cursor);
        let reset = [
            ("font-shaping-break", "no-cursor"),
            ("font-shaping-break", ""),
        ];
        assert!(settings(&reset).breaks_at_cursor);
    }

    #[test]
    fn each_font_family_line_adds_a_fallback_and_an_empty_one_starts_over() {
        let read = settings(&[
            ("font-family", "Old Mono"),
            ("font-family", ""),
            ("font-family", "Fira Code"),
            ("font-family", "Symbols"),
        ]);
        assert_eq!(read.families.regular, ["Fira Code", "Symbols"]);
    }

    #[test]
    fn font_features_are_read_in_each_of_ghosttys_forms() {
        let read = settings(&[
            ("font-feature", "-calt"),
            ("font-feature", "ss01"),
            ("font-feature", "cv01=2"),
            ("font-feature", "toolong"),
        ]);
        assert_eq!(
            read.features,
            [
                ("calt".to_owned(), 0),
                ("ss01".to_owned(), 1),
                ("cv01".to_owned(), 2)
            ]
        );
    }

    #[test]
    fn a_comma_list_of_font_features_sets_each_as_ghostty_reads_it() {
        let read = settings(&[
            ("font-feature", "-calt, -liga, -dlig"),
            (
                "font-feature",
                "\"ss02\" on, 'zero' off, cv03 = 3, cv04 4, +ss05",
            ),
        ]);
        assert_eq!(
            read.features,
            [
                ("calt".to_owned(), 0),
                ("liga".to_owned(), 0),
                ("dlig".to_owned(), 0),
                ("ss02".to_owned(), 1),
                ("zero".to_owned(), 0),
                ("cv03".to_owned(), 3),
                ("cv04".to_owned(), 4),
                ("ss05".to_owned(), 1),
            ]
        );
    }
}
