//! Where this build keeps its state and its socket. A debug build has files of
//! its own, so it never answers on, or reads, the installed app's.

use std::path::{Path, PathBuf};

/// The longest variant name kept whole: `sun_path` holds 103 bytes, two of
/// them the `.b` the socket binds under.
const LONGEST_VARIANT_NAME: usize = 14;
/// Room left for a cut name once `-` and four hex digits of its hash follow.
const CUT_VARIANT_NAME: usize = 9;
/// What a user, a script and an agent type to run the helper.
pub(crate) const HELPER_NAME: &str = "multishell";

/// The state directory and this build's variant, from which every file's path follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatePaths {
    directory: PathBuf,
    variant: String,
}

impl StatePaths {
    /// This build's paths; `None` where the account has no home directory.
    pub fn for_this_build() -> Option<StatePaths> {
        Some(StatePaths::new(state_directory()?, this_build_variant()))
    }

    pub fn new(directory: PathBuf, variant: String) -> StatePaths {
        StatePaths { directory, variant }
    }

    /// This build's paths in another directory, such as the one its socket was given in.
    pub(crate) fn for_this_build_in(directory: PathBuf) -> StatePaths {
        StatePaths::new(directory, this_build_variant())
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn state_file(&self) -> PathBuf {
        self.directory.join(format!("state{}.json", self.variant))
    }

    /// The window's panel widths, per machine and kept out of the state file,
    /// as Swift kept them in its defaults.
    pub fn widths_file(&self) -> PathBuf {
        self.directory
            .join(format!("panel-widths{}.json", self.variant))
    }

    /// Where the workspace window was left, per machine as the widths are.
    pub fn window_frame_file(&self) -> PathBuf {
        self.directory
            .join(format!("window-frame{}.json", self.variant))
    }

    /// A file per worktree of its review comments, where Swift kept them.
    pub fn reviews_directory(&self) -> PathBuf {
        self.directory.join(format!("reviews{}", self.variant))
    }

    /// Pasted images and files sent to an agent, where Swift kept them.
    pub fn drops_directory(&self) -> PathBuf {
        self.directory.join(format!("drops{}", self.variant))
    }

    /// Pages written for a browser, where a sandboxed one can read them; see
    /// Docs/design/files/rendered-tabs.md.
    pub fn browser_pages_directory(&self) -> Option<PathBuf> {
        let parent = dirs::download_dir().or_else(dirs::cache_dir)?;
        Some(parent.join(self.browser_pages_name()))
    }

    fn browser_pages_name(&self) -> String {
        format!(".multishell-pages{}", self.variant)
    }

    /// What a session's shell and programs read, rewritten at each launch.
    pub fn shell_integration_directory(&self) -> PathBuf {
        self.directory
            .join(format!("shell-integration{}", self.variant))
    }

    /// Where hooks and the helper reach this host's daemon. In the state
    /// directory rather than a temporary one, so a hook finds it untold.
    pub fn socket_file(&self) -> PathBuf {
        self.directory
            .join(format!("multishell{}.sock", self.variant))
    }

    /// The path every hook line runs the helper by, a link the daemon points
    /// at its own helper as it starts, so a moved app breaks no hook.
    pub fn helper_link(&self) -> PathBuf {
        self.directory
            .join(format!("bin{}", self.variant))
            .join(HELPER_NAME)
    }

    /// What a `/usr/local/bin/multishell` the Swift build installed names; kept
    /// pointed at the helper so that tool goes on working.
    pub(crate) fn installed_tool_link(&self) -> PathBuf {
        self.directory
            .join(format!("cli{}", self.variant))
            .join(HELPER_NAME)
    }
}

/// `~/Library/Application Support/Multishell` on macOS, where the Swift build
/// kept it; `$XDG_DATA_HOME/multishell` elsewhere.
fn state_directory() -> Option<PathBuf> {
    let folder = if cfg!(target_os = "macos") {
        "Multishell"
    } else {
        "multishell"
    };
    Some(dirs::data_dir()?.join(folder))
}

/// Empty for a release. A debug build takes its name from `MULTISHELL_VARIANT`
/// as it is compiled, so the app and its helper agree.
fn this_build_variant() -> String {
    if cfg!(debug_assertions) {
        debug_variant(option_env!("MULTISHELL_VARIANT"))
    } else {
        String::new()
    }
}

/// A name cut or respelled keeps a hash of the whole, so two alike still differ.
fn debug_variant(name: Option<&str>) -> String {
    let Some(name) = name.filter(|it| !it.is_empty()) else {
        return ".debug".to_owned();
    };
    let fits = name.chars().count() <= LONGEST_VARIANT_NAME;
    if fits && name.chars().all(is_portable_name_character) {
        return format!(".debug-{name}");
    }
    let start = portable_name(name, CUT_VARIANT_NAME);
    format!(".debug-{start}-{:04x}", stable_hash(name) & 0xFFFF)
}

fn is_portable_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

/// The first `max_length` characters, each one a socket path cannot hold made `-`.
fn portable_name(text: &str, max_length: usize) -> String {
    text.chars()
        .take(max_length)
        .map(|it| {
            if is_portable_name_character(it) {
                it
            } else {
                '-'
            }
        })
        .collect()
}

/// FNV-1a of the UTF-8, the same every launch, which `std`'s hasher is not.
pub(crate) fn stable_hash(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN_PATH_BYTES: usize = 103;

    #[test]
    fn a_worktrees_debug_build_names_itself() {
        assert_eq!(debug_variant(Some("fix1")), ".debug-fix1");
        assert_eq!(debug_variant(None), ".debug");
        assert_eq!(debug_variant(Some("")), ".debug");
    }

    #[test]
    fn a_long_or_odd_worktree_name_is_cut_and_spelled_safely() {
        let longest = debug_variant(Some(&"\u{1F600}".repeat(40)));
        assert!(longest.starts_with(&format!(".debug-{}", "-".repeat(9))));
        assert_eq!(longest.chars().count(), ".debug-".len() + 14);
        assert!(debug_variant(Some("feat.two wd")).starts_with(".debug-feat-two-"));
        let socket = format!(
            "/Users/averylongusername/Library/Application Support/Multishell/multishell{longest}.sock"
        );
        assert!(socket.len() + ".b".len() <= SUN_PATH_BYTES, "{socket}");
    }

    #[test]
    fn names_that_cut_or_spell_to_the_same_start_still_get_files_of_their_own() {
        let login = debug_variant(Some("feature-auth-login"));
        let logout = debug_variant(Some("feature-auth-logout"));
        assert_ne!(login, logout);
        assert_eq!(login, ".debug-feature-a-a48e");
        assert_ne!(
            debug_variant(Some("feat.two")),
            debug_variant(Some("feat-two"))
        );
    }

    #[test]
    fn a_debug_build_keeps_its_own_state_file_and_socket() {
        let paths = StatePaths::new(PathBuf::from("/state"), debug_variant(None));
        assert_eq!(paths.state_file(), Path::new("/state/state.debug.json"));
        assert_eq!(
            paths.socket_file(),
            Path::new("/state/multishell.debug.sock")
        );
        assert_eq!(
            paths.helper_link(),
            Path::new("/state/bin.debug/multishell")
        );
    }

    #[test]
    fn a_debug_build_keeps_its_own_panel_widths_and_window_frame() {
        let debug = StatePaths::new(PathBuf::from("/state"), debug_variant(None));
        let release = StatePaths::new(PathBuf::from("/state"), String::new());
        assert_eq!(
            debug.widths_file(),
            Path::new("/state/panel-widths.debug.json")
        );
        assert_eq!(release.widths_file(), Path::new("/state/panel-widths.json"));
        assert_eq!(
            debug.window_frame_file(),
            Path::new("/state/window-frame.debug.json")
        );
        assert_eq!(
            release.window_frame_file(),
            Path::new("/state/window-frame.json")
        );
    }

    #[test]
    fn review_files_and_drops_are_in_the_folders_the_swift_build_kept_and_a_debug_builds_in_its_own()
     {
        let release = StatePaths::new(PathBuf::from("/state"), String::new());
        let debug = StatePaths::new(PathBuf::from("/state"), debug_variant(None));
        assert_eq!(release.reviews_directory(), Path::new("/state/reviews"));
        assert_eq!(debug.reviews_directory(), Path::new("/state/reviews.debug"));
        assert_eq!(release.drops_directory(), Path::new("/state/drops"));
        assert_eq!(debug.drops_directory(), Path::new("/state/drops.debug"));
    }

    #[test]
    fn a_debug_build_never_clears_a_releases_browser_pages() {
        let release = StatePaths::new(PathBuf::from("/state"), String::new());
        let debug = StatePaths::new(PathBuf::from("/state"), debug_variant(None));
        assert_eq!(release.browser_pages_name(), ".multishell-pages");
        assert_eq!(debug.browser_pages_name(), ".multishell-pages.debug");
    }

    #[test]
    fn a_debug_build_writes_its_shells_files_in_a_folder_of_its_own() {
        let release = StatePaths::new(PathBuf::from("/state"), String::new());
        let debug = StatePaths::new(PathBuf::from("/state"), debug_variant(None));
        assert_eq!(
            release.shell_integration_directory(),
            Path::new("/state/shell-integration")
        );
        assert_eq!(
            debug.shell_integration_directory(),
            Path::new("/state/shell-integration.debug")
        );
    }

    #[test]
    fn a_release_links_its_helper_where_the_swift_build_did() {
        let paths = StatePaths::new(PathBuf::from("/state"), String::new());
        assert_eq!(paths.helper_link(), Path::new("/state/bin/multishell"));
        assert_eq!(
            paths.installed_tool_link(),
            Path::new("/state/cli/multishell")
        );
    }

    #[test]
    fn a_test_build_never_takes_the_installed_apps_files() {
        let paths = StatePaths::new(PathBuf::from("/state"), this_build_variant());
        assert_ne!(paths.socket_file(), Path::new("/state/multishell.sock"));
        assert_ne!(paths.state_file(), Path::new("/state/state.json"));
        assert_ne!(paths.helper_link(), Path::new("/state/bin/multishell"));
    }
}
