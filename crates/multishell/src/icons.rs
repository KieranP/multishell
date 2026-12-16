//! The chrome's glyphs, drawn where the Swift app drew SF Symbols, embedded
//! and served to GPUI's SVG renderer, which tints each in its text colour.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use crate::project_glyphs::PROJECT_DRAWINGS;

macro_rules! icons {
    ($($variant:ident = $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Icon {
            $($variant),+
        }

        impl Icon {
            #[cfg(test)]
            const ALL: &[Icon] = &[$(Icon::$variant),+];

            pub(crate) const fn path(self) -> &'static str {
                match self {
                    $(Icon::$variant => concat!("icons/", $file)),+
                }
            }
        }

        const FILES: &[(&str, &[u8])] = &[
            $((concat!("icons/", $file), include_bytes!(concat!("../resources/icons/", $file)))),+
        ];
    };
}

icons! {
    ArrowLeft = "arrow-left.svg",
    ArrowRight = "arrow-right.svg",
    ArrowUpCircle = "arrow-up-circle.svg",
    Branch = "branch.svg",
    ChangedDocument = "changed-document.svg",
    Checkerboard = "checkerboard.svg",
    Checkmark = "checkmark.svg",
    ChevronDown = "chevron-down.svg",
    ChevronRight = "chevron-right.svg",
    ChevronUp = "chevron-up.svg",
    Close = "close.svg",
    Command = "command.svg",
    Copy = "copy.svg",
    Document = "document.svg",
    DocumentMagnifyingGlass = "document-magnifying-glass.svg",
    EllipsisCircle = "ellipsis-circle.svg",
    FileTree = "file-tree.svg",
    Folder = "folder.svg",
    FolderPlus = "folder-plus.svg",
    Globe = "globe.svg",
    Grid = "grid.svg",
    InfoCircle = "info-circle.svg",
    Lock = "lock.svg",
    MagnifyingGlass = "magnifying-glass.svg",
    MarkClaude = "marks/claude.svg",
    MarkCodex = "marks/codex.svg",
    MarkCopilot = "marks/copilot.svg",
    MarkGemini = "marks/gemini.svg",
    MarkOpenCode = "marks/opencode.svg",
    Merge = "merge.svg",
    MenuChevron = "menu-chevron.svg",
    MinusCircle = "minus-circle.svg",
    OrbitArc = "orbit-arc.svg",
    OrbitTrack = "orbit-track.svg",
    Pencil = "pencil.svg",
    Play = "play.svg",
    Plus = "plus.svg",
    PlusCircle = "plus-circle.svg",
    PlusMinus = "plus-minus.svg",
    QuestionMark = "question-mark.svg",
    Refresh = "refresh.svg",
    SettingsActions = "settings/actions.svg",
    SettingsAgents = "settings/agents.svg",
    SettingsAppearance = "settings/appearance.svg",
    SettingsGeneral = "settings/general.svg",
    SettingsHooks = "settings/hooks.svg",
    SettingsIntegrations = "settings/integrations.svg",
    SettingsNotifications = "settings/notifications.svg",
    SettingsShortcuts = "settings/shortcuts.svg",
    SettingsTerminal = "settings/terminal.svg",
    SettingsWorktrees = "settings/worktrees.svg",
    ShippingBox = "shipping-box.svg",
    SidebarRight = "sidebar-right.svg",
    Sliders = "sliders.svg",
    Sort = "sort.svg",
    SpeechBubble = "speech-bubble.svg",
    SplitDown = "split-down.svg",
    SplitRight = "split-right.svg",
    Terminal = "terminal.svg",
    ThreeLines = "three-lines.svg",
    Trash = "trash.svg",
    UpDownChevron = "up-down-chevron.svg",
    UseGlobal = "use-global.svg",
    WaitingRing = "waiting-ring.svg",
    Warning = "warning.svg",
    XCircle = "x-circle.svg",
}

/// The terminal glyph is wider than tall, as Apple's `apple.terminal` is.
pub(crate) const TERMINAL_ASPECT_RATIO: f32 = 1.25;
/// The split glyphs' rectangle, a little wider than tall.
pub(crate) const SPLIT_ASPECT_RATIO: f32 = 1.125;

/// Every icon above and every project glyph, by the path each names.
pub(crate) struct Icons;

impl Icons {
    fn all() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
        FILES.iter().chain(PROJECT_DRAWINGS)
    }
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(Icons::all()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Icons::all()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_as_an_svg_by_the_path_it_names() {
        for icon in Icon::ALL {
            let bytes = Icons.load(icon.path()).unwrap().unwrap();
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(text.starts_with("<svg"), "{icon:?}");
        }
    }

    #[test]
    fn a_path_no_icon_names_loads_nothing() {
        assert!(Icons.load("icons/missing.svg").unwrap().is_none());
    }

    #[test]
    fn the_icon_folder_lists_every_icon_and_project_glyph() {
        let drawn = Icon::ALL.len() + PROJECT_DRAWINGS.len();
        assert_eq!(Icons.list("icons/").unwrap().len(), drawn);
    }
}
