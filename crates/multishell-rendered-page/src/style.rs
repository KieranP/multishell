use multishell_highlight::Role;

use crate::drawn_page::SYSTEM_CODE_FAMILY;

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
    pub link: PageColor,
    pub text: PageColor,
}

/// A page's stylesheet: GitHub's Markdown layout in the theme's file colours and the file tab's
/// font, so a page reads as the tab around it does. Equal ones draw a page alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageStyle {
    css: String,
    is_dark: bool,
}

impl PageStyle {
    /// `code_family` is `None` for the system's own code font.
    pub fn new(
        is_dark: bool,
        colors: PageColors,
        role_color: impl Fn(Role) -> PageColor,
        code_family: Option<&str>,
        code_size: f32,
    ) -> Self {
        Self {
            css: css(&colors, role_color, code_family, code_size),
            is_dark,
        }
    }

    pub(crate) fn css(&self) -> &str {
        &self.css
    }

    pub fn is_dark(&self) -> bool {
        self.is_dark
    }
}

const COLOURED_ROLES: [Role; 11] = [
    Role::Added,
    Role::Attribute,
    Role::Changed,
    Role::Comment,
    Role::Function,
    Role::Keyword,
    Role::Number,
    Role::Punctuation,
    Role::Removed,
    Role::String,
    Role::Type,
];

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

/// Blitz finds a font for a letter the page's own lacks by its script, and an arrow or a symbol
/// has none.
const SYMBOL_FAMILIES: &str =
    "\"Apple Symbols\", \"Noto Sans Symbols\", \"Noto Sans Symbols 2\", \"DejaVu Sans\"";

/// What browsers do with an `align` attribute and Blitz does not: it ignores an image's, matches
/// the rest in lower case alone and centres a centred table's text in place of the table.
const ALIGN_RULES: &str = "\
:is(div, h1, h2, h3, h4, h5, h6, p, td, th, tr)[align=center i] { text-align: -moz-center; }
:is(div, h1, h2, h3, h4, h5, h6, p, td, th, tr)[align=justify i] { text-align: justify; }
:is(div, h1, h2, h3, h4, h5, h6, p, td, th, tr)[align=left i] { text-align: -moz-left; }
:is(div, h1, h2, h3, h4, h5, h6, p, td, th, tr)[align=right i] { text-align: -moz-right; }
:is(img, table)[align=left i] { float: left; }
:is(img, table)[align=right i] { float: right; }
img:is([align=center i], [align=middle i]) { vertical-align: middle; }
img[align=top i] { vertical-align: top; }
table[align] { text-align: inherit; }
table[align=center i] { margin-left: auto; margin-right: auto; }
";

/// A pixel short of GitHub's each way, as Blitz lays a cell out inside its own border beside
/// the one it shares.
const CELL_PADDING: &str = "5px 12px";

fn css(
    colors: &PageColors,
    role_color: impl Fn(Role) -> PageColor,
    code_family: Option<&str>,
    code_size: f32,
) -> String {
    let background = hex(colors.background);
    let code_background = hex(colors.code_background);
    let divider = hex(colors.divider);
    let faint_text = hex(colors.faint_text);
    let link = hex(colors.link);
    let text = hex(colors.text);
    let code_family =
        code_family.map_or_else(String::new, |family| format!("{}, ", quoted(family)));
    let prose_size = code_size + PROSE_OVER_CODE;
    let role_rules: String = COLOURED_ROLES
        .into_iter()
        .filter_map(|role| Some((role_class(role)?, hex(role_color(role)))))
        .map(|(class, color)| format!(".{class} {{ color: {color}; }}\n"))
        .collect();
    format!(
        "\
html {{ background: {background}; }}
body {{
  margin: 0; color: {text};
  font: {prose_size}px/1.6 system-ui, {SYMBOL_FAMILIES}, sans-serif;
}}
article {{ max-width: 980px; margin: 0 auto; padding: 24px 32px 48px; box-sizing: border-box; }}
article > :first-child {{ margin-top: 0; }}
a {{ color: {link}; text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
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
li.task-list-item {{ list-style: none; }}
li > input[type=checkbox] {{ margin: 0 0.3em 0.25em -1.4em; vertical-align: middle; box-sizing: border-box; }}
code, pre {{ font-family: {code_family}\"{SYSTEM_CODE_FAMILY}\", monospace, {SYMBOL_FAMILIES}; font-size: {code_size}px; }}
kbd, samp, tt {{ font-family: {code_family}\"{SYSTEM_CODE_FAMILY}\", monospace; }}
code {{ background: {code_background}; }}
:not(pre) > code::before, :not(pre) > code::after {{
  content: \"\\a0\"; letter-spacing: -0.2em; background: {code_background};
}}
pre.code {{
  padding: 16px; border-radius: 6px; overflow: auto; line-height: 1.45;
  background: {code_background};
}}
pre code {{ background: none; }}
blockquote {{
  margin-left: 0; padding: 0 1em; color: {faint_text};
  border-left: 0.25em solid {divider};
}}
table {{ max-width: 100%; border-collapse: collapse; }}
th, td {{ padding: {CELL_PADDING}; border: 1px solid {divider}; }}
th {{ font-weight: 600; background: {code_background}; }}
img {{ max-width: 100%; }}
hr {{ height: 0.25em; margin: 24px 0; border: 0; background: {divider}; }}
body.svg article {{ max-width: none; height: 100vh; text-align: center; }}
body.svg img {{ max-height: 100%; vertical-align: top; }}
{ALIGN_RULES}{role_rules}"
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
pub(crate) fn plain_style(is_dark: bool) -> PageStyle {
    tests::style(is_dark, None)
}

#[cfg(test)]
pub(crate) fn style_with_code_family(family: &str) -> PageStyle {
    tests::style(true, Some(family))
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

    pub(super) fn style(is_dark: bool, code_family: Option<&str>) -> PageStyle {
        let colors = PageColors {
            background: gray(1),
            code_background: PageColor {
                alpha: 0x80,
                ..gray(2)
            },
            divider: gray(3),
            faint_text: gray(4),
            link: gray(5),
            text: gray(6),
        };
        let role_color = |role| match role {
            Role::Keyword => gray(0xaa),
            _ => gray(7),
        };
        PageStyle::new(is_dark, colors, role_color, code_family, 12.5)
    }

    #[test]
    fn the_page_is_drawn_in_the_themes_colours_alpha_kept() {
        let style = style(true, None);

        for expected in [
            "html { background: #010101ff; }",
            "background: #02020280;",
            "border-left: 0.25em solid #030303ff;",
            "a { color: #050505ff;",
            "margin: 0; color: #060606ff;",
            ".hl-keyword { color: #aaaaaaff; }",
            ".hl-type { color: #070707ff; }",
        ] {
            assert!(style.css().contains(expected), "{expected}");
        }
        assert!(!style.css().contains("hl-plain"));
    }

    #[test]
    fn code_takes_the_file_font_and_prose_is_a_little_larger() {
        let own = style(true, Some("JetBrains Mono"));
        let system = style(true, None);

        assert!(
            own.css().contains(
                "font-family: \"JetBrains Mono\", \"Multishell System Code\", monospace, "
            )
        );
        assert!(own.css().contains("font: 14.5px/1.6 "));
        assert!(
            system
                .css()
                .contains("font-family: \"Multishell System Code\", monospace, ")
        );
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
        for role in COLOURED_ROLES {
            let class = role_class(role).unwrap();
            assert!(plain_style(true).css().contains(&format!(".{class} {{")));
        }
        assert_eq!(role_class(Role::Plain), None);
    }
}
