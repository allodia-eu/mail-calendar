//! The rules crate's dependency check, over lockfiles and manifests written here.

use std::collections::BTreeSet;

use super::{findings, packages, switched_on};

/// A lockfile of `(name, source, dependencies)`.
fn lock(crates: &[(&str, &str, &[&str])]) -> String {
    let mut out = "version = 4\n".to_owned();
    for (name, source, dependencies) in crates {
        out.push_str("\n[[package]]\nname = \"");
        out.push_str(name);
        out.push_str("\"\nversion = \"0.1.0\"\n");
        if !source.is_empty() {
            out.push_str("source = \"");
            out.push_str(source);
            out.push_str("\"\n");
        }
        if !dependencies.is_empty() {
            out.push_str("dependencies = [\n");
            for dependency in *dependencies {
                out.push_str(" \"");
                out.push_str(dependency);
                out.push_str("\",\n");
            }
            out.push_str("]\n");
        }
    }
    out
}

const ENGINE: &str = "git+https://github.com/allodia-eu/email-calendar-sync-engine?rev=1#1";
const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// The crate's manifest as it should be, with one more feature and one more dependency.
fn manifest(feature: &str, dependency: &str) -> String {
    format!(
        "[features]\nuniffi = [\"dep:uniffi\"] # for the native clients\n\
         {feature}\n\n[dependencies]\n# uniffi, for the native clients\n\
         serde = {{ workspace = true, optional = true }}\n\
         uniffi = {{ workspace = true, optional = true }}\n{dependency}\n"
    )
}

/// What the manifest check finds where the lockfile gives the crate `uniffi`.
fn switched(manifest: &str) -> Vec<String> {
    switched_on(manifest, &BTreeSet::from(["uniffi".to_owned()]))
}

fn failed(lock: &str) -> bool {
    findings(&packages(lock)).unwrap().failed()
}

#[test]
fn the_pure_crates_pass_with_what_they_need() {
    assert!(!failed(&lock(&[
        ("mailcal-rules", "", &["engine-core", "engine-html"]),
        ("engine-core", ENGINE, &["serde"]),
        ("engine-html", ENGINE, &["engine-core"]),
        ("serde", REGISTRY, &[]),
    ])));
}

#[test]
fn a_direct_dependency_nobody_judged_fails() {
    // `web-sys` reaches the network through the browser and builds for wasm32.
    for name in ["web-sys", "log"] {
        assert!(
            failed(&lock(&[
                ("mailcal-rules", "", &["engine-core", name]),
                ("engine-core", ENGINE, &[]),
                (name, REGISTRY, &[]),
            ])),
            "{name}"
        );
    }
}

#[test]
fn a_dependency_kept_to_other_targets_fails() {
    // As cargo writes the lockfile for a manifest with `ureq` under
    // `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`: one list, no target.
    let lock = "version = 4\n\n[[package]]\nname = \"mailcal-rules\"\nversion = \"0.1.0\"\n\
                dependencies = [\n \"serde\",\n \"ureq\",\n]\n\n[[package]]\n\
                name = \"serde\"\nversion = \"1.0.0\"\n\n[[package]]\n\
                name = \"ureq\"\nversion = \"3.0.0\"\n";
    assert!(failed(lock));
}

#[test]
fn a_runtime_any_depth_down_fails() {
    assert!(failed(&lock(&[
        ("mailcal-rules", "", &["engine-core"]),
        ("engine-core", ENGINE, &["helper 1.0.0"]),
        ("helper", REGISTRY, &["tokio"]),
        ("tokio", REGISTRY, &[]),
    ])));
}

#[test]
fn an_engine_crate_nobody_judged_fails() {
    for name in ["engine-api", "engine-store", "engine-something-new"] {
        assert!(
            failed(&lock(&[
                ("mailcal-rules", "", &[name]),
                (name, ENGINE, &[]),
            ])),
            "{name}"
        );
    }
}

#[test]
fn the_foreign_interface_may_be_named_by_the_crate_itself() {
    assert!(!failed(&lock(&[
        ("mailcal-rules", "", &["engine-core", "uniffi"]),
        ("engine-core", ENGINE, &[]),
        ("uniffi", REGISTRY, &["uniffi_core"]),
        ("uniffi_core", REGISTRY, &[]),
    ])));
}

#[test]
fn the_foreign_interface_below_another_crate_fails() {
    // Even where the crate names it too: there, nothing makes it optional.
    for direct in [&["engine-core"][..], &["engine-core", "uniffi"]] {
        assert!(
            failed(&lock(&[
                ("mailcal-rules", "", direct),
                ("engine-core", ENGINE, &["uniffi"]),
                ("uniffi", REGISTRY, &[]),
            ])),
            "{direct:?}"
        );
    }
}

#[test]
fn a_runtime_below_the_foreign_interface_fails() {
    assert!(failed(&lock(&[
        ("mailcal-rules", "", &["uniffi"]),
        ("uniffi", REGISTRY, &["uniffi_core"]),
        ("uniffi_core", REGISTRY, &["async-compat"]),
        ("async-compat", REGISTRY, &["tokio"]),
        ("tokio", REGISTRY, &[]),
    ])));
}

#[test]
fn an_optional_foreign_interface_with_a_feature_of_its_own_passes() {
    assert_eq!(switched(&manifest("", "")), Vec::<String>::new());
}

#[test]
fn the_typescript_declarations_pass_only_as_they_were_judged() {
    let locked = BTreeSet::from(["tsify".to_owned(), "wasm-bindgen".to_owned()]);
    let feature = "ts = [\"serde\", \"dep:tsify\", \"dep:wasm-bindgen\"]";
    let entries = "tsify = { workspace = true, optional = true }\n\
                   wasm-bindgen = { workspace = true, optional = true }";
    let judged = manifest(feature, entries);
    assert_eq!(switched_on(&judged, &locked), Vec::<String>::new());

    for (case, wrong) in [
        ("another feature", judged.replace("ts = [", "serde = [")),
        (
            "a wider feature",
            judged.replace("\"serde\",", "\"serde\", \"uniffi\","),
        ),
        (
            "every host",
            judged.replace(
                "tsify = { workspace = true, optional = true }",
                "tsify.workspace = true",
            ),
        ),
        (
            "no entry",
            manifest(feature, "tsify = { workspace = true, optional = true }"),
        ),
        (
            "a third crate",
            judged.clone() + "js-sys = { workspace = true, optional = true }\n",
        ),
    ] {
        assert!(!switched_on(&wrong, &locked).is_empty(), "{case}");
    }
}

#[test]
fn a_foreign_interface_every_host_builds_fails() {
    for manifest in [
        "[dependencies]\nuniffi = { workspace = true }",
        "[dependencies]\nuniffi.workspace = true",
        "[dependencies]\nuniffi = \"1\"",
        "[dependencies]\nuniffi = { workspace = true, optional = false }",
        "[dependencies]\nffi = { package = \"uniffi\", version = \"1\" }",
        "[dependencies.uniffi]\nworkspace = true",
        "[dev-dependencies]\nuniffi = { workspace = true, optional = true }",
        "[target.'cfg(unix)'.dependencies]\nuniffi = { workspace = true }",
    ] {
        assert!(!switched(manifest).is_empty(), "{manifest}");
    }
}

#[test]
fn another_feature_that_brings_the_foreign_interface_fails() {
    for feature in [
        "serde = [\"dep:serde\", \"dep:uniffi\"]",
        "serde = [\"uniffi\"]",
        "serde = [\"uniffi/tokio\"]",
        "native = [\"uniffi\"]",
        "serde = [\n    \"dep:serde\",\n    \"dep:uniffi\",\n]",
    ] {
        assert_eq!(switched(&manifest(feature, "")).len(), 1, "{feature}");
    }
}

#[test]
fn a_line_in_no_table_the_check_can_read_fails() {
    for (before, after) in [
        ("features.default = [\"serde\"]", ""),
        ("dependencies.ffi.workspace = true", ""),
        ("", "[target.'cfg(any(unix, a = \"#\"))'.dependencies]"),
    ] {
        let odd = format!("{before}\n{}{after}\n", manifest("", ""));
        assert_eq!(switched(&odd).len(), 1, "{before}{after}");
    }
}

#[test]
fn a_dependency_under_another_name_fails() {
    // The workspace's table may say `ffi = { package = "uniffi" }`, which this manifest does
    // not show, and the lockfile holds one edge for both names.
    let renamed = manifest("", "ffi = { workspace = true }");
    assert_eq!(switched(&renamed).len(), 1);
    for table in ["dev-dependencies", "target.'cfg(unix)'.dependencies"] {
        let renamed = format!("{}[{table}]\nffi.workspace = true\n", manifest("", ""));
        assert_eq!(switched(&renamed).len(), 1, "{table}");
    }
    let renamed = format!("{}[dependencies.ffi]\n", manifest("", ""));
    assert_eq!(switched(&renamed).len(), 1);
}

#[test]
fn the_foreign_interface_without_its_optional_entry_fails() {
    let without = "[dependencies]\nserde = { workspace = true, optional = true }\n";
    assert_eq!(switched(without).len(), 1);
    assert_eq!(switched_on(without, &BTreeSet::new()), Vec::<String>::new());
}

#[test]
fn a_comment_after_a_table_header_does_not_hide_the_table() {
    for header in [
        "[features] # the switches",
        "[ features ]",
        "[\"features\"]",
    ] {
        let commented = manifest("default = [\"serde\"]", "").replace("[features]", header);
        assert_eq!(switched(&commented).len(), 1, "{header}");
    }
}

#[test]
fn a_trailing_comment_makes_nothing_optional() {
    let commented = "[dependencies]\nuniffi = { workspace = true } # optional = true\n";
    assert_eq!(switched_on(commented, &BTreeSet::new()).len(), 1);
}

#[test]
fn a_default_feature_fails() {
    for feature in ["default = []", "default=[\"serde\"]", "\"default\" = []"] {
        assert_eq!(switched(&manifest(feature, "")).len(), 1, "{feature}");
    }
    assert_ne!(
        switched(&manifest("default = [\"uniffi\"]", "")),
        [] as [String; 0]
    );
}

#[test]
fn a_crate_of_this_workspace_fails() {
    assert!(failed(&lock(&[
        ("mailcal-rules", "", &["mailcal-app"]),
        ("mailcal-app", "", &[]),
    ])));
}

#[test]
fn what_only_other_crates_reach_is_not_the_rules_concern() {
    assert!(!failed(&lock(&[
        ("mailcal-rules", "", &["engine-core"]),
        ("mailcal-app", "", &["mailcal-rules", "tokio"]),
        ("engine-core", ENGINE, &[]),
        ("tokio", REGISTRY, &[]),
    ])));
}

#[test]
fn a_store_below_an_allowed_crate_fails() {
    assert!(failed(&lock(&[
        ("mailcal-rules", "", &["engine-core", "engine-recurrence"]),
        ("engine-core", ENGINE, &[]),
        ("engine-recurrence", ENGINE, &["engine-store"]),
        ("engine-store", ENGINE, &[]),
    ])));
}

#[test]
fn a_lockfile_without_the_crate_is_an_error_not_a_pass() {
    assert!(findings(&packages(&lock(&[("mailcal-app", "", &[])]))).is_err());
}
