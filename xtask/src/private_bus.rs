//! Keeps every private D-Bus session a dev script starts inside a runtime directory of its own.
//!
//! A `dbus-run-session` left in the developer's `XDG_RUNTIME_DIR` breaks the desktop, and nothing
//! in the run notices. The app's first portal call activates a document portal on the private bus,
//! which unmounts the desktop's `$XDG_RUNTIME_DIR/doc` and mounts its own; every Flatpak and snap
//! then resolves a picked or dropped file to a path that does not exist, and shows it as 0 bytes.
//! Stopped the wrong way, the same session leaves its daemon and portals running for good.
//!
//! `scripts/dev/with-private-bus.sh` does both halves right, so it is the one way in. The
//! acceptance suite builds its own private runtime directory, because its compositor lives in it.

use std::path::Path;

use crate::git::{self, Kind};

/// The files allowed to start a session bus themselves.
const OWNERS: &[&str] = &[
    "scripts/dev/with-private-bus.sh",
    "scripts/dev/test-linux-ui.sh",
];

/// Runs the check. `Ok(true)` means every private session bus goes through the wrapper.
///
/// # Errors
///
/// Propagates a git failure: an error must never read as "no matches".
pub(crate) fn run(root: &Path) -> Result<bool, String> {
    let hits = git::grep(
        root,
        Kind::Fixed,
        "dbus-run-session",
        // Every language a dev script or a test is written in; not this checker's own sources.
        &["*.sh", "*.py", "*.ps1", "*.rs", ":!xtask/**"],
    )?;

    let mut failed = false;
    for hit in &hits.lines {
        let Some((file, content)) = split_hit(hit) else {
            continue;
        };
        if OWNERS.contains(&file) || is_comment(content) {
            continue;
        }
        println!("ERROR: {file} starts a session bus of its own.\n    {hit}");
        failed = true;
    }

    if failed {
        eprintln!(
            "
Run the command through the wrapper instead:

    scripts/dev/with-private-bus.sh <command> [args...]

It gives the bus a runtime directory of its own, so the portals it starts cannot take over the
desktop's document store, and it takes away everything the bus started when the command ends."
        );
        return Ok(false);
    }

    println!("OK: every private session bus runs in a runtime directory of its own.");
    Ok(true)
}

/// Splits a `path:line:content` hit into the path and the content.
fn split_hit(hit: &str) -> Option<(&str, &str)> {
    let (path, rest) = hit.split_once(':')?;
    let (number, content) = rest.split_once(':')?;
    number.parse::<usize>().ok()?;
    Some((path, content))
}

/// A line that only talks about the command: a shell or Python comment, or a Rust one.
fn is_comment(content: &str) -> bool {
    let line = content.trim_start();
    line.starts_with('#') || line.starts_with("//")
}

#[cfg(test)]
mod tests {
    use super::{is_comment, split_hit};

    #[test]
    fn splits_a_hit_with_colons_in_the_content() {
        let (path, content) = split_hit("a/b.sh:12:x=1: dbus-run-session -- y").unwrap();
        assert_eq!(path, "a/b.sh");
        assert_eq!(content, "x=1: dbus-run-session -- y");
    }

    #[test]
    fn a_comment_only_talks_about_the_command() {
        assert!(is_comment("  # a killed `dbus-run-session` leaks"));
        assert!(is_comment("/// see dbus-run-session"));
        assert!(!is_comment(
            "  dbus-run-session -- app # with a trailing note"
        ));
    }
}
