use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::ProcessRecord;

fn process_id(pid: i32) -> Option<Pid> {
    u32::try_from(pid).ok().map(Pid::from_u32)
}

fn raw_pid(pid: Pid) -> Option<i32> {
    i32::try_from(pid.as_u32()).ok()
}

/// One process read alone, so a walk up the shells reads only its own steps.
fn read_one(pid: i32, kind: ProcessRefreshKind) -> Option<(System, Pid)> {
    let pid = process_id(pid)?;
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), false, kind);
    Some((system, pid))
}

pub(super) fn record(pid: i32) -> Option<ProcessRecord> {
    let (system, pid) = read_one(pid, ProcessRefreshKind::nothing())?;
    let process = system.process(pid)?;
    Some(ProcessRecord {
        parent: process.parent().and_then(raw_pid).unwrap_or(0),
        name: process.name().to_string_lossy().into_owned(),
    })
}

/// From the whole table: the kernel lists children by parent only through it.
pub(super) fn children(pid: i32) -> Vec<i32> {
    let (Some(parent), Ok(mut system)) = (process_id(pid), System::new()) else {
        return Vec::new();
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        false,
        ProcessRefreshKind::nothing(),
    );
    system
        .processes()
        .iter()
        .filter(|(_, process)| process.parent() == Some(parent))
        .filter_map(|(child, _)| raw_pid(*child))
        .collect()
}

/// From `KERN_PROCARGS2`; macOS hides the environment that follows them.
pub(super) fn arguments(pid: i32) -> Option<Vec<String>> {
    let kind = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
    let (system, pid) = read_one(pid, kind)?;
    let words = system.process(pid)?.cmd();
    Some(
        words
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_processs_record_names_its_parent() {
        let own = std::process::id() as i32;
        let parent = std::os::unix::process::parent_id() as i32;
        assert_eq!(record(own).unwrap().parent, parent);
    }

    #[test]
    fn this_processs_arguments_are_its_command_line() {
        let own = std::process::id() as i32;
        let expected: Vec<String> = std::env::args().collect();
        assert_eq!(arguments(own).unwrap(), expected);
    }
}
