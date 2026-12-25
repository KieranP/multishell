//! What a program is told, over mode 2033, of its pane being on screen.
//! libghostty-vt answers that it is, whatever its host knows.

const ON_SCREEN: &[u8] = b"\x1b[?999;1n";
const OFF_SCREEN: &[u8] = b"\x1b[?999;2n";

pub(super) fn report(is_visible: bool) -> &'static [u8] {
    if is_visible { ON_SCREEN } else { OFF_SCREEN }
}

/// `reply` as the program is to hear it; any but the library's report is left as it is.
pub(super) fn told(reply: &[u8], is_visible: bool) -> &[u8] {
    if reply == ON_SCREEN {
        report(is_visible)
    } else {
        reply
    }
}
