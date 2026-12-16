mod addresses;
mod sources;
mod tag_filter;
mod tags;

use sources::{Candidate, OpenPicture};
use tags::{Markup, Tag};

/// A rendered body made ready to lay out: the tags GitHub filters escaped, each `<picture>` and
/// `srcset` settled on one image, and every address read as GitHub reads it.
pub(crate) fn for_page(body: &str, is_dark: bool) -> String {
    let body = tag_filter::escaping_filtered(body);
    let mut html = String::with_capacity(body.len());
    let mut picture: Option<OpenPicture> = None;
    for markup in tags::split(&body) {
        match markup {
            Markup::Text(text) => html.push_str(text),
            Markup::ClosingTag { text, name } => {
                if name.eq_ignore_ascii_case("picture") {
                    picture = None;
                }
                html.push_str(text);
            }
            Markup::OpeningTag(tag) if tag.is_named("picture") => {
                picture = Some(OpenPicture::default());
                html.push_str(tag.text);
            }
            Markup::OpeningTag(tag) if tag.is_named("source") => match &mut picture {
                Some(picture) => picture.offer(&tag, is_dark),
                None => html.push_str(&addresses::rewritten(&tag)),
            },
            Markup::OpeningTag(tag) if tag.is_named("img") => {
                let offered = picture.take().and_then(|picture| picture.candidates);
                html.push_str(&image(&tag, offered));
            }
            Markup::OpeningTag(tag) => html.push_str(&addresses::rewritten(&tag)),
        }
    }
    html
}

/// The image drawn from `offered`, its picture's candidates, else from its own `srcset`.
fn image(tag: &Tag<'_>, offered: Option<Vec<Candidate<'_>>>) -> String {
    let candidates = offered.unwrap_or_else(|| sources::own_candidates(tag));
    let is_sized = ["height", "width"]
        .iter()
        .any(|name| tag.value(name).is_some());
    let Some(chosen) = sources::best(&candidates, is_sized) else {
        return addresses::rewritten(tag);
    };
    let source = addresses::of_image(chosen).unwrap_or_else(|| chosen.to_owned());
    let mut html = format!("<img src=\"{}\"", source.replace('"', "&quot;"));
    for attribute in &tag.attributes {
        if !["sizes", "src", "srcset"]
            .iter()
            .any(|name| attribute.name.eq_ignore_ascii_case(name))
        {
            html.push(' ');
            html.push_str(&tag.text[attribute.written.clone()]);
        }
    }
    html + ">"
}

/// Safe as element text and as a quoted attribute's value.
pub(crate) fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::to_html;

    fn page(markdown: &str) -> String {
        for_page(&to_html(markdown), true)
    }

    #[test]
    fn raw_html_is_kept_but_the_tags_github_filters_are_escaped() {
        let html = page(
            "<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>\n\n\
             <script>alert(1)</script>\n",
        );

        assert!(html.contains("<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script>"));
    }

    #[test]
    fn link_meta_and_base_tags_are_escaped_as_githubs_sanitizer_drops_them() {
        let html = page(
            "<link rel=\"preconnect\" href=\"https://tracker.example\">\n\n\
             Text <meta http-equiv=\"refresh\" content=\"0; url=https://x.example\"> \
             and <BASE href=\"/\">\n",
        );

        for tag in ["<link", "<meta", "<BASE"] {
            assert!(!html.contains(tag), "{tag} in {html}");
        }
        assert!(html.contains("&lt;link rel=\"preconnect\""));
    }

    #[test]
    fn a_remote_image_is_named_apart_and_a_local_one_resolves_in_the_worktree() {
        let html = page(
            "[![Build status](https://ci.example.com/badge.svg)](https://ci.example.com) \
             ![Diagram](docs/flow.png)\n\n\
             <img src='https://a.example/light.png'>\n",
        );

        for expected in [
            "<a href=\"https://ci.example.com\">\
             <img src=\"multishell-remote://ci.example.com/badge.svg\" alt=\"Build status\" /></a>",
            "<img src=\"docs/flow.png\" alt=\"Diagram\" />",
            "<img src='multishell-remote://a.example/light.png'>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
    }

    #[test]
    fn an_address_without_a_scheme_but_a_host_is_read_over_https_as_on_github() {
        let html = page(
            "![Logo](//cdn.example.com/logo.png) [docs](//example.com/docs)\n\
             <img src=\"//cdn.example.com/badge.svg\"> <a HREF='//example.com/b'>b</a>\n\n\
             <p align=\"center\"><img width=\"80\" src = //cdn.example.com/c.png></p>\n",
        );

        for expected in [
            "<img src=\"multishell-remote://cdn.example.com/logo.png\" alt=\"Logo\" />",
            "<a href=\"https://example.com/docs\">docs</a>",
            "<img src=\"multishell-remote://cdn.example.com/badge.svg\">",
            "<a HREF='https://example.com/b'>b</a>",
            "<img width=\"80\" src = multishell-remote://cdn.example.com/c.png>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
        assert!(!html.contains("\"//"));
    }

    const PICTURE: &str = "<picture>\
        <source media=\"(prefers-color-scheme: dark)\" srcset=\"https://h/dark.png\">\
        <source media=\"(prefers-color-scheme: light)\" srcset='light.png 1x, light@2x.png 2x'>\
        <img alt=\"Logo\" src=\"plain.png\"></picture>";

    #[test]
    fn a_picture_draws_its_first_source_for_the_themes_appearance() {
        assert_eq!(
            for_page(PICTURE, true),
            "<picture><img src=\"multishell-remote://h/dark.png\" alt=\"Logo\"></picture>"
        );
        assert_eq!(
            for_page(PICTURE, false),
            "<picture><img src=\"light.png\" alt=\"Logo\"></picture>"
        );
    }

    #[test]
    fn a_picture_whose_sources_do_not_apply_draws_its_own_image() {
        let html = "<picture><source type=\"image/avif\" srcset=\"a.avif\">\
                    <source media=\"(min-width: 600px)\" srcset=\"wide.png\">\
                    <source media=\"print\" srcset=\"\"><img src=\"a.png\"></picture>";

        assert_eq!(
            for_page(html, true),
            "<picture><img src=\"a.png\"></picture>"
        );
    }

    #[test]
    fn a_closed_pictures_source_is_not_taken_by_a_later_image() {
        let html = "<picture><source srcset=\"a.png\"></picture><img src=\"b.png\">";

        assert_eq!(
            for_page(html, true),
            "<picture></picture><img src=\"b.png\">"
        );
    }

    #[test]
    fn a_picture_written_among_markdown_is_settled_across_its_lines() {
        let html =
            page("A <picture>\n<source srcset=\"a.png\">\n<img src=\"b.png\">\n</picture> z");

        assert_eq!(
            html,
            "<p>A <picture>  <img src=\"a.png\"> </picture> z</p>\n"
        );
    }

    #[test]
    fn an_image_of_a_written_size_takes_its_sharpest_candidate_and_another_its_natural_one() {
        let sized = r#"<img srcset="a.png, a@2x.png 2x" src="a.png" width="80">"#;
        let natural = r#"<img srcset="a@2x.png 2x" src="a.png">"#;

        assert_eq!(for_page(sized, true), r#"<img src="a@2x.png" width="80">"#);
        assert_eq!(for_page(natural, true), r#"<img src="a.png">"#);
    }

    #[test]
    fn a_quote_inside_a_candidate_does_not_end_the_source_written_for_it() {
        assert_eq!(
            for_page(r#"<img srcset='a"onload=".png'>"#, true),
            r#"<img src="a&quot;onload=&quot;.png">"#
        );
    }
}
