//! The texts themselves, each once, under the crates it covers.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use crate::LicenceError;
use crate::linked_crates::Package;

const RULE: &str =
    "================================================================================";
const TERMS_STARTS: [&str; 4] = ["license", "licence", "copying", "unlicense"];
/// Collected too, but neither says on what terms a crate may be used.
const NOTICE_STARTS: [&str; 2] = ["copyright", "notice"];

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
        return Err(LicenceError::CratesWithoutText(without_text));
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

/// None where nothing says the crate's terms, whatever notices it has.
fn texts_of(package: &Package, licences: &Path) -> Result<Vec<String>, LicenceError> {
    let mut files = Vec::new();
    for folder in package.folders() {
        files.extend(licence_files_in(folder)?);
        if files.iter().any(|file| states_terms(file)) {
            break;
        }
    }
    if !files.iter().any(|file| states_terms(file)) {
        let Some(kept) = kept_text(&package.name, licences) else {
            return Ok(Vec::new());
        };
        files.push(kept);
    }
    files
        .into_iter()
        .map(|file| match fs::read(&file) {
            Ok(text) => Ok(String::from_utf8_lossy(&text)
                .replace("\r\n", "\n")
                .trim_matches('\n')
                .to_owned()),
            Err(error) => Err(LicenceError::UnreadableFile(file, error)),
        })
        .collect()
}

fn licence_files_in(folder: &Path) -> Result<Vec<PathBuf>, LicenceError> {
    let failed = |error| LicenceError::UnreadableFile(folder.to_owned(), error);
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if (states_terms(&path) || name_starts_with_one_of(&NOTICE_STARTS, &path)) && path.is_file()
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn states_terms(file: &Path) -> bool {
    name_starts_with_one_of(&TERMS_STARTS, file)
}

fn name_starts_with_one_of(starts: &[&str], file: &Path) -> bool {
    let name = file
        .file_name()
        .map(|it| it.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    starts.iter().any(|start| name.starts_with(start))
}

/// The text in `licences` for a crate published without its own.
fn kept_text(name: &str, licences: &Path) -> Option<PathBuf> {
    let kept = licences.join(format!("crates/{}.txt", kept_name(name)));
    kept.is_file().then_some(kept)
}

/// The name a crate's text is kept under: its own, or one for all those of a repository.
fn kept_name(name: &str) -> &str {
    const SHARED: [(&str, &str); 8] = [
        ("accesskit", "accesskit"),
        ("block2", "objc2"),
        ("dispatch2", "objc2"),
        ("lyon_", "lyon"),
        ("objc-sys", "objc2"),
        ("objc2", "objc2"),
        ("pathfinder_", "pathfinder"),
        ("zed-xim-", "xim"),
    ];
    SHARED
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map_or(name, |(_, kept)| kept)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::linked_crates::tests::{package, packages_here};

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
        let root = scratch_dir("licence-texts");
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
        let root = scratch_dir("licence-texts");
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
        let licences = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../licenses");
        for (name, holder) in [
            ("harfrust", "HarfBuzz developers"),
            ("spirv", "Apache License"),
            ("zed-xim-ctext", "2020 Riey"),
            ("zed-xim-parser", "2020 Riey"),
        ] {
            let kept = kept_text(name, &licences).unwrap_or_else(|| panic!("{name} has no text"));
            let text = fs::read_to_string(kept).unwrap();
            assert!(text.contains(holder), "{name}");
        }
    }

    #[test]
    fn a_crate_with_only_a_notice_has_no_text_until_one_is_kept_beside_it() {
        let root = scratch_dir("licence-texts");
        let noticed = crate_with("noticed", None, root.path());
        fs::write(root.path().join("noticed/NOTICE"), "By someone.").unwrap();

        let refused = licence_texts(std::slice::from_ref(&noticed), root.path());
        fs::create_dir(root.path().join("crates")).unwrap();
        fs::write(root.path().join("crates/noticed.txt"), "Kept.").unwrap();
        let texts = licence_texts(&[noticed], root.path()).unwrap();

        assert!(matches!(refused, Err(LicenceError::CratesWithoutText(_))));
        assert!(texts.contains("By someone.") && texts.contains("Kept."));
    }

    #[test]
    fn no_text_is_kept_for_a_crate_that_is_gone_or_ships_its_own() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ships_its_own: HashMap<(String, String), bool> = packages_here()
            .into_iter()
            .map(|package| {
                let mut files = package
                    .folders()
                    .into_iter()
                    .flat_map(|folder| licence_files_in(folder).unwrap());
                let has_terms = files.any(|file| states_terms(&file));
                ((package.name, package.version), has_terms)
            })
            .collect();
        let locked = fs::read_to_string(repository.join("Cargo.lock")).unwrap();
        let locked = locked.split("[[package]]").skip(1).map(|entry| {
            let value = |key: &str| {
                let line = entry.lines().find_map(|line| line.strip_prefix(key));
                line.unwrap().trim_matches('"').to_owned()
            };
            (value("name = "), value("version = "))
        });
        let mut may_need: HashMap<String, bool> = HashMap::new();
        for package in locked {
            let kept = kept_name(&package.0).to_owned();
            *may_need.entry(kept).or_default() |= ships_its_own.get(&package) != Some(&true);
        }

        for kept in fs::read_dir(repository.join("licenses/crates")).unwrap() {
            let name = kept.unwrap().file_name().into_string().unwrap();
            let is_needed = may_need.get(name.trim_end_matches(".txt"));
            assert_eq!(is_needed, Some(&true), "{name}");
        }
    }
}
