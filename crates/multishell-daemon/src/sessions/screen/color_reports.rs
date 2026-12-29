//! The colours a program asks for, told as `osc-color-report-format` says.
//! libghostty-vt answers in 16 bits a part and takes no setting for it.

use std::borrow::Cow;

use multishell_core::shared::terminal::ColorReports;

const REPORTS: [&[u8]; 4] = [b"\x1b]4;", b"\x1b]10;", b"\x1b]11;", b"\x1b]12;"];
const COLOR: &str = "rgb:";
/// `rrrr/gggg/bbbb`.
const SIXTEEN_BIT_LENGTH: usize = 14;

/// `reply` as the program is to hear it; any but a colour's is left as it is.
pub(super) fn told(reply: &[u8], reports: ColorReports) -> Cow<'_, [u8]> {
    let is_color = REPORTS.iter().any(|report| reply.starts_with(report));
    match reports {
        ColorReports::None if is_color => Cow::Borrowed(&[]),
        ColorReports::EightBit if is_color => {
            in_eight_bits(reply).map_or(Cow::Borrowed(reply), Cow::Owned)
        }
        _ => Cow::Borrowed(reply),
    }
}

/// Each part is the 8-bit one written twice, so its first half is the same colour.
fn in_eight_bits(reply: &[u8]) -> Option<Vec<u8>> {
    let mut pieces = std::str::from_utf8(reply).ok()?.split(COLOR);
    let mut told = pieces.next()?.to_owned();
    for piece in pieces {
        let (color, rest) = piece.split_at_checked(SIXTEEN_BIT_LENGTH)?;
        let parts: Option<Vec<&str>> = color.split('/').map(|part| part.get(..2)).collect();
        told.push_str(COLOR);
        told.push_str(&parts?.join("/"));
        told.push_str(rest);
    }
    Some(told.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_colours_told_at_once_are_each_shortened() {
        let reply = b"\x1b]4;1;rgb:abab/cdcd/efef\x07\x1b]4;2;rgb:0101/0202/0303\x07";
        assert_eq!(
            told(reply, ColorReports::EightBit).as_ref(),
            b"\x1b]4;1;rgb:ab/cd/ef\x07\x1b]4;2;rgb:01/02/03\x07"
        );
    }

    #[test]
    fn a_reply_about_anything_else_is_left_alone() {
        for reply in [&b"\x1b[1;1R"[..], b"\x1b]21;foreground=rgb:12/34/56\x1b\\"] {
            assert_eq!(told(reply, ColorReports::EightBit).as_ref(), reply);
            assert_eq!(told(reply, ColorReports::None).as_ref(), reply);
        }
    }
}
