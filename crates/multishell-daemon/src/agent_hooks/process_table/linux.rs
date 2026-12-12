use super::ProcessRecord;

/// The name and parent from a `/proc/<pid>/stat` line. The name sits in
/// parentheses and may hold either, so the fields start after the last `)`.
fn parse_stat(line: &str) -> Option<ProcessRecord> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    let name = line.get(open + 1..close)?.to_owned();
    let parent = line[close + 1..].split_whitespace().nth(1)?.parse().ok()?;
    Some(ProcessRecord { parent, name })
}

pub(super) fn record(pid: i32) -> Option<ProcessRecord> {
    parse_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

pub(super) fn children(pid: i32) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<i32>().ok())
        .filter(|&child| record(child).is_some_and(|it| it.parent == pid))
        .collect()
}

/// `None` for a zombie or a kernel thread, which have no arguments to read.
pub(super) fn arguments(pid: i32) -> Option<Vec<String>> {
    let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
    if bytes.is_empty() {
        return None;
    }
    Some(
        bytes
            .split(|&byte| byte == 0)
            .map(|word| String::from_utf8_lossy(word).into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_holding_parentheses_and_spaces_leaves_the_parent_in_place() {
        let line = "42 (a (b) c) S 7 42 42 34816 42 4194560 1 2 3 4 15 6 0 0 20 0 1 0 999 0 0";
        let record = parse_stat(line).unwrap();
        assert_eq!(record.name, "a (b) c");
        assert_eq!(record.parent, 7);
    }
}
