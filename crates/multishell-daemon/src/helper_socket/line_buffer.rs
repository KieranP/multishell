/// Bytes cut into newline-ended lines, a line split across reads held until
/// its end arrives. Bytes that are not UTF-8 decode lossily.
#[derive(Debug, Default, Clone)]
pub(super) struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// The lines `bytes` completes, each without its newline.
    pub(super) fn append(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let Some(last_newline) = self.pending.iter().rposition(|&byte| byte == b'\n') else {
            return Vec::new();
        };
        let rest = self.pending.split_off(last_newline + 1);
        let mut complete = std::mem::replace(&mut self.pending, rest);
        complete.pop();
        complete
            .split(|&byte| byte == b'\n')
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect()
    }

    /// What follows the last newline, `None` where nothing does; the buffer
    /// is left empty.
    pub(super) fn take_rest(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let rest = std::mem::take(&mut self.pending);
        Some(String::from_utf8_lossy(&rest).into_owned())
    }

    pub(super) fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_complete_line_comes_out_once_without_its_newline() {
        let mut buffer = LineBuffer::new();
        assert_eq!(buffer.append(b"one\ntwo\n"), ["one", "two"]);
        assert_eq!(buffer.append(b"three\n"), ["three"]);
        assert_eq!(buffer.pending_len(), 0);
    }

    #[test]
    fn a_line_split_across_appends_comes_out_whole() {
        let mut buffer = LineBuffer::new();
        assert!(buffer.append(b"fo").is_empty());
        assert_eq!(buffer.pending_len(), 2);
        assert_eq!(buffer.append(b"ur\nfi"), ["four"]);
        assert_eq!(buffer.append(b"ve\n"), ["five"]);
    }

    #[test]
    fn what_follows_the_last_newline_is_taken_only_when_asked_for() {
        let mut buffer = LineBuffer::new();
        buffer.append(b"done\npartial");
        assert_eq!(buffer.take_rest().as_deref(), Some("partial"));
        assert_eq!(buffer.take_rest(), None);
        assert_eq!(buffer.pending_len(), 0);
    }

    #[test]
    fn an_empty_line_is_still_a_line() {
        let mut buffer = LineBuffer::new();
        assert_eq!(buffer.append(b"\n\nx\n"), ["", "", "x"]);
    }
}
