use std::collections::HashMap;
use std::path::Path;

use crate::html::for_browser;
use crate::inline_image::InlineImage;
use crate::page_address::WORKTREE_SCHEME;
use crate::page_image::{PageImage, TypedImage};
use crate::page_kind::PageKind;
use crate::remote_images::REMOTE_IMAGE_SCHEME;
use crate::style::PageStyle;
use crate::{html, markdown, xml_declaration};

/// The page the app's own view draws. Blocking: a Markdown file is parsed and its code blocks
/// highlighted here, so call it off the UI.
pub fn window_page(kind: PageKind, text: &str, style: &PageStyle) -> String {
    document(kind, &body(kind, text), style, &window_policy())
}

fn body(kind: PageKind, text: &str) -> String {
    match kind {
        PageKind::Markdown => html::for_page(&markdown::to_html(text)),
        PageKind::Svg => svg_body(text),
    }
}

/// As an image of its own text, which runs no script and fetches nothing it names.
fn svg_body(text: &str) -> String {
    let image = TypedImage::svg(xml_declaration::naming_utf8(text).as_bytes().to_vec());
    let address = InlineImage::of(&image);
    format!(r#"<img class="svg" src="{}" alt="">"#, address.address())
}

/// A page for a browser outside the app: one document that loads nothing else.
pub struct BrowserPage {
    kind: PageKind,
    body: String,
    /// From the worktree's root.
    path: String,
    style: PageStyle,
}

impl BrowserPage {
    /// Blocking, as `window_page` is.
    pub fn new(kind: PageKind, text: &str, path: String, style: PageStyle) -> Self {
        Self {
            kind,
            body: body(kind, text),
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
            content_policy("data:"),
            html::escaped(name)
        );
        document(self.kind, &body, &self.style, &head)
    }
}

/// With the schemes the app's own view answers, which no browser does.
fn window_policy() -> String {
    content_policy(&format!("{WORKTREE_SCHEME}: {REMOTE_IMAGE_SCHEME}: data:"))
}

/// Raw HTML can add none of its own, its `<meta>` being escaped.
fn content_policy(image_sources: &str) -> String {
    format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         img-src {image_sources}; font-src data:; \
         style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">\n"
    )
}

fn document(kind: PageKind, body: &str, style: &PageStyle, head: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n{head}\
         <meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n\
         <style>{}{}</style>\n\
         </head><body class=\"{}\"><article>\n{body}\n</article></body></html>\n",
        style.font_faces(),
        style.css(),
        kind.class()
    )
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    use super::*;
    use crate::style::plain_style;

    #[test]
    fn a_markdown_page_carries_the_style_ahead_of_its_body() {
        let page = window_page(PageKind::Markdown, "# Title", &plain_style());

        let style = page.find(plain_style().css()).unwrap();
        let body = page.find("<body class=\"markdown\"><article>").unwrap();
        assert!(style < body);
        assert!(page.contains("<h1 id=\"title\">Title</h1>"));
    }

    #[test]
    fn a_page_may_load_images_alone_and_its_text_cannot_say_otherwise() {
        let page = window_page(
            PageKind::Markdown,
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
        let page = BrowserPage::new(
            PageKind::Markdown,
            "![Logo](https://h/a.png)",
            path,
            plain_style(),
        );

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
        let page = BrowserPage::new(PageKind::Svg, svg, "art/logo.svg".to_owned(), plain_style());

        let html = page.html(&HashMap::new(), None);

        assert_eq!(page.images(), []);
        assert!(html.contains("<body class=\"svg\">"));
        assert!(html.contains(&STANDARD.encode(svg)) && !html.contains("<script>"));
    }

    #[test]
    fn an_svg_is_drawn_as_an_image_from_its_own_text() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

        let page = window_page(PageKind::Svg, svg, &plain_style());

        let encoded = STANDARD.encode(svg);
        assert!(page.contains(&format!(
            r#"<img class="svg" src="data:image/svg+xml;base64,{encoded}""#
        )));
        assert!(!page.contains("<script>"));
        assert!(page.contains("<body class=\"svg\">"));
    }
}
