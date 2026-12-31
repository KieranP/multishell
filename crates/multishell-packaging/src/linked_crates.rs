//! Which crates of others the app and its helper link, as Cargo resolves them.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::LicenceError;

/// The packages whose binaries a bundle holds for its own platform.
const APP_AND_HELPER: [&str; 2] = ["multishell", "multishell-cli"];
/// What it holds for a remote host's.
const HELPER: [&str; 1] = ["multishell-cli"];

const RESOLVED_AS_LOCKED: [&str; 4] = [
    "--locked",
    "--offline",
    "--manifest-path",
    concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
];

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_root: PathBuf,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Package {
    id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) license: Option<String>,
    pub(crate) repository: Option<String>,
    /// `None` for a crate of this workspace.
    source: Option<String>,
    manifest_path: PathBuf,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Compiled {
    name: String,
    version: String,
}

impl Compiled {
    /// By a line of `cargo tree`, such as `gpui v0.3.0 (*)`.
    fn named_by(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        Some(Self {
            name: words.next()?.to_owned(),
            version: words.next()?.strip_prefix('v')?.to_owned(),
        })
    }
}

impl Package {
    /// The crate's own folder, then those over it in a git checkout, where a
    /// workspace keeps one text for all its crates.
    pub(crate) fn folders(&self) -> Vec<&Path> {
        let is_git = self
            .source
            .as_deref()
            .is_some_and(|it| it.starts_with("git+"));
        let mut folders = Vec::new();
        for folder in self.manifest_path.ancestors().skip(1) {
            folders.push(folder);
            if !is_git || folder.join(".cargo-ok").exists() {
                break;
            }
        }
        folders
    }
}

/// The workspace's folder, and the crates by name: the app's and its helper's
/// here, and the helper's built for each of `helper_targets`.
pub(crate) fn linked_crates(
    helper_targets: &[String],
) -> Result<(PathBuf, Vec<Package>), LicenceError> {
    let here = host_platform()?;
    let metadata = metadata_for(&here)?;
    let mut linked = published(&metadata, &compiled_into(&here, &APP_AND_HELPER)?)?;
    for target in helper_targets {
        let compiled = compiled_into(target, &HELPER)?;
        linked.extend(published(&metadata_for(target)?, &compiled)?);
    }
    Ok((metadata.workspace_root, each_once_by_name(linked)))
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
}

fn metadata_for(platform: &str) -> Result<Metadata, LicenceError> {
    let metadata = output_of(
        "cargo metadata",
        cargo()
            .args(["metadata", "--format-version=1", "--filter-platform"])
            .arg(platform)
            .args(RESOLVED_AS_LOCKED),
    )?;
    Ok(serde_json::from_str(&metadata)?)
}

/// The crates in the binaries of `shipped`, which `cargo tree` resolves as a build does.
/// `cargo metadata` takes in what only tests turn on: docs/develop/dependencies.md.
fn compiled_into(platform: &str, shipped: &[&str]) -> Result<BTreeSet<Compiled>, LicenceError> {
    let tree = output_of(
        "cargo tree",
        cargo()
            .args(["tree", "--edges=normal,no-proc-macro", "--prefix=none"])
            .args(["--format={p}", "--target", platform])
            .args(RESOLVED_AS_LOCKED)
            .args(shipped.iter().flat_map(|package| ["--package", package])),
    )?;
    Ok(tree.lines().filter_map(Compiled::named_by).collect())
}

fn each_once_by_name(mut crates: Vec<Package>) -> Vec<Package> {
    crates.sort_by(|a, b| (&a.name, &a.version, &a.id).cmp(&(&b.name, &b.version, &b.id)));
    crates.dedup_by(|a, b| a.id == b.id);
    crates
}

/// Without the crates of this workspace, whose licence is the app's own.
fn published(
    metadata: &Metadata,
    compiled: &BTreeSet<Compiled>,
) -> Result<Vec<Package>, LicenceError> {
    let mut published = Vec::new();
    for Compiled { name, version } in compiled {
        let mut packages = metadata
            .packages
            .iter()
            .filter(|it| it.name == *name && it.version == *version)
            .peekable();
        if packages.peek().is_none() {
            let missing = format!("says nothing of {name} {version}");
            return Err(LicenceError::CommandFailed("cargo metadata", missing));
        }
        published.extend(packages.filter(|it| it.source.is_some()).cloned());
    }
    Ok(published)
}

fn host_platform() -> Result<String, LicenceError> {
    let host = output_of(
        "rustc",
        Command::new("rustc").args(["--print", "host-tuple"]),
    )?;
    Ok(host.trim().to_owned())
}

fn output_of(name: &'static str, command: &mut Command) -> Result<String, LicenceError> {
    let failed = |why: String| LicenceError::CommandFailed(name, why);
    let output = command
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(failed(said.trim().to_owned()));
    }
    String::from_utf8(output.stdout).map_err(|error| failed(error.to_string()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn package(name: &str, folder: &Path) -> Package {
        Package {
            id: name.to_owned(),
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            license: Some("MIT".to_owned()),
            repository: None,
            source: Some("registry+x".to_owned()),
            manifest_path: folder.join("Cargo.toml"),
        }
    }

    pub(crate) fn packages_here() -> Vec<Package> {
        let metadata = metadata_for(&host_platform().unwrap()).unwrap();
        let published = metadata.packages.into_iter();
        published.filter(|it| it.source.is_some()).collect()
    }

    #[test]
    fn a_crate_of_this_workspace_is_left_out_and_one_metadata_leaves_out_is_an_error() {
        let mut app = package("multishell", Path::new("/"));
        app.source = None;
        let metadata = Metadata {
            packages: vec![app, package("linked", Path::new("/"))],
            workspace_root: PathBuf::new(),
        };
        let compiled = |lines: &str| lines.lines().filter_map(Compiled::named_by).collect();
        let both = "multishell v1.0.0 (/app)\nlinked v1.0.0\nlinked v1.0.0 (*)\n";

        let linked = published(&metadata, &compiled(both)).unwrap();
        let refused = published(&metadata, &compiled("linked v2.0.0")).unwrap_err();

        assert_eq!(names(&linked), ["linked"]);
        assert_eq!(
            refused.to_string(),
            "cargo metadata: says nothing of linked 2.0.0"
        );
    }

    #[test]
    fn what_only_tests_benchmarks_or_the_compiler_run_is_not_linked() {
        let (_, linked) = linked_crates(&[]).unwrap();

        for unlinked in ["criterion", "rcgen", "serde_derive"] {
            assert!(!names(&linked).contains(&unlinked), "{unlinked}");
        }
    }

    #[test]
    fn a_crate_both_the_app_and_a_hosts_helper_link_is_listed_once() {
        let crates = ["b", "a", "b"].map(|name| package(name, Path::new("/")));

        assert_eq!(names(&each_once_by_name(crates.to_vec())), ["a", "b"]);
    }

    #[test]
    fn a_hosts_helper_links_neither_the_window_nor_what_runs_gh_and_circleci() {
        let here = host_platform().unwrap();
        let linked_of_the_apps_own = |shipped: &str| {
            let compiled = compiled_into(&here, &[shipped]).unwrap();
            ["gpui", "multishell-services"].map(|name| compiled.iter().any(|it| it.name == name))
        };

        assert_eq!(linked_of_the_apps_own("multishell"), [true, true]);
        assert_eq!(linked_of_the_apps_own("multishell-cli"), [false, false]);
    }

    fn names(crates: &[Package]) -> Vec<&str> {
        crates.iter().map(|it| it.name.as_str()).collect()
    }
}
