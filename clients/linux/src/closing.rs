//! What the app still stores as it ends, and the signals that end it.
//!
//! relm4 runs the window component's `shutdown` once `GApplication` has quit, whatever made it
//! quit, and that is the one place [`store_what_is_unsaved`] is called from. A signal's default
//! action ends the process without it, so [`quit_on_signals`] turns one into a quit. A launch that
//! handed over to the running app ends in `main` and opened no core.

use std::rc::Rc;

use mailcal_bindings::MailcalApp;

/// What a desktop's log-out and `kill` send, and what a terminal the app was started from sends on
/// Ctrl+C and as it closes.
const ENDING: [i32; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

/// Writes a setting still being written, then waits for a renewed sign-in still being stored and
/// offers the keyring once more each one it refused (`docs/credential-record.md`, section 4). It
/// waits for both, on the thread it is called on: nothing started here would run to its end.
pub(crate) fn store_what_is_unsaved(app: &MailcalApp) {
    app.finish_saving_settings();
    if !app.store_unsaved_sign_ins() {
        log::warn!("a renewed sign-in could not be saved; its account may ask to sign in again");
    }
}

/// Calls `quit` on the main loop for the first of each of [`ENDING`]. Once the loop has done so, a
/// second one of the same kind ends the process at once, as each does by default; one sent before
/// that is the same as the first.
///
/// One that whoever started the app has it ignore, as `nohup` does, stays ignored.
pub(crate) fn quit_on_signals(quit: impl Fn() + 'static) {
    let quit = Rc::new(quit);
    for signal in ending_and_not_ignored() {
        let quit = Rc::clone(&quit);
        glib_unix::unix_signal_add_local_once(signal, move || quit());
    }
}

/// Those of [`ENDING`] that this process does not ignore.
fn ending_and_not_ignored() -> Vec<i32> {
    let ignored = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| ignored_signals(&status))
        .unwrap_or_default();
    ENDING
        .into_iter()
        .filter(|signal| ignored & (1 << (signal - 1)) == 0)
        .collect()
}

/// The set of ignored signals in `/proc/<pid>/status`, where signal 1 is the lowest bit.
fn ignored_signals(status: &str) -> Option<u64> {
    let mask = status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))?;
    u64::from_str_radix(mask.trim(), 16).ok()
}

#[cfg(test)]
#[path = "closing_tests.rs"]
pub(crate) mod tests;
