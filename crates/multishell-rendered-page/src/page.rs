use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::style::PageStyle;
use crate::{html, markdown, xml_declaration};

/// Blocking: the parse and the code blocks' highlighting run here, so call it off the UI.
pub fn markdown_page(text: &str, style: &PageStyle) -> String {
    let body = html::for_page(&markdown::to_html(text), style.is_dark());
    document("markdown", &body, style)
}

/// As an image of its own text, which runs no script and fetches nothing it names.
pub fn svg_page(text: &str, style: &PageStyle) -> String {
    let encoded = STANDARD.encode(xml_declaration::naming_utf8(text).as_bytes());
    let body = format!(r#"<img class="svg" src="data:image/svg+xml;base64,{encoded}" alt="">"#);
    document("svg", &body, style)
}

fn document(kind: &str, body: &str, style: &PageStyle) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n<style>{}</style>\n\
         </head><body class=\"{kind}\"><article>\n{body}\n</article></body></html>\n",
        style.css()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::plain_style;

    #[test]
    fn a_markdown_page_carries_the_style_ahead_of_its_body() {
        let page = markdown_page("# Title", &plain_style(true));

        let style = page.find(plain_style(true).css()).unwrap();
        let body = page.find("<body class=\"markdown\"><article>").unwrap();
        assert!(style < body);
        assert!(page.contains("<h1 id=\"title\">Title</h1>"));
    }

    #[test]
    fn a_markdown_page_draws_the_picture_for_the_themes_appearance() {
        let text = "<picture>\n<source media=\"(prefers-color-scheme: dark)\" srcset=\"dark.png\">\n\
                    <img src=\"light.png\">\n</picture>";

        assert!(markdown_page(text, &plain_style(true)).contains("<img src=\"dark.png\">"));
        assert!(markdown_page(text, &plain_style(false)).contains("<img src=\"light.png\">"));
    }

    #[test]
    fn an_svg_is_drawn_as_an_image_from_its_own_text() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

        let page = svg_page(svg, &plain_style(true));

        let encoded = STANDARD.encode(svg);
        assert!(page.contains(&format!(
            r#"<img class="svg" src="data:image/svg+xml;base64,{encoded}""#
        )));
        assert!(!page.contains("<script>"));
        assert!(page.contains("<body class=\"svg\">"));
    }
}
