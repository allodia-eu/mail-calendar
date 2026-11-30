//! Keeping the gate's own stdout from reaching what its steps start.
//!
//! On Windows `std::process::Command` starts every child with handle inheritance on, so a step
//! inherits each inheritable handle the gate holds, its own stdout among them. A process a step
//! leaves running (the Gradle daemon) then keeps the pipe the gate was started into open, and the
//! reader waits for it long after the gate has exited. Clearing the flag on the gate's own stdio
//! handles costs a step nothing: std hands a child an inheritable duplicate of each handle it is
//! given, `Stdio::inherit` included.

/// Stops a child from inheriting this process's stdin, stdout and stderr by handle.
#[cfg(windows)]
pub(crate) fn keep_private() {
    #[allow(unsafe_code)] // One kernel32 call; xtask has no dependency to make it for us.
    fn clear(handle: std::os::windows::io::RawHandle) {
        const HANDLE_FLAG_INHERIT: u32 = 1;
        unsafe extern "system" {
            fn SetHandleInformation(handle: *mut core::ffi::c_void, mask: u32, flags: u32) -> i32;
        }
        // A null handle means no console, and -1 an invalid one; a failure leaves the flag as it
        // was.
        if !handle.is_null() && handle as isize != -1 {
            // SAFETY: the handle belongs to this process and the call only edits its flags.
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        }
    }
    use std::os::windows::io::AsRawHandle;
    clear(std::io::stdin().as_raw_handle());
    clear(std::io::stdout().as_raw_handle());
    clear(std::io::stderr().as_raw_handle());
}

/// Descriptors are close-on-exec in std, and a step's own three are replaced.
#[cfg(not(windows))]
pub(crate) fn keep_private() {}
