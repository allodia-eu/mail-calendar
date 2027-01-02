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
//! A host may ask for what the rules do without: `UniFFI`, which derives the foreign interface on
//! the types the native clients draw, and `tsify` over `wasm-bindgen`, which declares types in
//! TypeScript for a browser host. The lockfile cannot say that a dependency is optional, so that
//! part is read from the crate's manifest.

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
const OPTIONAL: &[&str] = &["tsify", "uniffi", "wasm-bindgen"];

/// The feature lines that may name one of [`OPTIONAL`], spelled as the manifest has them.
const FEATURES: &[&str] = &[
    r#"ts = ["serde", "dep:tsify", "dep:wasm-bindgen"]"#,
    r#"uniffi = ["dep:uniffi"]"#,
];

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
/// name: that is judged when the direct dependency bringing it is added to [`DIRECT`]. `uniffi` is
/// refused below any other crate, where nothing makes it optional.
const REFUSED: &[&str] = &[
    "async-std",
    "aws-lc-rs",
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
    let packages = packages(&lock);
    let mut report = findings(&packages)?;
    for finding in switched_on(&manifest, &packages[CRATE].dependencies) {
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

/// What in the crate's manifest would build one of [`OPTIONAL`] for a host that did not ask for it.
/// `locked` holds the crate's own dependencies in the lockfile.
///
/// Not a TOML parser. A line that names one of them passes in two spellings only, a feature of
/// [`FEATURES`] and its dependency on one line of `[dependencies]` with `optional = true`; every
/// other line naming it is a finding. So is a dependency under a name nobody judged, since the
/// workspace's table may give a crate another name, any default feature, and a line this cannot
/// place in a table.
fn switched_on(manifest: &str, locked: &BTreeSet<String>) -> Vec<String> {
    let mut findings = Vec::new();
    let mut declared = BTreeSet::new();
    let mut table = String::new();
    for line in manifest.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // A `#` inside a string cuts the line short too, which can only fail a spelling below:
        // whether the line names a crate is asked of the whole of it.
        let code = line.split('#').next().unwrap_or_default().trim_end();
        let header = code.starts_with('[');
        if header {
            table = code.replace(['[', ']', '"', '\'', ' '], "");
        }
        if table.is_empty() || (header && !code.ends_with(']')) {
            findings.push(format!(
                "{MANIFEST}: a line in no table it can read: `{line}`"
            ));
            continue;
        }
        let key = code.split(['=', '.', ' ']).next().unwrap_or_default();
        let key = key.trim_matches('"');
        let named = |name: &str| {
            line.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                .any(|word| word == name)
        };

        if table == "features" && named("default") {
            findings.push(format!(
                "{MANIFEST}: a default feature, which every host builds: `{line}`"
            ));
        }
        let optional = OPTIONAL.iter().find(|name| named(name));
        if let Some(name) = optional {
            let dependency =
                table == "dependencies" && key == *name && code.contains("optional = true");
            let feature = table == "features" && FEATURES.contains(&code);
            if dependency {
                declared.insert(*name);
            } else if !feature {
                findings.push(format!(
                    "{MANIFEST}: {name} may be named by the feature judged for it and by one \
                     optional line of [dependencies]: `{line}`"
                ));
            }
        } else if table.contains("dependencies") {
            // `[dependencies.name]` names its crate in the header, and only there.
            let whole = table.ends_with("dependencies");
            let judged = if header {
                whole
            } else {
                whole && DIRECT.contains(&key)
            };
            if !judged {
                findings.push(format!(
                    "{MANIFEST}: a dependency that is not one line under a judged name: `{line}`"
                ));
            }
        }
    }
    for name in OPTIONAL {
        if locked.contains(*name) && !declared.contains(name) {
            findings.push(format!(
                "{MANIFEST}: Cargo.lock gives the crate {name}, and no optional line of \
                 [dependencies] does"
            ));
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
#[path = "rules_crate_tests.rs"]
mod tests;
