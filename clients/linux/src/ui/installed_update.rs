//! Whether a newer version of the app was installed while this process, the one before it, kept
//! running (`docs/updates.md`). The app installs nothing: its package's own manager does, and what
//! that leaves on disk is all that is read here. No network, and no question to the manager.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use super::AppInput;

/// Flatpak writes this into a deployment the moment a newer one replaces it.
const FLATPAK_REPLACED: &str = "/app/.updated";
const FLATPAK_INFO: &str = "/.flatpak-info";

/// Where this copy's package leaves word of a newer one.
#[derive(Debug, PartialEq, Eq)]
enum Evidence {
    /// There once the Flatpak was replaced.
    Marker(PathBuf),
    /// The metainfo a native package (`.deb`, AUR) installs beside the app, naming its version.
    Metainfo(PathBuf),
}

/// Where to look, or `None` for a copy that has nowhere: a development build, and a snap, which
/// snapd replaces only once the app is closed and says so itself.
fn evidence(executable: &Path, in_flatpak: bool, app_id: &str) -> Option<Evidence> {
    if in_flatpak {
        return Some(Evidence::Marker(FLATPAK_REPLACED.into()));
    }
    (executable.parent() == Some(Path::new("/usr/bin")))
        .then(|| Evidence::Metainfo(format!("/usr/share/metainfo/{app_id}.metainfo.xml").into()))
}

impl Evidence {
    /// Whether it shows a version newer than `running`. What cannot be read shows nothing.
    fn shows_newer(&self, running: &str) -> bool {
        match self {
            Self::Marker(path) => path.exists(),
            Self::Metainfo(path) => std::fs::read_to_string(path)
                .is_ok_and(|metainfo| newest_release(&metainfo) > numbers(running)),
        }
    }
}

/// The newest release a metainfo file names.
fn newest_release(metainfo: &str) -> Option<Vec<u64>> {
    metainfo
        .split("<release ")
        .skip(1)
        .filter_map(|release| {
            let (_, version) = release.split_once("version=\"")?;
            numbers(version.split_once('"')?.0)
        })
        .max()
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Looks every few minutes for as long as the app runs, on a thread of its own because it reads
/// files, and says each time what it found: the core ignores what it already knows, and has not
/// opened yet at the first.
pub(super) fn watch(input: relm4::Sender<AppInput>) {
    let Some(evidence) = std::env::current_exe().ok().and_then(|executable| {
        let in_flatpak = Path::new(FLATPAK_INFO).exists();
        evidence(&executable, in_flatpak, crate::l10n::APP_ID)
    }) else {
        return;
    };
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_mins(5));
            let newer = evidence.shows_newer(env!("CARGO_PKG_VERSION"));
            if input.send(AppInput::NewerVersionInstalled(newer)).is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
#[path = "installed_update_tests.rs"]
mod tests;
