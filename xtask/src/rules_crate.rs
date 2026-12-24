//! Fails when `mailcal-rules` can reach a store, an async runtime, the network or the engine's
//! facade.
//!
//! The product's rules are called where none of those exist (a browser module, a host without a
//! database), so the crate holding them may depend on none, at any depth. One dependency added two
//! crates down is enough to break that, and a native build stays green over it.
//!
//! Read from `Cargo.lock`, so the check needs neither a fetch nor a build. The lockfile lists a
//! crate's dependencies for every target and, for a crate of this workspace, its dev-dependencies
//! and optional ones too: more than any one build uses, and never less.
//!
//! `UniFFI` is the one crate a host may ask for that the rules do without: it derives the foreign
//! interface on the types the native clients draw. The lockfile cannot say that a dependency is
//! optional, so that part is read from the crate's manifest.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

use crate::{git, report::Report};

/// The crate under the rule.
const CRATE: &str = "mailcal-rules";

/// The crate's manifest.
const MANIFEST: &str = "crates/mailcal-rules/Cargo.toml";

/// The repository the engine's crates come from, as the lockfile's `source` names it.
const ENGINE: &str = "allodia-eu/email-calendar-sync-engine";

/// What the crate may name in its manifest, for any target and in its tests. Whatever else it is
/// given is a finding until it is judged here: a build for wasm32 leaves out a dependency kept to
/// other targets, and accepts one that reaches the network through the browser.
const DIRECT: &[&str] = &[
    "base64",
    "engine-core",
    "engine-html",
    "engine-recurrence",
    "serde",
    "serde_json",
];

/// What the crate may name besides, only as an optional dependency of the build itself, and with no
/// default feature to switch it on: a build that does not ask for one compiles without it.
const OPTIONAL: &[&str] = &["uniffi"];

/// The only crates of this workspace and of the engine the rules may reach. Any other one is a
/// finding, so a new engine crate is refused until it is judged here.
const ALLOWED: &[&str] = &[
    // The I/O-free model.
    "engine-core",
    // The HTML sanitiser, pure over `engine-core`.
    "engine-html",
    // Zones and recurrence over the bundled tz database, pure over `engine-core`.
    "engine-recurrence",
];

/// Crates from elsewhere that bring a runtime, a store or the network, refused at any depth. The
/// list names what these repositories use or could, so it is no proof about a crate it does not
/// name: that is judged when the direct dependency bringing it is added to [`DIRECT`]. One of
/// [`OPTIONAL`] is refused below any other crate, where nothing makes it optional.
const REFUSED: &[&str] = &[
    "async-std",
    "hyper",
    "libsqlite3-sys",
    "mio",
    "native-tls",
    "redb",
    "reqwest",
    "ring",
    "rusqlite",
    "rustls",
    "smol",
    "socket2",
    "sqlx",
    "tokio",
    "uniffi",
];

/// Runs the check. `Ok(true)` means the rules reach none of it.
///
/// # Errors
///
/// Propagates a filesystem failure, and a lockfile that does not name the crate.
pub(crate) fn run(root: &Path) -> Result<bool, String> {
    let lock = git::read(root, "Cargo.lock")?;
    let manifest = git::read(root, MANIFEST)?;
    let mut report = findings(&packages(&lock))?;
    for finding in switched_on(&manifest) {
        report.note(finding);
    }
    if report.failed() {
        eprintln!("ERROR: {CRATE} must need no store, no runtime, no network and no facade:");
        report.emit();
        return Ok(false);
    }
    println!("OK: {CRATE} reaches no store, runtime, network or engine facade.");
    Ok(true)
}

/// One package name of the lockfile, its versions taken together.
#[derive(Debug, Default)]
struct Package {
    /// Whether it is a crate of this workspace or of the engine.
    ours: bool,
    dependencies: BTreeSet<String>,
}

fn findings(packages: &BTreeMap<String, Package>) -> Result<Report, String> {
    if !packages.contains_key(CRATE) {
        return Err(format!("Cargo.lock names no {CRATE}"));
    }
    let mut report = Report::new();
    let mut seen = BTreeSet::from([CRATE]);
    let mut queue = VecDeque::from([vec![CRATE]]);
    while let Some(path) = queue.pop_front() {
        let from = *path.last().expect("a path starts at the crate");
        let Some(package) = packages.get(from) else {
            continue;
        };
        for name in package.dependencies.iter().map(String::as_str) {
            let mut path = path.clone();
            path.push(name);
            let ours = packages.get(name).is_some_and(|package| package.ours);
            let optional = from == CRATE && OPTIONAL.contains(&name);
            let unjudged = from == CRATE && !optional && !DIRECT.contains(&name);
            let refused = !optional && REFUSED.contains(&name);
            if unjudged || refused || (ours && !ALLOWED.contains(&name)) {
                report.note(path.join(" -> "));
            } else if seen.insert(name) {
                queue.push_back(path);
            }
        }
    }
    Ok(report)
}

/// What in the crate's manifest would build one of [`OPTIONAL`] for a host that did not ask for it:
/// a dependency of any table that is not `optional`, and any default feature.
///
/// Not a TOML parser. It reads a dependency written on one line of a dependency table, and reports
/// any other spelling, so a form it does not know is a finding and never a pass.
fn switched_on(manifest: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let mut table = "";
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            table = line.trim_matches(['[', ']']);
        }
        let key = line.split(['=', '.', ' ']).next().unwrap_or_default();
        if table == "features" && key.trim_matches('"') == "default" {
            findings.push(format!(
                "{MANIFEST}: a default feature, which every host builds: `{line}`"
            ));
        }
        if !table.contains("dependencies") {
            continue;
        }
        for name in OPTIONAL {
            // The table's own name counts, for `[dependencies.uniffi]`.
            let named = line.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
            let named = named.into_iter().any(|word| word == *name);
            let optional = table == "dependencies" && key == *name;
            if named && !(optional && line.contains("optional = true")) {
                findings.push(format!(
                    "{MANIFEST}: {name} is not an optional dependency on one line of \
                     [dependencies]: `{line}`"
                ));
            }
        }
    }
    findings
}

/// The packages of a lockfile by name. Not a TOML parser: cargo writes the file, one key a line.
fn packages(lock: &str) -> BTreeMap<String, Package> {
    let mut packages: BTreeMap<String, Package> = BTreeMap::new();
    for block in lock.split("[[package]]").skip(1) {
        let value = |key: &str| {
            block
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(" = "))
                .map(|value| value.trim_matches('"'))
        };
        let Some(name) = value("name") else {
            continue;
        };
        let package = packages.entry(name.to_owned()).or_default();
        // A crate of this workspace has no source.
        package.ours |= value("source").is_none_or(|source| source.contains(ENGINE));
        let dependencies = block
            .split_once("dependencies = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map_or("", |(list, _)| list);
        package.dependencies.extend(
            dependencies
                .lines()
                // `"name"`, or `"name version"` where the lockfile holds several.
                .filter_map(|line| line.trim().trim_matches([',', '"']).split(' ').next())
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
        );
    }
    packages
}

#[cfg(test)]
mod tests {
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
        let manifest = "[features]\nserde = [\"dep:serde\"]\nuniffi = [\"dep:uniffi\"]\n\n\
                        [dependencies]\n# uniffi, for the native clients\n\
                        serde = { workspace = true, optional = true }\n\
                        uniffi = { workspace = true, optional = true }\n";
        assert_eq!(switched_on(manifest), Vec::<String>::new());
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
            assert_eq!(switched_on(manifest).len(), 1, "{manifest}");
        }
    }

    #[test]
    fn a_default_feature_fails() {
        for manifest in [
            "[features]\ndefault = [\"uniffi\"]",
            "[features]\ndefault=[\"serde\"]",
        ] {
            assert_eq!(switched_on(manifest).len(), 1, "{manifest}");
        }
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
}
