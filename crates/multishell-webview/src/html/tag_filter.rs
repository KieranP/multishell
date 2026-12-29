use crate::replaced_ranges::with_replacements;

/// GitHub's tag filter, then the tags its sanitizer drops, which name files to load or send
/// the page elsewhere.
const FILTERED: [&str; 12] = [
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "base",
    "link",
    "meta",
];

pub(super) fn escaping_filtered(html: &str) -> String {
    let escaped_brackets = html.match_indices('<').filter_map(|(start, _)| {
        let after_bracket = html.get(start + 1..)?;
        starts_filtered_tag(after_bracket).then_some((start..start + 1, "&lt;"))
    });
    with_replacements(html, escaped_brackets)
}

fn starts_filtered_tag(after_bracket: &str) -> bool {
    let tag = after_bracket.strip_prefix('/').unwrap_or(after_bracket);
    let name_end = tag
        .find(|character: char| !character.is_ascii_alphabetic())
        .unwrap_or(tag.len());
    let (name, rest) = tag.split_at(name_end);
    let ends_name = rest
        .chars()
        .next()
        .is_none_or(|next| next.is_ascii_whitespace() || matches!(next, '/' | '>'));
    ends_name
        && FILTERED
            .iter()
            .any(|filtered| filtered.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filtered_tag_is_escaped_opening_and_closing_in_any_case() {
        for name in FILTERED {
            let upper = name.to_uppercase();
            assert_eq!(
                escaping_filtered(&format!("<{name} a=1></{upper}><{name}/>")),
                format!("&lt;{name} a=1>&lt;/{upper}>&lt;{name}/>")
            );
        }
    }

    #[test]
    fn a_tag_that_only_starts_like_a_filtered_one_is_kept() {
        let html = "<styled><links></titles><script-x> a < script";

        assert_eq!(escaping_filtered(html), html);
    }

    #[test]
    fn a_filtered_tag_cut_off_at_the_end_is_escaped() {
        assert_eq!(escaping_filtered("<p><script"), "<p>&lt;script");
    }
}
