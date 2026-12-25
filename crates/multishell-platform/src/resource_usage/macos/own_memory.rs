//! What only the kernel's and malloc's own calls say of this process's memory.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "no crate in wide use wraps these calls")]

use std::ptr;

use libc::{
    KERN_SUCCESS, integer_t, mach_msg_type_number_t, malloc_statistics_t, malloc_zone_statistics,
    task_info,
};

const TASK_VM_INFO: u32 = 22;
/// The words of `task_vm_info` up to its third revision, the first with the graphics ledger.
const WORD_COUNT: usize = 84;
const GRAPHICS_FOOTPRINT: usize = 68;
const GRAPHICS_FOOTPRINT_COMPRESSED: usize = 70;

/// Graphics memory counted against this process, mapped in or not.
pub(super) fn graphics_ledger_bytes() -> Option<u64> {
    let mut words: [integer_t; WORD_COUNT] = [0; WORD_COUNT];
    let mut count = WORD_COUNT as mach_msg_type_number_t;
    #[expect(deprecated, reason = "libc points at a crate for this one call")]
    // SAFETY: it only names this process.
    let own_task = unsafe { libc::mach_task_self() };
    // SAFETY: the kernel writes at most `count` words, which is how many there are.
    let status = unsafe { task_info(own_task, TASK_VM_INFO, words.as_mut_ptr(), &mut count) };
    if status != KERN_SUCCESS || (count as usize) < WORD_COUNT {
        return None;
    }
    let held = bytes_at(&words, GRAPHICS_FOOTPRINT)?;
    held.checked_add(bytes_at(&words, GRAPHICS_FOOTPRINT_COMPRESSED)?)
}

/// `None` for a ledger below zero.
fn bytes_at(words: &[integer_t], index: usize) -> Option<u64> {
    let [low, high] = *words.get(index..)?.first_chunk()?;
    let bytes = i64::from(high) << 32 | i64::from(low.cast_unsigned());
    u64::try_from(bytes).ok()
}

/// What malloc has handed out and not had back.
pub(super) fn heap_in_use_bytes() -> u64 {
    let mut statistics = malloc_statistics_t {
        blocks_in_use: 0,
        size_in_use: 0,
        max_size_in_use: 0,
        size_allocated: 0,
    };
    // SAFETY: no zone asks for them all, and the statistics are ours to write.
    unsafe { malloc_zone_statistics(ptr::null_mut(), &mut statistics) };
    statistics.size_in_use as u64
}

#[cfg(test)]
mod tests {
    use multishell_test_support::rerun::{is_rerun, rerun_holding};

    use super::*;

    #[test]
    fn the_kernel_says_what_graphics_memory_this_process_holds() {
        assert!(graphics_ledger_bytes().is_some());
    }

    #[test]
    fn a_ledger_over_four_gigabytes_is_read_whole_and_one_below_zero_not_at_all() {
        assert_eq!(bytes_at(&[0, -1, 1], 1), Some(0x1_FFFF_FFFF));
        assert_eq!(bytes_at(&[-1, -1], 0), None);
        assert_eq!(bytes_at(&[0], 0), None);
    }

    // In a process of its own, as tests beside it take and free memory meanwhile.
    #[test]
    fn the_heap_in_use_falls_by_what_is_freed() {
        const HELD: usize = 64 << 20;
        let test =
            "resource_usage::macos::own_memory::tests::the_heap_in_use_falls_by_what_is_freed";
        if !is_rerun() {
            return rerun_holding(&[], test);
        }
        let held = std::hint::black_box(vec![7_u8; HELD]);
        let with_it = heap_in_use_bytes();
        drop(held);

        let without_it = heap_in_use_bytes();

        assert!(
            without_it + HELD as u64 / 2 <= with_it,
            "{with_it} then {without_it}"
        );
    }
}
