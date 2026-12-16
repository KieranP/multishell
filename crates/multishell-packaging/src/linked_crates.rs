//! Which crates of others the app and its helper link, as Cargo resolves them.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::LicenceError;

/// The packages whose binaries a bundle holds.
const SHIPPED: [&str; 2] = ["multishell", "multishell-cli"];

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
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
    targets: Vec<Target>,
}

#[derive(Clone, Debug, Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    pkg: String,
    dep_kinds: Vec<DependencyKind>,
}

#[derive(Deserialize)]
struct DependencyKind {
    /// `build` or `dev`; `None` for one compiled in.
    kind: Option<String>,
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

    /// Its code runs in the compiler, none of it in the binary.
    fn is_proc_macro(&self) -> bool {
        self.targets
            .iter()
            .any(|target| target.kind.iter().any(|kind| kind == "proc-macro"))
    }
}

/// The workspace's folder, and the crates by name.
pub(crate) fn linked_crates() -> Result<(PathBuf, Vec<Package>), LicenceError> {
    let platform = host_platform()?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let metadata = output_of(
        "cargo metadata",
        Command::new(cargo)
            .args([
                "metadata",
                "--format-version=1",
                "--locked",
                "--offline",
                "--filter-platform",
            ])
            .arg(platform)
            .arg("--manifest-path")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")),
    )?;
    let metadata: Metadata = serde_json::from_str(&metadata)?;
    Ok((metadata.workspace_root.clone(), linked_from(metadata)))
}

fn linked_from(metadata: Metadata) -> Vec<Package> {
    let packages: HashMap<&str, &Package> = metadata
        .packages
        .iter()
        .map(|it| (it.id.as_str(), it))
        .collect();
    let dependencies: HashMap<&str, &[Dependency]> = metadata
        .resolve
        .nodes
        .iter()
        .map(|it| (it.id.as_str(), it.deps.as_slice()))
        .collect();
    let mut waiting: Vec<&str> = metadata
        .packages
        .iter()
        .filter(|it| it.source.is_none() && SHIPPED.contains(&it.name.as_str()))
        .map(|it| it.id.as_str())
        .collect();
    let mut seen = HashSet::new();
    let mut linked = Vec::new();
    while let Some(id) = waiting.pop() {
        let Some(package) = packages.get(id).filter(|it| !it.is_proc_macro()) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        if package.source.is_some() {
            linked.push((*package).clone());
        }
        let compiled_in = dependencies
            .get(id)
            .copied()
            .unwrap_or_default()
            .iter()
            .filter(|it| it.dep_kinds.iter().any(|it| it.kind.is_none()));
        waiting.extend(compiled_in.map(|it| it.pkg.as_str()));
    }
    linked.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    linked
}

fn host_platform() -> Result<String, LicenceError> {
    let said = output_of("rustc", Command::new("rustc").arg("-vV"))?;
    said.lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::to_owned)
        .ok_or_else(|| LicenceError::Command("rustc", "named no host platform".to_owned()))
}

fn output_of(name: &'static str, command: &mut Command) -> Result<String, LicenceError> {
    let failed = |why: String| LicenceError::Command(name, why);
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
            targets: Vec::new(),
        }
    }

    #[test]
    fn only_what_is_compiled_in_counts_and_never_a_macro_or_what_it_alone_needs() {
        let mut packages: Vec<Package> = ["linked", "deep", "builds", "tests", "macro", "syntax"]
            .map(|name| package(name, Path::new("/")))
            .to_vec();
        packages[4].targets = vec![Target {
            kind: vec!["proc-macro".to_owned()],
        }];
        let mut app = package("multishell", Path::new("/"));
        app.source = None;
        packages.push(app);
        let resolve = serde_json::json!({ "nodes": [
            { "id": "multishell", "deps": [
                { "pkg": "linked", "dep_kinds": [{ "kind": null }, { "kind": "dev" }] },
                { "pkg": "builds", "dep_kinds": [{ "kind": "build" }] },
                { "pkg": "tests", "dep_kinds": [{ "kind": "dev" }] },
                { "pkg": "macro", "dep_kinds": [{ "kind": null }] },
            ]},
            { "id": "linked", "deps": [{ "pkg": "deep", "dep_kinds": [{ "kind": null }] }] },
            { "id": "macro", "deps": [{ "pkg": "syntax", "dep_kinds": [{ "kind": null }] }] },
        ]});

        let linked = linked_from(Metadata {
            packages,
            resolve: serde_json::from_value(resolve).unwrap(),
            workspace_root: PathBuf::new(),
        });

        let names: Vec<&str> = linked.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["deep", "linked"]);
    }
}
