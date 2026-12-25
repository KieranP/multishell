use std::path::Path;

use super::ProcessRecord;
use crate::proc_files::{ProcessStat, numbered_entries};

pub(super) fn record(pid: i32) -> Option<ProcessRecord> {
    let ProcessStat { name, parent, .. } = ProcessStat::read(format!("/proc/{pid}/stat"))?;
    Some(ProcessRecord { parent, name })
}

pub(super) fn children(pid: i32) -> Vec<i32> {
    numbered_entries(Path::new("/proc"))
        .into_iter()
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
