//! An inline `style` as CSS declarations and an event handler as JavaScript, found by a text
//! scan rather than a query over every attribute, as docs/design/files/syntax-highlighting.md measures.

use std::collections::HashSet;
use std::ops::Range;

use tree_sitter::Node;

use super::markup::attribute_value;
use super::{Injection, Markup};
use crate::Language;
use crate::bytes::index_where;
use crate::ranges::shifted_by;

/// HTML's and SVG animation's event handler attributes less their `on`, with pointer, touch,
/// animation, transition, fullscreen, scroll snap, `search`, `mousewheel` and `webkit…` events.
const HANDLED_EVENTS: &[&str] = &[
    "abort",
    "afterprint",
    "animationcancel",
    "animationend",
    "animationiteration",
    "animationstart",
    "auxclick",
    "beforeinput",
    "beforematch",
    "beforeprint",
    "beforetoggle",
    "beforeunload",
    "begin",
    "blur",
    "cancel",
    "canplay",
    "canplaythrough",
    "change",
    "click",
    "close",
    "command",
    "contentvisibilityautostatechange",
    "contextlost",
    "contextmenu",
    "contextrestored",
    "copy",
    "cuechange",
    "cut",
    "dblclick",
    "drag",
    "dragend",
    "dragenter",
    "dragleave",
    "dragover",
    "dragstart",
    "drop",
    "durationchange",
    "emptied",
    "end",
    "ended",
    "error",
    "focus",
    "focusin",
    "focusout",
    "formdata",
    "fullscreenchange",
    "fullscreenerror",
    "gotpointercapture",
    "hashchange",
    "input",
    "invalid",
    "keydown",
    "keypress",
    "keyup",
    "languagechange",
    "load",
    "loadeddata",
    "loadedmetadata",
    "loadstart",
    "lostpointercapture",
    "message",
    "messageerror",
    "mousedown",
    "mouseenter",
    "mouseleave",
    "mousemove",
    "mouseout",
    "mouseover",
    "mouseup",
    "mousewheel",
    "offline",
    "online",
    "pagehide",
    "pagereveal",
    "pageshow",
    "pageswap",
    "paste",
    "pause",
    "play",
    "playing",
    "pointercancel",
    "pointerdown",
    "pointerenter",
    "pointerleave",
    "pointermove",
    "pointerout",
    "pointerover",
    "pointerrawupdate",
    "pointerup",
    "popstate",
    "progress",
    "ratechange",
    "rejectionhandled",
    "repeat",
    "reset",
    "resize",
    "scroll",
    "scrollend",
    "scrollsnapchange",
    "scrollsnapchanging",
    "search",
    "securitypolicyviolation",
    "seeked",
    "seeking",
    "select",
    "selectionchange",
    "selectstart",
    "slotchange",
    "stalled",
    "storage",
    "submit",
    "suspend",
    "timeupdate",
    "toggle",
    "touchcancel",
    "touchend",
    "touchmove",
    "touchstart",
    "transitioncancel",
    "transitionend",
    "transitionrun",
    "transitionstart",
    "unhandledrejection",
    "unload",
    "volumechange",
    "waiting",
    "webkitanimationend",
    "webkitanimationiteration",
    "webkitanimationstart",
    "webkittransitionend",
    "wheel",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Style,
    Handler,
}

/// A `style` or `on…` word the text scan found, an attribute's name only where the tree says so.
#[derive(Debug, PartialEq, Eq)]
struct Candidate {
    range: Range<usize>,
    kind: Kind,
}

/// Each `style` and `on…` attribute the scan finds, the first of a name in any case on an
/// element alone, as a browser keeps it; Svelte 5 hands it the static ones as written.
pub(super) fn injections(
    root: Node<'_>,
    text: &str,
    host: Markup,
    kept: Option<&[Range<usize>]>,
) -> Vec<Injection> {
    let mut seen: HashSet<(usize, String)> = HashSet::new();
    let mut found = Vec::new();
    for window in scan_windows(kept, root, text.len()) {
        let scanned = text.as_bytes().get(window.clone()).unwrap_or_default();
        for candidate in candidates(scanned) {
            let range = shifted_by(&candidate.range, window.start);
            let Some((attribute, tag_name)) = attribute_named(&range, root) else {
                continue;
            };
            let (Some(name), Some(tag)) =
                (text.get(range), text.as_bytes().get(tag_name.byte_range()))
            else {
                continue;
            };
            if !seen.insert((tag_name.start_byte(), name.to_ascii_lowercase())) {
                continue;
            }
            found.extend(injection(attribute, candidate.kind, tag, host));
        }
    }
    found
}

/// All the text, or each kept range from the start of a tag it begins inside, so an attribute
/// repeated there is still read as a repeat.
fn scan_windows(kept: Option<&[Range<usize>]>, root: Node<'_>, len: usize) -> Vec<Range<usize>> {
    let Some(kept) = kept else {
        let whole = 0..len;
        return vec![whole];
    };
    let mut windows: Vec<Range<usize>> = Vec::new();
    for range in kept {
        let start = range.start.min(tag_start(range.start, root));
        match windows.last_mut() {
            Some(last) if start <= last.end => last.end = range.end,
            _ => windows.push(start..range.end),
        }
    }
    windows
}

fn tag_start(offset: usize, root: Node<'_>) -> usize {
    let mut node = root.descendant_for_byte_range(offset, offset + 1);
    while let Some(current) = node {
        if matches!(current.kind(), "start_tag" | "self_closing_tag") {
            return current.start_byte();
        }
        node = current.parent();
    }
    offset
}

/// The attribute the scan named and its element's tag name, looked up in the tree directly: a
/// file's 40,000 such lookups took 42 ms in a release build.
fn attribute_named<'tree>(
    name: &Range<usize>,
    root: Node<'tree>,
) -> Option<(Node<'tree>, Node<'tree>)> {
    let node = root.descendant_for_byte_range(name.start, name.end)?;
    if node.kind() != "attribute_name" || node.byte_range() != *name {
        return None;
    }
    let attribute = node
        .parent()
        .filter(|parent| parent.kind() == "attribute")?;
    let tag_name = attribute
        .parent()?
        .named_child(0)
        .filter(|child| child.kind() == "tag_name")?;
    Some((attribute, tag_name))
}

/// On a tag the host injects them on, and unless the value holds a Svelte expression, which
/// CSS breaks around. A style's declarations parse only inside a rule.
fn injection(attribute: Node<'_>, kind: Kind, tag_name: &[u8], host: Markup) -> Option<Injection> {
    if !injects_attributes_of(tag_name, host) {
        return None;
    }
    let value = attribute_value(attribute)?;
    let mut cursor = value.walk();
    if value
        .children(&mut cursor)
        .any(|child| child.kind() == "expression")
    {
        return None;
    }
    let injection = match kind {
        Kind::Style => Injection::new(value.byte_range(), Language::Css).wrapped_in("a{", "}"),
        Kind::Handler => Injection::new(value.byte_range(), Language::JavaScript),
    };
    Some(Injection {
        decodes_character_references: true,
        ..injection
    })
}

/// Whether a tag's `style` and `on…` are CSS and JavaScript: a Svelte component takes either as
/// a string prop.
fn injects_attributes_of(tag_name: &[u8], host: Markup) -> bool {
    match host {
        Markup::Html => true,
        Markup::Svelte => is_svelte_element(tag_name),
    }
}

/// A DOM element, as Svelte's parser reads one: Svelte 5 rejects a string attribute on
/// `svelte:window`, `document` or `body`, and `<slot>` passes its attributes on as props.
fn is_svelte_element(name: &[u8]) -> bool {
    if name.starts_with(b"svelte:") {
        return name == b"svelte:element";
    }
    !is_svelte_component(name) && name != b"slot"
}

/// A name starting with an uppercase letter, or dotted. The grammar parses only a tag starting
/// with an ASCII letter.
fn is_svelte_component(name: &[u8]) -> bool {
    name.first().is_some_and(u8::is_ascii_uppercase) || name.contains(&b'.')
}

/// In text order, bare or not, and in text content too.
fn candidates(text: &[u8]) -> Vec<Candidate> {
    let mut found = Vec::new();
    let mut index = 0;
    let mut before = None;
    while let Some(&byte) = text.get(index) {
        let starts_a_name =
            matches!(byte.to_ascii_lowercase(), b's' | b'o') && !before.is_some_and(is_name_byte);
        before = Some(byte);
        if !starts_a_name {
            index += 1;
            continue;
        }
        let end = index_where(text, index, |byte| !is_name_byte(byte));
        if let Some(kind) = text.get(index..end).and_then(kind_of) {
            found.push(Candidate {
                range: index..end,
                kind,
            });
        }
        index = end.max(index + 1);
    }
    found
}

/// `style`, or `on` and one of the events above, in any case.
fn kind_of(name: &[u8]) -> Option<Kind> {
    if name.eq_ignore_ascii_case(b"style") {
        return Some(Kind::Style);
    }
    let event = name
        .get(..2)
        .filter(|on| on.eq_ignore_ascii_case(b"on"))
        .and(name.get(2..))?;
    if event.is_empty() || !event.iter().all(u8::is_ascii_alphabetic) {
        return None;
    }
    let event: String = event
        .iter()
        .map(|letter| char::from(letter.to_ascii_lowercase()))
        .collect();
    HANDLED_EVENTS
        .contains(&event.as_str())
        .then_some(Kind::Handler)
}

/// Letters, digits and what HTML and Svelte names join them with.
fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':' | b'_')
}

#[cfg(test)]
mod tests {
    use super::{Kind, candidates};
    use crate::Language::*;
    use crate::Role;
    use crate::highlighter::probe::role;
    use crate::injection::probe::{injections_within, languages, line, range_of};

    fn names(text: &str) -> Vec<&str> {
        candidates(text.as_bytes())
            .into_iter()
            .map(|candidate| &text[candidate.range])
            .collect()
    }

    #[test]
    fn a_style_or_on_name_with_a_value_is_found() {
        let text = "<p style=\"a\" ONCLICK = 'b' class=\"c\" onkeydown=d>x</p>";

        assert_eq!(names(text), ["style", "ONCLICK", "onkeydown"]);
    }

    #[test]
    fn a_name_carries_its_kind_in_any_case() {
        let kinds: Vec<Kind> = candidates(b"<p STYLE=a onClick=b>")
            .into_iter()
            .map(|candidate| candidate.kind)
            .collect();

        assert_eq!(kinds, [Kind::Style, Kind::Handler]);
    }

    #[test]
    fn a_name_after_any_byte_that_ends_a_name_is_found() {
        for text in ["<div {...rest}onclick=\"go()\">", "<p\u{0C}onclick=go()>"] {
            assert_eq!(names(text), ["onclick"], "{text}");
        }
    }

    #[test]
    fn another_name_is_not_found() {
        for text in [
            "<p class=\"x\" id=y>",
            "<p on:click={go}>",
            "<p data-style=\"x\">",
            "<p one=\"x\">",
            "<p onfoo=x>",
            "<p styles=\"x\">",
            "<p xonclick=\"x\">",
        ] {
            assert!(names(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_bare_name_is_found_so_it_outranks_a_repeat() {
        assert_eq!(
            names("<p onclick style ONCLICK=\"go()\">"),
            ["onclick", "style", "ONCLICK"]
        );
    }

    #[test]
    fn each_style_and_handler_attribute_is_injected_once() {
        let text = "<div style=\"color: red\" data-x=\"y\" onclick=\"go()\">x</div>";

        assert_eq!(languages(text, Html), [Css, JavaScript]);
    }

    #[test]
    fn a_style_or_handler_name_in_text_code_or_a_value_is_no_attribute() {
        let text = "<p title=\"style = x\">style = x</p><script>onload = f</script>";

        assert_eq!(languages(text, Html), [JavaScript]);
    }

    #[test]
    fn a_repeated_handler_in_a_kept_range_stays_a_repeat_of_one_above_it() {
        let text = "<p onclick=\"a()\"\n  ONCLICK=\"b()\">x</p>";

        let found = injections_within(text, Html, Some(&[line(text, 1)]));

        assert!(
            found
                .iter()
                .all(|found| found.range != range_of(text, "b()"))
        );
    }

    #[test]
    fn an_inline_style_is_highlighted_as_css() {
        for language in [Html, Svelte] {
            let text = "<p style=\"width: 10px\">x</p>";

            assert_eq!(
                role("10", text, language),
                Some(Role::Number),
                "{language:?}"
            );
        }
    }

    #[test]
    fn an_attribute_starting_with_on_that_is_no_event_handler_keeps_its_string() {
        let custom = "<my-el one=\"Yes\" oxclick=\"No\"></my-el>";

        assert_eq!(role("Yes", custom, Html), Some(Role::String));
        assert_eq!(role("No", custom, Html), Some(Role::String));
    }

    #[test]
    fn a_svelte_components_on_prop_keeps_its_string() {
        let text = "<Toggle onclick=\"Yes\" onLabel=\"No\" />";

        assert_eq!(role("Yes", text, Svelte), Some(Role::String));
        assert_eq!(role("No", text, Svelte), Some(Role::String));
    }

    #[test]
    fn a_svelte_component_written_any_way_keeps_its_on_props_string() {
        for text in [
            "<ui.Button onclick=\"Yes\" />",
            "<svelte:component this={X} onclick=\"Yes\" />",
            "<svelte:self onclick=\"Yes\" />",
        ] {
            assert_eq!(role("Yes", text, Svelte), Some(Role::String), "{text}");
        }
    }

    #[test]
    fn a_svelte_element_tags_handler_is_highlighted() {
        let text = "<svelte:element this=\"p\" onclick=\"go()\" />";

        assert_eq!(role("go", text, Svelte), Some(Role::Function));
    }

    #[test]
    fn a_svelte_window_document_or_bodys_string_handler_and_style_keep_their_strings() {
        for tag in ["window", "document", "body"] {
            let text = format!("<svelte:{tag} onkeydown=\"go()\" style=\"top: 1\" />");

            assert_eq!(role("go", &text, Svelte), Some(Role::String), "{tag}");
            assert_eq!(role("1", &text, Svelte), Some(Role::String), "{tag}");
        }
    }

    #[test]
    fn a_svelte_special_element_standing_for_no_node_keeps_its_strings() {
        for text in [
            "<svelte:boundary onerror=\"go()\">",
            "<svelte:fragment style=\"go\">",
        ] {
            assert_eq!(role("go", text, Svelte), Some(Role::String), "{text}");
        }
    }

    #[test]
    fn a_newer_non_standard_or_prefixed_event_handler_is_highlighted_as_javascript() {
        for event in [
            "command",
            "fullscreenchange",
            "pointerrawupdate",
            "scrollsnapchange",
            "search",
            "mousewheel",
            "webkitanimationend",
            "webkitanimationiteration",
            "webkitanimationstart",
            "webkittransitionend",
        ] {
            let text = format!("<button on{event}=\"go()\">x</button>");

            assert_eq!(role("go", &text, Html), Some(Role::Function), "{event}");
        }
    }

    #[test]
    fn an_svg_animations_handler_is_highlighted_as_javascript() {
        for event in ["begin", "end", "repeat"] {
            let text = format!("<svg><animate on{event}=\"go()\"/></svg>");

            assert_eq!(role("go", &text, Html), Some(Role::Function), "{event}");
        }
    }

    #[test]
    fn an_attributes_character_references_read_as_the_characters_they_stand_for() {
        let handler = "<div onclick=\"alert(&quot;x&quot;)\">d</div>";
        let style = "<p style=\"font-family: &#39;A B&#39;\">p</p>";

        assert_eq!(role("x&quot;", handler, Html), Some(Role::String));
        assert_eq!(role("A B&#39;", style, Html), Some(Role::String));
    }

    #[test]
    fn a_svelte_components_style_is_a_string_prop() {
        assert_eq!(
            role("compact", "<Card style=\"compact\" />", Svelte),
            Some(Role::String)
        );
    }

    #[test]
    fn a_svelte_handler_after_a_spread_is_highlighted_as_javascript() {
        let text = "<div {...rest}onclick=\"go()\">x</div>";

        assert_eq!(role("go", text, Svelte), Some(Role::Function));
    }

    #[test]
    fn an_html_event_handler_is_highlighted_as_javascript() {
        let text = "<button onclick=\"return go()\">x</button>";

        assert_eq!(role("return", text, Html), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_slots_handler_and_style_are_string_props() {
        let text = "<slot onclick=\"go()\" style=\"color: red\"></slot>";

        assert_eq!(role("go", text, Svelte), Some(Role::String));
        assert_eq!(role("red", text, Svelte), Some(Role::String));
    }

    #[test]
    fn a_repeated_handler_or_style_on_one_element_is_injected_as_its_first() {
        let text = "<p onclick=\"first()\" onclick=\"second()\" style=\"top: 0\" style=\"top: 1\">";
        for language in [Html, Svelte] {
            assert_eq!(
                role("first", text, language),
                Some(Role::Function),
                "{language:?}"
            );
            assert_eq!(
                role("second", text, language),
                Some(Role::String),
                "{language:?}"
            );
            assert_eq!(
                role("1", text, language),
                Some(Role::String),
                "{language:?}"
            );
        }
    }

    #[test]
    fn a_handler_or_style_after_a_bare_one_of_its_name_keeps_its_string() {
        let text = "<p onclick onclick=\"go()\" style style=\"top: 1\">";
        for language in [Html, Svelte] {
            assert_eq!(
                role("go", text, language),
                Some(Role::String),
                "{language:?}"
            );
            assert_eq!(
                role("1", text, language),
                Some(Role::String),
                "{language:?}"
            );
        }
    }

    #[test]
    fn an_html_handler_repeated_in_another_case_keeps_its_string() {
        let text = "<p onclick=\"first()\" ONCLICK=\"second()\">x</p>";

        assert_eq!(role("second", text, Html), Some(Role::String));
    }

    #[test]
    fn a_style_repeated_in_another_case_keeps_its_string() {
        let text = "<p style=\"color: red\" STYLE=\"top: 1\">x</p>";
        for language in [Html, Svelte] {
            assert_eq!(
                role("1", text, language),
                Some(Role::String),
                "{language:?}"
            );
        }
    }

    #[test]
    fn a_handler_ending_in_an_unclosed_comment_leaves_it_unfinished() {
        let text = "<button onclick=\"go() /* todo\">x</button>";

        assert_ne!(role("todo", text, Html), Some(Role::Comment));
    }

    #[test]
    fn an_inline_style_ending_in_an_unclosed_comment_colours_it_as_a_comment() {
        let text = "<p style=\"color: red /* note\">x</p>";

        assert_eq!(role("note", text, Html), Some(Role::Comment));
        assert_eq!(role("color", text, Html), Some(Role::Attribute));
    }

    #[test]
    fn an_inline_style_holding_a_comment_opener_in_a_string_is_not_closed() {
        let text = "<p style=\"content: '/*'; color: red\">x</p>";

        assert_eq!(role("'/*'", text, Html), Some(Role::String));
        assert_eq!(role("red", text, Html), Some(Role::Plain));
    }
}
