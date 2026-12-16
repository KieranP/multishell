//! The texts themselves, each once, under the crates it covers.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use crate::LicenceError;
use crate::linked_crates::Package;

const RULE: &str =
    "================================================================================";
const FILE_STARTS: [&str; 6] = [
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "unlicense",
];

pub(crate) fn licence_texts(crates: &[Package], licences: &Path) -> Result<String, LicenceError> {
    let mut covered: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut without_text = Vec::new();
    for package in crates {
        let texts = texts_of(package, licences)?;
        if texts.is_empty() {
            without_text.push(format!("{} {}", package.name, package.version));
        }
        for text in texts {
            let covers = covered.entry(text).or_default();
            let line = line_for(package);
            if !covers.contains(&line) {
                covers.push(line);
            }
        }
    }
    if !without_text.is_empty() {
        return Err(LicenceError::NoText(without_text));
    }
    let mut covered: Vec<(Vec<String>, String)> = covered
        .into_iter()
        .map(|(text, covers)| (covers, text))
        .collect();
    covered.sort();

    let mut written = String::from(
        "The Rust crates compiled into Multishell, each licence text once, under the\n\
         crates it covers. Each crate's source is at the address beside it.\n",
    );
    for (covers, text) in covered {
        let covers = covers.join("\n");
        let _infallible = write!(written, "\n{RULE}\n{covers}\n{RULE}\n\n{text}\n");
    }
    Ok(written)
}

fn line_for(package: &Package) -> String {
    let Package { name, version, .. } = package;
    let license = package.license.as_deref().unwrap_or("its own licence");
    let source = package
        .repository
        .clone()
        .unwrap_or_else(|| format!("https://crates.io/crates/{name}"));
    format!("{name} {version}, {license}, {source}")
}

fn texts_of(package: &Package, licences: &Path) -> Result<Vec<String>, LicenceError> {
    let mut files = Vec::new();
    for folder in package.folders() {
        files = licence_files_in(folder)?;
        if !files.is_empty() {
            break;
        }
    }
    if files.is_empty()
        && let Some(kept) = kept_text(&package.name)
    {
        files.push(licences.join(kept));
    }
    files
        .into_iter()
        .map(|file| match fs::read(&file) {
            Ok(text) => Ok(String::from_utf8_lossy(&text)
                .replace("\r\n", "\n")
                .trim_matches('\n')
                .to_owned()),
            Err(error) => Err(LicenceError::Text(file, error)),
        })
        .collect()
}

fn licence_files_in(folder: &Path) -> Result<Vec<PathBuf>, LicenceError> {
    let failed = |error| LicenceError::Text(folder.to_owned(), error);
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        let name = path
            .file_name()
            .map(|it| it.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if FILE_STARTS.iter().any(|start| name.starts_with(start)) && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The text in Licenses/ for a crate published without its own.
fn kept_text(name: &str) -> Option<String> {
    let kept = match name {
        "anyrender"
        | "anyrender_svg"
        | "anyrender_vello_cpu"
        | "debug_timer"
        | "image_filters_types"
        | "parley_web"
        | "stylo_taffy" => "blitz",
        "app_units" | "selectors" | "to_shmem" | "to_shmem_derive" => "stylo",
        "block2" | "dispatch2" | "objc-sys" => "objc2",
        "lyon_geom" | "lyon_path" => "lyon",
        "pathfinder_geometry" | "pathfinder_simd" => "pathfinder",
        "perf-event-open-sys2" | "perf-event2" => "perf-event",
        "zed-xim-ctext" | "zed-xim-parser" => "xim",
        "anes"
        | "fluent-langneg"
        | "harfrust"
        | "intl_pluralrules"
        | "mac-usernotifications"
        | "profiling"
        | "seahash"
        | "spirv"
        | "svg_fmt"
        | "taffy"
        | "void"
        | "zune-inflate" => name,
        _ if name.starts_with("blitz-") => "blitz",
        _ if name.starts_with("stylo") => "stylo",
        _ if name.starts_with("objc2") => "objc2",
        _ if name.starts_with("accesskit") => "accesskit",
        _ => return kept_grammar_text(name),
    };
    Some(format!("crates/{kept}.txt"))
}

fn kept_grammar_text(name: &str) -> Option<String> {
    let grammar = match name.strip_prefix("tree-sitter")? {
        "" => return Some("tree-sitter.txt".to_owned()),
        "-dockerfile-updated" => "dockerfile",
        "-md" => "markdown",
        "-svelte-ng" => "svelte",
        "-toml-ng" => "toml",
        "-cpp" => "cpp",
        "-html" => "html",
        "-java" => "java",
        "-json" => "json",
        "-make" => "make",
        "-ruby" => "ruby",
        "-scss" => "scss",
        "-typescript" => "typescript",
        "-xml" => "xml",
        "-zig" => "zig",
        _ => return None,
    };
    Some(format!("tree-sitter/{grammar}.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linked_crates::tests::package;

    fn crate_with(name: &str, text: Option<&str>, root: &Path) -> Package {
        let folder = root.join(name);
        fs::create_dir_all(&folder).unwrap();
        if let Some(text) = text {
            fs::write(folder.join("LICENSE-MIT"), text).unwrap();
        }
        package(name, &folder)
    }

    #[test]
    fn crates_with_one_text_share_it_whatever_their_line_endings() {
        let root = tempfile::tempdir().unwrap();
        let crates = [
            crate_with("one", Some("Be free.\nReally.\n"), root.path()),
            crate_with("two", Some("Be free.\r\nReally."), root.path()),
            crate_with("three", Some("Be careful."), root.path()),
        ];

        let texts = licence_texts(&crates, root.path()).unwrap();

        assert_eq!(texts.matches("Be free.\nReally.").count(), 1);
        assert!(texts.contains(
            "one 1.0.0, MIT, https://crates.io/crates/one\n\
             two 1.0.0, MIT, https://crates.io/crates/two\n="
        ));
        assert!(texts.contains("Be careful."));
    }

    #[test]
    fn a_crate_with_no_text_takes_the_one_kept_for_it_and_stops_the_build_without_one() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("crates")).unwrap();
        fs::write(root.path().join("crates/objc2.txt"), "Kept.").unwrap();
        let kept = crate_with("objc2-metal", None, root.path());
        let bare = crate_with("bare", None, root.path());

        let texts = licence_texts(std::slice::from_ref(&kept), root.path()).unwrap();
        let refused = licence_texts(&[kept, bare], root.path()).unwrap_err();

        assert!(texts.contains("Kept."));
        assert!(
            refused
                .to_string()
                .starts_with("no licence text ships with bare 1.0.0.")
        );
    }

    #[test]
    fn the_crates_only_linux_links_have_their_texts_kept() {
        let licences = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Licenses");
        for (name, holder) in [
            ("harfrust", "HarfBuzz developers"),
            ("perf-event-open-sys2", "free of charge"),
            ("perf-event2", "free of charge"),
            ("spirv", "Apache License"),
            ("zed-xim-ctext", "2020 Riey"),
            ("zed-xim-parser", "2020 Riey"),
        ] {
            let kept = kept_text(name).unwrap_or_else(|| panic!("{name} has no text"));
            let text = fs::read_to_string(licences.join(kept)).unwrap();
            assert!(text.contains(holder), "{name}");
        }
    }
}
