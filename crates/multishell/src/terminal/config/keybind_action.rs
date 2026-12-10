/// What a Ghostty keybind does in a pane. Actions about windows, tabs and
/// splits belong to the app, so a binding to one is not read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KeybindAction {
    CopyToClipboard,
    PasteFromClipboard,
    PasteFromSelection,
    SelectAll,
    ClearScreen,
    Reset,
    ScrollToTop,
    ScrollToBottom,
    ScrollPageUp,
    ScrollPageDown,
    ScrollPageFractional(f32),
    ScrollPageLines(i32),
    JumpToPrompt(isize),
    WriteBytes(Vec<u8>),
    IncreaseFontSize(f32),
    DecreaseFontSize(f32),
    ResetFontSize,
    ToggleMouseReporting,
    /// The key does nothing at all, the program not seeing it either.
    Ignore,
}

impl KeybindAction {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (name, parameter) = text.split_once(':').unwrap_or((text, ""));
        let number = parameter
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite());
        let number_or_one = if parameter.is_empty() {
            Some(1.0)
        } else {
            number
        };
        Some(match name {
            "copy_to_clipboard" => Self::CopyToClipboard,
            "paste_from_clipboard" => Self::PasteFromClipboard,
            "paste_from_selection" => Self::PasteFromSelection,
            "select_all" => Self::SelectAll,
            "clear_screen" => Self::ClearScreen,
            "reset" => Self::Reset,
            "scroll_to_top" => Self::ScrollToTop,
            "scroll_to_bottom" => Self::ScrollToBottom,
            "scroll_page_up" => Self::ScrollPageUp,
            "scroll_page_down" => Self::ScrollPageDown,
            "scroll_page_fractional" => Self::ScrollPageFractional(number?),
            "scroll_page_lines" => Self::ScrollPageLines(parameter.trim().parse().ok()?),
            "jump_to_prompt" => Self::JumpToPrompt(parameter.trim().parse().ok()?),
            "text" => Self::WriteBytes(unescaped(parameter)?),
            "csi" => Self::WriteBytes([b"\x1b[".as_slice(), &unescaped(parameter)?].concat()),
            "esc" => Self::WriteBytes([b"\x1b".as_slice(), &unescaped(parameter)?].concat()),
            "increase_font_size" => Self::IncreaseFontSize(number_or_one?),
            "decrease_font_size" => Self::DecreaseFontSize(number_or_one?),
            "reset_font_size" => Self::ResetFontSize,
            "toggle_mouse_reporting" => Self::ToggleMouseReporting,
            "ignore" => Self::Ignore,
            _ => return None,
        })
    }
}

/// A Zig string literal's body, as Ghostty reads `text:` and its kin.
fn unescaped(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        match chars.next()? {
            'n' => bytes.push(b'\n'),
            'r' => bytes.push(b'\r'),
            't' => bytes.push(b'\t'),
            '\\' => bytes.push(b'\\'),
            '\'' => bytes.push(b'\''),
            '"' => bytes.push(b'"'),
            'x' => {
                let hex: String = chars.by_ref().take(2).collect();
                bytes.push(u8::from_str_radix(&hex, 16).ok()?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                let scalar = char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?;
                let mut buffer = [0; 4];
                bytes.extend_from_slice(scalar.encode_utf8(&mut buffer).as_bytes());
            }
            _ => return None,
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_csi_and_esc_write_their_escapes_as_bytes() {
        assert_eq!(
            KeybindAction::parse(r"text:\x15"),
            Some(KeybindAction::WriteBytes(vec![0x15]))
        );
        assert_eq!(
            KeybindAction::parse("csi:A"),
            Some(KeybindAction::WriteBytes(b"\x1b[A".to_vec()))
        );
        assert_eq!(
            KeybindAction::parse("esc:b"),
            Some(KeybindAction::WriteBytes(b"\x1bb".to_vec()))
        );
        assert_eq!(
            KeybindAction::parse(r"text:\u{e9}\n"),
            Some(KeybindAction::WriteBytes("é\n".as_bytes().to_vec()))
        );
    }

    #[test]
    fn a_numeric_parameter_is_read_and_a_missing_one_has_its_default() {
        assert_eq!(
            KeybindAction::parse("jump_to_prompt:-1"),
            Some(KeybindAction::JumpToPrompt(-1))
        );
        assert_eq!(
            KeybindAction::parse("increase_font_size"),
            Some(KeybindAction::IncreaseFontSize(1.0))
        );
        assert_eq!(KeybindAction::parse("scroll_page_fractional"), None);
    }

    #[test]
    fn an_action_for_the_app_or_a_bad_escape_is_refused() {
        assert_eq!(KeybindAction::parse("new_split:right"), None);
        assert_eq!(KeybindAction::parse(r"text:\q"), None);
    }
}
