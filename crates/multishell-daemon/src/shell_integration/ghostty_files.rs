//! What a program expects of a Ghostty terminal on disk: its terminfo entry,
//! and the files a startup file's line for Ghostty's own integration sources.

/// The folder `TERMINFO` names.
pub(super) const TERMINFO_FOLDER: &str = "terminfo";
/// The folder `GHOSTTY_RESOURCES_DIR` names.
pub(super) const RESOURCES_FOLDER: &str = "ghostty";
pub(super) const GHOSTTY_TERM: &str = "xterm-ghostty";

/// Compiled from the `.terminfo` beside it; Docs/develop/dependencies.md.
const ENTRY: &[u8] = include_bytes!("../../resources/terminfo/xterm-ghostty");

/// Each name in a folder for its first letter, which Linux's ncurses spells as
/// the letter and macOS's as its code.
pub(super) const TERMINFO_FILES: [(&str, &[u8]); 4] = [
    ("x/xterm-ghostty", ENTRY),
    ("78/xterm-ghostty", ENTRY),
    ("g/ghostty", ENTRY),
    ("67/ghostty", ENTRY),
];

macro_rules! resources {
    ($($name:literal),+ $(,)?) => {
        pub(super) const RESOURCE_FILES: &[(&str, &str)] = &[
            $(($name, include_str!(concat!("../../resources/ghostty/", $name)))),+
        ];
    };
}

resources! {
    "shell-integration/zsh/ghostty-integration",
    "shell-integration/bash/ghostty.bash",
    "shell-integration/fish/vendor_conf.d/ghostty-shell-integration.fish",
    "shell-integration/nushell/vendor/autoload/ghostty.nu",
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn described(database: &Path) -> Vec<String> {
        let output = Command::new("infocmp")
            .args(["-x", "-1", GHOSTTY_TERM])
            .env("TERMINFO", database)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_entry_is_the_one_its_source_compiles_to() {
        let scratch = scratch_dir("terminfo");
        let compiled = scratch.path().join("compiled");
        let kept = scratch.path().join("kept");
        for (name, entry) in TERMINFO_FILES {
            let file = kept.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, entry).unwrap();
        }
        let source = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/resources/terminfo/ghostty.terminfo"
        );
        let status = Command::new("tic")
            .args(["-x", "-o"])
            .args([compiled.as_path(), Path::new(source)])
            .status()
            .unwrap();

        assert!(status.success());
        let described_kept = described(&kept);
        assert!(described_kept.len() > 100, "{described_kept:?}");
        assert_eq!(described_kept, described(&compiled));
    }
}
