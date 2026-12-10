//! A CLI's output with its terminal styling taken out, for a name or an
//! error the app shows in the sidebar or a banner.

const ESCAPE: char = '\u{1b}';
const BELL: char = '\u{7}';

/// Line breaks become `\n` and stay, with tabs; other control characters go.
/// A joiner or a direction mark is text, not a control.
pub(super) fn printable(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut kept = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(character) = rest.chars().next() {
        if let Some(length) = escape_length(rest) {
            rest = &rest[length..];
            continue;
        }
        if !character.is_control() || character == '\n' || character == '\t' {
            kept.push(character);
        }
        rest = &rest[character.len_utf8()..];
    }
    kept
}

/// ECMA-48's forms, tried in this order: CSI with any parameter byte; OSC
/// to its bell or terminator; DCS, SOS, PM and APC to theirs; nF, as
/// `sgr0`'s `ESC ( B`; any other two-byte. `None` leaves a lone escape.
fn escape_length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&0x1b) {
        return None;
    }
    let after = &bytes[1..];
    control_sequence(after)
        .or_else(|| operating_system_command(text))
        .or_else(|| control_string(text))
        .or_else(|| announcer(after))
        .or_else(|| two_byte(after))
        .map(|length| length + 1)
}

fn control_sequence(after: &[u8]) -> Option<usize> {
    if after.first() != Some(&b'[') {
        return None;
    }
    let parameters = after[1..]
        .iter()
        .take_while(|byte| (0x30..=0x3f).contains(*byte))
        .count();
    let intermediates = after[1 + parameters..]
        .iter()
        .take_while(|byte| (0x20..=0x2f).contains(*byte))
        .count();
    let end = 1 + parameters + intermediates;
    after
        .get(end)
        .filter(|byte| (0x40..=0x7e).contains(*byte))
        .map(|_| end + 1)
}

/// To a bell or `ESC \`, with no escape or bell between.
fn operating_system_command(text: &str) -> Option<usize> {
    let body = text.strip_prefix(ESCAPE)?.strip_prefix(']')?;
    let stop = body.find([BELL, ESCAPE])?;
    let terminator = if body[stop..].starts_with(BELL) {
        1
    } else if body[stop..].starts_with("\u{1b}\\") {
        2
    } else {
        return None;
    };
    Some(1 + stop + terminator)
}

/// DCS, SOS, PM or APC, to `ESC \` with no escape between.
fn control_string(text: &str) -> Option<usize> {
    let body = text.strip_prefix(ESCAPE)?;
    let opener = body
        .chars()
        .next()
        .filter(|it| matches!(it, 'P' | 'X' | '^' | '_'))?;
    let inside = &body[opener.len_utf8()..];
    let stop = inside.find(ESCAPE)?;
    inside[stop..]
        .starts_with("\u{1b}\\")
        .then_some(1 + stop + 2)
}

fn announcer(after: &[u8]) -> Option<usize> {
    let intermediates = after
        .iter()
        .take_while(|byte| (0x20..=0x2f).contains(*byte))
        .count();
    if intermediates == 0 {
        return None;
    }
    after
        .get(intermediates)
        .filter(|byte| (0x30..=0x7e).contains(*byte))
        .map(|_| intermediates + 1)
}

fn two_byte(after: &[u8]) -> Option<usize> {
    after
        .first()
        .filter(|byte| matches!(byte, 0x30..=0x5a | 0x5c | 0x5e..=0x7e))
        .map(|_| 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_and_a_bell_go_and_line_breaks_stay() {
        assert_eq!(
            printable("\u{1b}[1mBilling\u{1b}[0m\u{7}\r\nexport\ttab"),
            "Billing\nexport\ttab"
        );
    }

    #[test]
    fn every_standard_escape_goes_whole() {
        for text in [
            "\u{1b}[38:2:255:0:0mBilling export\u{1b}[0m",
            "\u{1b}[>4;2mBilling export",
            "\u{1b}P1$r0m\u{1b}\\Billing export",
            "\u{1b}_application\u{1b}\\Billing export",
            "\u{1b}]8;;https://x\u{1b}\\Billing export\u{1b}]8;;\u{1b}\\",
            "Billing export\u{1b}(B\u{1b}[m",
            "\u{1b}cBilling export",
            "\u{1b}#8Billing export",
            "\u{1b}%GBilling export",
        ] {
            assert_eq!(printable(text), "Billing export", "{text:?}");
        }
    }

    #[test]
    fn joiners_and_direction_marks_stay() {
        assert_eq!(printable("👩‍💻 Dev"), "👩‍💻 Dev");
        assert_eq!(printable("\u{200F}שלום"), "\u{200F}שלום");
    }

    #[test]
    fn an_unfinished_escape_loses_only_its_escape() {
        assert_eq!(printable("a\u{1b}["), "a[");
        assert_eq!(printable("a\u{1b}]8;;no end"), "a]8;;no end");
    }
}
