//! How soon the Linux app hands freed memory back to the system.

use std::sync::OnceLock;

/// Has glibc give freed memory back from 128 KiB on, and says whether it accepted that.
///
/// Left alone, glibc raises both thresholds each time a large block is freed, up to tens of
/// megabytes, and every thread's arena then keeps what a downloaded message no longer needs.
/// Setting either one fixes both. Called first in `main`, before a thread allocates; a later call
/// only repeats the answer, for the log, which opens after `main` has begun.
///
/// Elsewhere (musl and Android included, whose allocators have no such thresholds) it does nothing.
pub fn give_freed_memory_back() -> bool {
    static ACCEPTED: OnceLock<bool> = OnceLock::new();
    *ACCEPTED.get_or_init(set_thresholds)
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn set_thresholds() -> bool {
    const THRESHOLD: libc::c_int = 128 * 1024;
    // SAFETY: `mallopt` takes two integers and locks the allocator itself.
    unsafe {
        libc::mallopt(libc::M_TRIM_THRESHOLD, THRESHOLD) == 1
            && libc::mallopt(libc::M_MMAP_THRESHOLD, THRESHOLD) == 1
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn set_thresholds() -> bool {
    true
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    #[test]
    fn glibc_accepts_both_thresholds() {
        assert!(super::set_thresholds());
    }
}
