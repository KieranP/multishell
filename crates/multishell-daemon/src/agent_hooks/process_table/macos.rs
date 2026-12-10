use std::mem;

use super::ProcessRecord;

const KINFO_PROC_SIZE: usize = 648;
const PID_OFFSET: usize = 40;
const NAME_OFFSET: usize = 243;
const NAME_BYTES: usize = 17;
const PARENT_OFFSET: usize = 560;

/// `struct kinfo_proc`, which the libc crate has no Darwin binding for: its
/// size and the offsets read are this kernel's, checked against the sysctl's size.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct KinfoProc([u8; KINFO_PROC_SIZE]);

impl KinfoProc {
    const ZEROED: Self = Self([0; KINFO_PROC_SIZE]);

    fn i32_at(&self, offset: usize) -> i32 {
        i32::from_ne_bytes(
            self.0[offset..offset + 4]
                .try_into()
                .expect("four bytes in bounds"),
        )
    }

    fn pid(&self) -> i32 {
        self.i32_at(PID_OFFSET)
    }

    fn record(&self) -> ProcessRecord {
        let name = &self.0[NAME_OFFSET..NAME_OFFSET + NAME_BYTES];
        let length = name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(NAME_BYTES);
        ProcessRecord {
            parent: self.i32_at(PARENT_OFFSET),
            name: String::from_utf8_lossy(&name[..length]).into_owned(),
        }
    }
}

fn sysctl(name: &mut [libc::c_int], buffer: *mut libc::c_void, size: &mut usize) -> bool {
    // SAFETY: sysctl writes at most `size` bytes to `buffer`, which the caller sized.
    unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            name.len() as libc::c_uint,
            buffer,
            size,
            std::ptr::null_mut(),
            0,
        ) == 0
    }
}

pub(super) fn record(pid: i32) -> Option<ProcessRecord> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
    let mut record = KinfoProc::ZEROED;
    let mut size = KINFO_PROC_SIZE;
    let read = sysctl(&mut name, (&raw mut record).cast(), &mut size);
    (read && size == KINFO_PROC_SIZE).then(|| record.record())
}

/// From the whole table, read in one call and retried where it outgrew the
/// buffer between sizing and reading.
pub(super) fn children(pid: i32) -> Vec<i32> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL];
    for _ in 0..3 {
        let mut size = 0;
        if !sysctl(&mut name, std::ptr::null_mut(), &mut size) {
            return Vec::new();
        }
        let mut records = vec![KinfoProc::ZEROED; size / KINFO_PROC_SIZE + 16];
        size = records.len() * KINFO_PROC_SIZE;
        if sysctl(&mut name, records.as_mut_ptr().cast(), &mut size) {
            records.truncate(size / KINFO_PROC_SIZE);
            return records
                .iter()
                .filter(|record| record.i32_at(PARENT_OFFSET) == pid)
                .map(KinfoProc::pid)
                .collect();
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::ENOMEM) {
            return Vec::new();
        }
    }
    Vec::new()
}

/// From `KERN_PROCARGS2`. The environment after the arguments is left
/// unread: macOS hides it.
pub(super) fn arguments(pid: i32) -> Option<Vec<String>> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0;
    if !sysctl(&mut name, std::ptr::null_mut(), &mut size) || size <= mem::size_of::<i32>() {
        return None;
    }
    let mut buffer = vec![0u8; size];
    if !sysctl(&mut name, buffer.as_mut_ptr().cast(), &mut size) {
        return None;
    }
    buffer.truncate(size);
    parse_procargs(&buffer)
}

/// The arguments after the count and the executable path, `None` for a
/// buffer too short to hold both.
fn parse_procargs(buffer: &[u8]) -> Option<Vec<String>> {
    let (count, after_count) = buffer.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_end = after_count.iter().position(|&byte| byte == 0)?;
    // The path is padded with NULs to an alignment before the arguments.
    let start = path_end + after_count[path_end..].iter().position(|&byte| byte != 0)?;
    Some(
        after_count[start..]
            .split(|&byte| byte == 0)
            .take(count)
            .map(|word| String::from_utf8_lossy(word).into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(count: i32, words: &[&str]) -> Vec<u8> {
        let mut bytes = count.to_ne_bytes().to_vec();
        bytes.extend_from_slice(b"/bin/sh\0\0\0");
        for word in words {
            bytes.extend_from_slice(word.as_bytes());
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn the_arguments_stop_at_their_count_and_keep_an_empty_one() {
        let parsed = parse_procargs(&buffer(3, &["sh", "", "-l", "HOME=/u"]));
        assert_eq!(parsed.unwrap(), ["sh", "", "-l"]);
    }

    #[test]
    fn a_buffer_with_no_room_for_a_count_and_a_path_reads_as_nothing() {
        assert_eq!(parse_procargs(&[1, 0]), None);
        assert_eq!(parse_procargs(&1_i32.to_ne_bytes()), None);
    }

    #[test]
    fn the_kernels_record_is_the_size_read_here() {
        let own = std::process::id() as i32;
        let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, own];
        let mut records = [KinfoProc::ZEROED; 2];
        let mut size = mem::size_of_val(&records);
        assert!(sysctl(&mut name, records.as_mut_ptr().cast(), &mut size));
        assert_eq!(size, KINFO_PROC_SIZE);
        assert_eq!(records[0].pid(), own);
        assert_eq!(
            records[0].record().parent,
            std::os::unix::process::parent_id() as i32
        );
    }
}
