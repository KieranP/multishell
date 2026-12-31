/// Whose keys a command starts with and which keys it may take: the two
/// systems share neither; see docs/design/shortcuts.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutPlatform {
    Linux,
    Mac,
}

impl ShortcutPlatform {
    pub const CURRENT: ShortcutPlatform = if cfg!(target_os = "macos") {
        ShortcutPlatform::Mac
    } else {
        ShortcutPlatform::Linux
    };
}

impl Default for ShortcutPlatform {
    fn default() -> ShortcutPlatform {
        ShortcutPlatform::CURRENT
    }
}
