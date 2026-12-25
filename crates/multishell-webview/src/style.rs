use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use multishell_highlight::Role;

/// Prose a little larger than code, as GitHub sets its 16 pt text over 13.6 pt code.
const PROSE_OVER_CODE: f32 = 2.0;

/// A colour as the page's stylesheet writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// 255 is opaque.
    pub alpha: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageColors {
    pub background: PageColor,
    pub code_background: PageColor,
    pub divider: PageColor,
    pub faint_text: PageColor,
    pub find_match: PageColor,
    pub link: PageColor,
    pub selection_background: PageColor,
    pub text: PageColor,
}

/// One face of a code font no page can find by its name, as the app's bundled one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeFace {
    pub is_bold: bool,
    pub is_italic: bool,
    pub truetype: &'static [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeFamily<'a> {
    /// The system's own code font, which goes by no name in a stylesheet.
    System,
    /// Installed on the machine under this name.
    Installed(&'a str),
    /// In the page, under this name.
    Bundled(&'a str, &'static [CodeFace]),
}

impl<'a> CodeFamily<'a> {
    fn name(self) -> Option<&'a str> {
        match self {
            Self::System => None,
            Self::Installed(name) | Self::Bundled(name, _) => Some(name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeFont<'a> {
    pub family: CodeFamily<'a>,
    /// Whether `=>` and the like are drawn as one sign, where the font has it.
    pub joins_signs: bool,
    pub size: f32,
}

/// A page's stylesheet: GitHub's Markdown layout in the theme's file colours and the file tab's
/// font, so a page reads as the tab around it does. Equal ones draw a page alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageStyle {
    css: String,
    /// The family the faces go by, with them.
    faces: Option<(String, &'static [CodeFace])>,
}

impl PageStyle {
    pub fn new(
        colors: PageColors,
        role_color: impl Fn(Role) -> PageColor,
        code_font: CodeFont<'_>,
    ) -> Self {
        Self {
            css: css(&colors, role_color, code_font),
            faces: match code_font.family {
                CodeFamily::Bundled(name, faces) => Some((name.to_owned(), faces)),
                CodeFamily::System | CodeFamily::Installed(_) => None,
            },
        }
    }

    pub(crate) fn css(&self) -> &str {
        &self.css
    }

    /// The faces' own rules. Apart from `css`, as they are over a megabyte to encode.
    pub(crate) fn font_faces(&self) -> String {
        let Some((family, faces)) = &self.faces else {
            return String::new();
        };
        let family = quoted(family);
        faces
            .iter()
            .map(|face| {
                let weight = if face.is_bold { "bold" } else { "normal" };
                let style = if face.is_italic { "italic" } else { "normal" };
                let encoded = STANDARD.encode(face.truetype);
                format!(
                    "@font-face {{ font-family: {family}; font-weight: {weight}; \
                     font-style: {style}; \
                     src: url(data:font/ttf;base64,{encoded}) format(\"truetype\"); }}\n"
                )
            })
            .collect()
    }
}

/// The class a code block's run carries, `None` where it keeps the page's text colour. Short, as
/// one is written for every run of a large page.
pub(crate) fn role_class(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Added => "hl-added",
        Role::Attribute => "hl-attribute",
        Role::Changed => "hl-changed",
        Role::Comment => "hl-comment",
        Role::Function => "hl-function",
        Role::Keyword => "hl-keyword",
        Role::Number => "hl-number",
        Role::Plain => return None,
        Role::Punctuation => "hl-punctuation",
        Role::Removed => "hl-removed",
        Role::String => "hl-string",
        Role::Type => "hl-type",
    })
}

fn css(
    colors: &PageColors,
    role_color: impl Fn(Role) -> PageColor,
    code_font: CodeFont<'_>,
) -> String {
    let background = hex(colors.background);
    let code_background = hex(colors.code_background);
    let divider = hex(colors.divider);
    let faint_text = hex(colors.faint_text);
    let find_match = hex(colors.find_match);
    let link = hex(colors.link);
    let selection_background = hex(colors.selection_background);
    let text = hex(colors.text);
    let code_family = code_font.family.name();
    let code_family =
        code_family.map_or_else(String::new, |family| format!("{}, ", quoted(family)));
    let code_size = code_font.size;
    let code_ligatures = if code_font.joins_signs {
        ""
    } else {
        " font-variant-ligatures: none;"
    };
    let prose_size = code_size + PROSE_OVER_CODE;
    let role_rules: String = Role::ALL
        .iter()
        .copied()
        .filter_map(|role| Some((role_class(role)?, hex(role_color(role)))))
        .map(|(class, color)| format!(".{class} {{ color: {color}; }}\n"))
        .collect();
    format!(
        "\
html {{ background: {background}; }}
body {{
  margin: 0; color: {text};
  font: {prose_size}px/1.6 -apple-system, system-ui, sans-serif;
}}
article {{ max-width: 980px; margin: 0 auto; padding: 24px 32px 48px; box-sizing: border-box; }}
article > :first-child {{ margin-top: 0; }}
a[href] {{ color: {link}; text-decoration: none; }}
a[href]:hover {{ text-decoration: underline; }}
h1, h2, h3, h4, h5, h6 {{ margin: 24px 0 16px; font-weight: 600; line-height: 1.25; }}
h1, h2 {{ padding-bottom: 0.3em; border-bottom: 1px solid {divider}; }}
h1 {{ font-size: 2em; }}
h2 {{ font-size: 1.5em; }}
h3 {{ font-size: 1.25em; }}
h4 {{ font-size: 1em; }}
h5 {{ font-size: 0.875em; }}
h6 {{ font-size: 0.85em; color: {faint_text}; }}
p, ul, ol, blockquote, table, pre, details {{ margin: 0 0 16px; }}
ul, ol {{ padding-left: 2em; }}
li + li {{ margin-top: 0.25em; }}
li:has(> input[type=checkbox]) {{ list-style: none; }}
li > input[type=checkbox] {{ margin: 0 0.3em 0.25em -1.4em; vertical-align: middle; }}
code, pre {{
  font-family: {code_family}ui-monospace, monospace; font-size: {code_size}px;{code_ligatures}
}}
code {{ padding: 0.2em 0.4em; border-radius: 6px; background: {code_background}; }}
pre.code {{
  padding: 16px; border-radius: 6px; overflow: auto; line-height: 1.45;
  background: {code_background};
}}
pre code {{ padding: 0; background: none; }}
blockquote {{
  margin-left: 0; padding: 0 1em; color: {faint_text};
  border-left: 0.25em solid {divider};
}}
.markdown-alert {{ margin: 0 0 16px; padding: 0 1em; border-left: 0.25em solid {link}; }}
.markdown-alert-title {{ color: {link}; font-weight: 600; }}
.markdown-alert > :last-child {{ margin-bottom: 0; }}
table {{
  display: block; width: max-content; max-width: 100%; overflow: auto;
  border-collapse: collapse;
}}
th, td {{ padding: 6px 13px; border: 1px solid {divider}; }}
th {{ font-weight: 600; background: {code_background}; }}
img {{ max-width: 100%; }}
hr {{ height: 0.25em; margin: 24px 0; border: 0; background: {divider}; }}
body.svg article {{ max-width: none; height: 100vh; text-align: center; }}
body.svg img {{ max-height: 100%; vertical-align: top; }}
::selection {{ background: {selection_background}; }}
::highlight(multishell-find) {{ background-color: {find_match}; }}
::highlight(multishell-find-selected) {{ background-color: {selection_background}; }}
{role_rules}"
    )
}

fn hex(color: PageColor) -> String {
    let PageColor {
        red,
        green,
        blue,
        alpha,
    } = color;
    format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
}

/// `family` as a CSS string. A `<` is escaped too, as a `</style>` in it would end the sheet.
fn quoted(family: &str) -> String {
    let escaped: String = family
        .chars()
        .map(|character| match character {
            '"' | '<' | '\\' => format!("\\{:x} ", u32::from(character)),
            _ if character.is_control() => format!("\\{:x} ", u32::from(character)),
            _ => character.to_string(),
        })
        .collect();
    format!("\"{escaped}\"")
}

#[cfg(test)]
pub(crate) fn plain_style() -> PageStyle {
    tests::style(CodeFamily::System)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn gray(level: u8) -> PageColor {
        PageColor {
            red: level,
            green: level,
            blue: level,
            alpha: 255,
        }
    }

    pub(super) fn style(code_family: CodeFamily<'_>) -> PageStyle {
        style_joining_signs(code_family, true)
    }

    fn style_joining_signs(family: CodeFamily<'_>, joins_signs: bool) -> PageStyle {
        let colors = PageColors {
            background: gray(1),
            code_background: PageColor {
                alpha: 0x80,
                ..gray(2)
            },
            divider: gray(3),
            faint_text: gray(4),
            find_match: gray(8),
            link: gray(5),
            selection_background: gray(9),
            text: gray(6),
        };
        let role_color = |role| match role {
            Role::Keyword => gray(0xaa),
            _ => gray(7),
        };
        let code_font = CodeFont {
            family,
            joins_signs,
            size: 12.5,
        };
        PageStyle::new(colors, role_color, code_font)
    }

    #[test]
    fn the_page_is_drawn_in_the_themes_colours_alpha_kept() {
        let style = style(CodeFamily::System);

        for expected in [
            "html { background: #010101ff; }",
            "background: #02020280;",
            "border-left: 0.25em solid #030303ff;",
            "a[href] { color: #050505ff;",
            "margin: 0; color: #060606ff;",
            ".hl-keyword { color: #aaaaaaff; }",
            ".hl-type { color: #070707ff; }",
            "border-left: 0.25em solid #050505ff;",
            ".markdown-alert-title { color: #050505ff;",
            "::selection { background: #090909ff; }",
            "::highlight(multishell-find) { background-color: #080808ff; }",
        ] {
            assert!(style.css().contains(expected), "{expected}");
        }
        assert!(!style.css().contains("hl-plain"));
    }

    #[test]
    fn code_takes_the_file_font_and_prose_is_a_little_larger() {
        let own = style(CodeFamily::Installed("JetBrains Mono"));
        let system = style(CodeFamily::System);

        let own_family = "font-family: \"JetBrains Mono\", ui-monospace, monospace; ";
        assert!(own.css().contains(own_family));
        assert!(own.css().contains("font: 14.5px/1.6 "));
        let system_family = "font-family: ui-monospace, monospace; ";
        assert!(system.css().contains(system_family));
    }

    #[test]
    fn code_joins_no_signs_where_its_font_is_told_not_to() {
        let apart = "font-variant-ligatures: none;";
        assert!(
            style_joining_signs(CodeFamily::System, false)
                .css()
                .contains(apart)
        );
        assert!(
            !style_joining_signs(CodeFamily::System, true)
                .css()
                .contains(apart)
        );
    }

    #[test]
    fn a_font_no_page_can_find_is_in_it_under_the_name_code_is_drawn_in() {
        const FACES: [CodeFace; 2] = [
            CodeFace {
                is_bold: false,
                is_italic: false,
                truetype: b"one",
            },
            CodeFace {
                is_bold: true,
                is_italic: true,
                truetype: b"two",
            },
        ];
        assert_eq!(
            style(CodeFamily::Bundled("Own Mono", &FACES)).font_faces(),
            "@font-face { font-family: \"Own Mono\"; font-weight: normal; font-style: normal; \
             src: url(data:font/ttf;base64,b25l) format(\"truetype\"); }\n\
             @font-face { font-family: \"Own Mono\"; font-weight: bold; font-style: italic; \
             src: url(data:font/ttf;base64,dHdv) format(\"truetype\"); }\n"
        );
        assert_eq!(style(CodeFamily::Installed("Own Mono")).font_faces(), "");
    }

    #[test]
    fn a_font_familys_name_cannot_end_its_string_or_the_stylesheet() {
        assert_eq!(
            quoted("a\"b\\c</style>\n"),
            "\"a\\22 b\\5c c\\3c /style>\\a \""
        );
    }

    #[test]
    fn every_role_a_code_block_is_coloured_by_has_a_rule() {
        for class in Role::ALL.iter().copied().filter_map(role_class) {
            assert!(plain_style().css().contains(&format!(".{class} {{")));
        }
        assert_eq!(role_class(Role::Plain), None);
    }
}
