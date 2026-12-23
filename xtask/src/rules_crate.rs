//! Fails when `mailcal-rules` can reach a store, an async runtime, the network or the engine's
//! facade.
//!
//! The product's rules are called where none of those exist (a browser module, a host without a
//! database), so the crate holding them may depend on none, at any depth. One dependency added two
//! crates down is enough to break that, and a native build stays green over it.
//!
//! Read from `Cargo.lock`, so the check needs neither a fetch nor a build. The lockfile lists a
//! crate's dependencies for every target and, for a crate of this workspace, its dev-dependencies
//! too: more than any one build uses, and never less.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

use crate::{git, report::Report};

/// The crate under the rule.
const CRATE: &str = "mailcal-rules";

/// The repository the engine's crates come from, as the lockfile's `source` names it.
const ENGINE: &str = "allodia-eu/email-calendar-sync-engine";

/// The only crates of this workspace and of the engine the rules may reach. Any other one is a
/// finding, so a new engine crate is refused until it is judged here.
const ALLOWED: &[&str] = &[
    // The I/O-free model.
    "engine-core",
    // The HTML sanitiser, pure over `engine-core`.
    "engine-html",
];

/// Crates from elsewhere that bring a runtime, a store or the network. The list names what these
/// repositories use or could; the wasm32 build is what refuses the rest.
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
    let report = findings(&packages(&lock))?;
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
        let Some(package) = path.last().and_then(|name| packages.get(*name)) else {
            continue;
        };
        for name in package.dependencies.iter().map(String::as_str) {
            if !seen.insert(name) {
                continue;
            }
            let mut path = path.clone();
            path.push(name);
            let ours = packages.get(name).is_some_and(|package| package.ours);
            if REFUSED.contains(&name) || (ours && !ALLOWED.contains(&name)) {
                report.note(path.join(" -> "));
            } else {
                queue.push_back(path);
            }
        }
    }
    Ok(report)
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
    use super::{findings, packages};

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
    fn a_lockfile_without_the_crate_is_an_error_not_a_pass() {
        assert!(findings(&packages(&lock(&[("mailcal-app", "", &[])]))).is_err());
    }
}
