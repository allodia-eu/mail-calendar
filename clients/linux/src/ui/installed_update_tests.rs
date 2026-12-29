//! When a newer version counts as installed (`docs/updates.md`): never on a guess.

use std::path::Path;

use super::{Evidence, evidence};

const APP_ID: &str = "org.example.client";

fn metainfo(versions: &[&str]) -> tempfile::NamedTempFile {
    let releases = versions
        .iter()
        .map(|version| format!("<release version=\"{version}\" date=\"2026-12-29\"/>"))
        .collect::<Vec<_>>()
        .concat();
    let file = tempfile::NamedTempFile::new().expect("a temporary file");
    std::fs::write(
        file.path(),
        format!("<component><releases>{releases}</releases></component>"),
    )
    .expect("written");
    file
}

fn shows(versions: &[&str], running: &str) -> bool {
    let file = metainfo(versions);
    Evidence::Metainfo(file.path().to_owned()).shows_newer(running)
}

#[test]
fn each_package_is_asked_what_it_leaves_and_a_snap_or_a_development_build_nothing() {
    let native = Path::new("/usr/bin/mailcal");
    assert_eq!(
        evidence(native, false, APP_ID),
        Some(Evidence::Metainfo(
            "/usr/share/metainfo/org.example.client.metainfo.xml".into()
        ))
    );
    assert_eq!(
        evidence(Path::new("/app/bin/mailcal"), true, APP_ID),
        Some(Evidence::Marker("/app/.updated".into()))
    );
    for elsewhere in [
        "/snap/mailcal/12/usr/bin/mailcal",
        "/home/a/target/debug/mailcal-linux",
    ] {
        assert_eq!(evidence(Path::new(elsewhere), false, APP_ID), None);
    }
}

#[test]
fn only_a_newer_version_on_disk_counts() {
    assert!(shows(&["0.25.0", "0.24.1"], "0.24.1"));
    assert!(shows(&["0.10.0"], "0.9.0"), "numbers, not letters");
    assert!(!shows(&["0.24.1"], "0.24.1"), "a reinstall");
    assert!(!shows(&["0.24.0"], "0.24.1"), "a downgrade");
}

#[test]
fn what_cannot_be_read_is_no_update() {
    assert!(!shows(&[], "0.24.1"));
    assert!(!shows(&["soon"], "0.24.1"));
    let gone = Evidence::Metainfo("/nonexistent/metainfo.xml".into());
    assert!(!gone.shows_newer("0.24.1"), "removed, or not readable");
}

#[test]
fn a_flatpak_is_replaced_once_its_marker_is_there() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let marker = Evidence::Marker(folder.path().join(".updated"));
    assert!(!marker.shows_newer("0.24.1"));
    std::fs::write(folder.path().join(".updated"), "").expect("written");
    assert!(marker.shows_newer("0.24.1"));
}
