use super::tags::Tag;
use crate::remote_images::REMOTE_IMAGE_PREFIX;

const WEB_PREFIX: &str = "https://";

/// `tag` with each `src`, `srcset` and `href` read as GitHub reads it.
pub(super) fn rewritten(tag: &Tag<'_>) -> String {
    tag.with_values(|name, value| {
        if name.eq_ignore_ascii_case("src") {
            of_image(value)
        } else if name.eq_ignore_ascii_case("srcset") {
            Some(of_candidates(value))
        } else if name.eq_ignore_ascii_case("href") {
            over_https(value)
        } else {
            None
        }
    })
}

/// One address for each candidate, before its width or density.
fn of_candidates(srcset: &str) -> String {
    let candidates: Vec<String> = srcset
        .split(',')
        .map(|candidate| of_image(candidate).unwrap_or_else(|| candidate.to_owned()))
        .collect();
    candidates.join(",")
}

/// A remote image's address named apart, `None` for any other as it stands.
fn of_image(written: &str) -> Option<String> {
    let overridden = over_https(written);
    let address = overridden.as_deref().unwrap_or(written);
    let (spaces, address) = leading_spaces(address);
    let (prefix, rest) = address.split_at_checked(WEB_PREFIX.len())?;
    prefix
        .eq_ignore_ascii_case(WEB_PREFIX)
        .then(|| format!("{spaces}{REMOTE_IMAGE_PREFIX}{rest}"))
}

/// A `//host/path` address, which GitHub reads as `https:`; on the page it would resolve against
/// the worktree's own scheme. `None` where the address names its scheme or no host.
fn over_https(written: &str) -> Option<String> {
    let (spaces, address) = leading_spaces(written);
    (address.starts_with("//") && !address.starts_with("///"))
        .then(|| format!("{spaces}https:{address}"))
}

fn leading_spaces(value: &str) -> (&str, &str) {
    value.split_at(value.len() - value.trim_ascii_start().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::for_page;

    #[test]
    fn only_an_address_naming_a_host_but_no_scheme_is_read_over_https() {
        assert_eq!(
            over_https("//cdn.example.com/a.png").as_deref(),
            Some("https://cdn.example.com/a.png")
        );
        assert_eq!(over_https(" //h/a").as_deref(), Some(" https://h/a"));
        for address in ["///etc/a.png", "https://example.com/a.png", "docs//a.png"] {
            assert_eq!(over_https(address), None, "{address}");
        }
    }

    #[test]
    fn only_an_https_image_is_named_apart() {
        for address in ["HTTPS://img.example.com/a.png", "//img.example.com/a.png"] {
            assert_eq!(
                of_image(address).as_deref(),
                Some("multishell-remote://img.example.com/a.png")
            );
        }
        for address in ["http://img.example.com/a.png", "docs/a.png", "", "café.png"] {
            assert_eq!(of_image(address), None, "{address}");
        }
    }

    #[test]
    fn raw_html_keeps_every_address_but_an_images_or_one_without_a_scheme() {
        let html = "<img alt=\"//x\" src=\"docs//a.png\"><a href=\"///etc\">e</a>\
                    <a data-href=\"//x\">d</a><a href=\"https://x.example/\">x</a>\
                    <img alt=\"https://x.example/a.png\" data-src=\"https://x\">";

        assert_eq!(for_page(html), html);
    }

    #[test]
    fn text_between_tags_is_left_as_written() {
        let html = "<pre>Load it with &lt;script src=\"//cdn.example.com/a.js\"&gt; or set \
                    href=//x.example or &lt;img src=\"https://x.example/a.png\"&gt;</pre>";

        assert_eq!(for_page(html), html);
    }

    #[test]
    fn an_address_or_comma_inside_an_images_query_is_left_as_written() {
        assert_eq!(
            for_page("<img src=\"https://x.example/a?u=https://y.example/b,//z.example\">"),
            "<img src=\"multishell-remote://x.example/a?u=https://y.example/b,//z.example\">"
        );
    }
}
