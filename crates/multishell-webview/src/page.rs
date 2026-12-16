use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::html::for_browser::{self, PageImage};
use crate::inline_image::InlineImage;
use crate::style::PageStyle;
use crate::{html, markdown, xml_declaration};

/// Raw HTML can add none of its own, its `<meta>` being escaped. The schemes are those of
/// `page_address` and `RemoteImages::fetch`.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; \
    img-src multishell-file: multishell-remote: data:; font-src data:; \
    style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";

/// For a page outside the app, where no scheme is ours to answer.
const BROWSER_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; \
    img-src data:; font-src data:; \
    style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";

const MARKDOWN: &str = "markdown";
const SVG: &str = "svg";

/// Blocking: the parse and the code blocks' highlighting run here, so call it off the UI.
pub fn markdown_page(text: &str, style: &PageStyle) -> String {
    let body = html::for_page(&markdown::to_html(text));
    document(
        MARKDOWN,
        &body,
        style,
        &policy_meta(CONTENT_SECURITY_POLICY),
    )
}

/// As an image of its own text, which runs no script and fetches nothing it names.
pub fn svg_page(text: &str, style: &PageStyle) -> String {
    let policy = policy_meta(CONTENT_SECURITY_POLICY);
    document(SVG, &svg_body(text), style, &policy)
}

fn svg_body(text: &str) -> String {
    let encoded = STANDARD.encode(xml_declaration::naming_utf8(text).as_bytes());
    format!(r#"<img class="svg" src="data:image/svg+xml;base64,{encoded}" alt="">"#)
}

/// A page for a browser outside the app: one document that loads nothing else.
pub struct BrowserPage {
    kind: &'static str,
    body: String,
    /// From the worktree's root.
    path: String,
    style: PageStyle,
}

impl BrowserPage {
    /// Blocking, as `markdown_page` is.
    pub fn of_markdown(text: &str, path: String, style: PageStyle) -> Self {
        Self {
            kind: MARKDOWN,
            body: html::for_page(&markdown::to_html(text)),
            path,
            style,
        }
    }

    pub fn of_svg(text: &str, path: String, style: PageStyle) -> Self {
        Self {
            kind: SVG,
            body: svg_body(text),
            path,
            style,
        }
    }

    /// What to read for `html`, each once.
    pub fn images(&self) -> Vec<PageImage> {
        for_browser::images(&self.body, &self.path)
    }

    /// An image not in `images` shows its alt text. `worktree` is the folder links to its files
    /// open in, `None` on another host, where they are plain text. Blocking.
    pub fn html(
        &self,
        images: &HashMap<PageImage, InlineImage>,
        worktree: Option<&Path>,
    ) -> String {
        let body = for_browser::rewritten(&self.body, &self.path, images, worktree);
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        let head = format!(
            "{}<title>{}</title>\n",
            policy_meta(BROWSER_CONTENT_SECURITY_POLICY),
            html::escaped(name)
        );
        document(self.kind, &body, &self.style, &head)
    }
}

fn policy_meta(policy: &str) -> String {
    format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\">\n")
}

fn document(kind: &str, body: &str, style: &PageStyle, head: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n{head}\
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
    fn a_page_for_a_browser_carries_a_policy_naming_none_of_the_apps_schemes_and_its_files_name() {
        let path = "docs/<b>.md".to_owned();
        let page = BrowserPage::of_markdown("![Logo](https://h/a.png)", path, plain_style());

        let html = page.html(&HashMap::new(), None);

        let policy = "content=\"default-src 'none'; img-src data:; font-src data:; \
                      style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">";
        assert!(html.find(policy).unwrap() < html.find("<style>").unwrap());
        assert!(html.contains("<title>&lt;b&gt;.md</title>"));
        assert!(!html.contains("multishell-remote:") && !html.contains("multishell-file:"));
        assert_eq!(page.images().len(), 1);
    }

    #[test]
    fn an_svg_for_a_browser_is_an_image_on_a_page_so_none_of_its_scripts_run() {
        let svg = "<svg><script>alert(1)</script></svg>";
        let page = BrowserPage::of_svg(svg, "art/logo.svg".to_owned(), plain_style());

        let html = page.html(&HashMap::new(), None);

        assert_eq!(page.images(), []);
        assert!(html.contains("<body class=\"svg\">"));
        assert!(html.contains(&STANDARD.encode(svg)) && !html.contains("<script>"));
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
