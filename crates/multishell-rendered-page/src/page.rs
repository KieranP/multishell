use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::style::PageStyle;
use crate::{html, markdown, xml_declaration};

/// Raw HTML can add none of its own, its `<meta>` being escaped. The schemes are those of
/// `page_address` and `RemoteImages::fetch`.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; \
    img-src multishell-file: multishell-remote: data:; font-src data:; \
    style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";

/// Blocking: the parse and the code blocks' highlighting run here, so call it off the UI.
pub fn markdown_page(text: &str, style: &PageStyle) -> String {
    let body = html::for_page(&markdown::to_html(text));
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
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{CONTENT_SECURITY_POLICY}\">\n\
         <meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n\
         <style>{}{}</style>\n\
         </head><body class=\"{kind}\"><article>\n{body}\n</article></body></html>\n",
        style.font_faces(),
        style.css()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::plain_style;

    #[test]
    fn a_markdown_page_carries_the_style_ahead_of_its_body() {
        let page = markdown_page("# Title", &plain_style());

        let style = page.find(plain_style().css()).unwrap();
        let body = page.find("<body class=\"markdown\"><article>").unwrap();
        assert!(style < body);
        assert!(page.contains("<h1 id=\"title\">Title</h1>"));
    }

    #[test]
    fn a_page_may_load_images_alone_and_its_text_cannot_say_otherwise() {
        let page = markdown_page(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src *\">\n",
            &plain_style(),
        );

        let policy = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
                      img-src multishell-file: multishell-remote: data:; font-src data:; \
                      style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">";
        assert!(page.find(policy).unwrap() < page.find("<style>").unwrap());
        assert_eq!(
            page.matches("<meta http-equiv=\"Content-Security").count(),
            1
        );
    }

    #[test]
    fn an_svg_is_drawn_as_an_image_from_its_own_text() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

        let page = svg_page(svg, &plain_style());

        let encoded = STANDARD.encode(svg);
        assert!(page.contains(&format!(
            r#"<img class="svg" src="data:image/svg+xml;base64,{encoded}""#
        )));
        assert!(!page.contains("<script>"));
        assert!(page.contains("<body class=\"svg\">"));
    }
}
