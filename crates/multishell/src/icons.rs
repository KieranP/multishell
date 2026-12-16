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
    CheckBoxTick = "check-box-tick.svg",
    Checkmark = "checkmark.svg",
    ChevronDown = "chevron-down.svg",
    ChevronRight = "chevron-right.svg",
    ChevronUp = "chevron-up.svg",
    Close = "close.svg",
    Command = "command.svg",
    Copy = "copy.svg",
    Document = "document.svg",
    DocumentText = "document-text.svg",
    DocumentMagnifyingGlass = "document-magnifying-glass.svg",
    EllipsisCircle = "ellipsis-circle.svg",
    ExternalLink = "external-link.svg",
    FileTree = "file-tree.svg",
    Folder = "folder.svg",
    FolderPlus = "folder-plus.svg",
    Globe = "globe.svg",
    Grid = "grid.svg",
    InfoCircle = "info-circle.svg",
    Lock = "lock.svg",
    LockOutline = "lock-outline.svg",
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
    PaperPlane = "paper-plane.svg",
    Pencil = "pencil.svg",
    Play = "play.svg",
    Plus = "plus.svg",
    PlusCircle = "plus-circle.svg",
    PlusMinus = "plus-minus.svg",
    PullRequestClosed = "services/pull-request-closed.svg",
    PullRequestDraft = "services/pull-request-draft.svg",
    PullRequestDraftNotched = "services/pull-request-draft-notched.svg",
    PullRequestMerged = "services/pull-request-merged.svg",
    PullRequestOpen = "services/pull-request-open.svg",
    PullRequestOpenNotched = "services/pull-request-open-notched.svg",
    QuestionMark = "question-mark.svg",
    Refresh = "refresh.svg",
    RunCancelled = "services/run-cancelled.svg",
    RunFailed = "services/run-failed.svg",
    RunOnHold = "services/run-on-hold.svg",
    RunPassed = "services/run-passed.svg",
    RunRunning = "services/run-running.svg",
    RunUnknown = "services/run-unknown.svg",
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
    SpeechBubbleFilled = "speech-bubble-filled.svg",
    Spinner = "spinner.svg",
    SplitDown = "split-down.svg",
    SplitRight = "split-right.svg",
    Terminal = "terminal.svg",
    ThreeLines = "three-lines.svg",
    Trash = "trash.svg",
    TurnDownRight = "turn-down-right.svg",
    UpDownChevron = "up-down-chevron.svg",
    UseGlobal = "use-global.svg",
    WaitingRing = "waiting-ring.svg",
    Warning = "warning.svg",
    XCircle = "x-circle.svg",
    XCircleFill = "x-circle-fill.svg",
}

/// Before the path of an icon served in thin strokes.
const THIN: &str = "thin/";
/// Units of the icons' sixteen, for one drawn large on a page with nothing to list.
const THIN_STROKE_WIDTH: &str = "1.1";
const STROKE_WIDTH: &str = "stroke-width=\"";

impl Icon {
    pub(crate) fn thin_path(self) -> SharedString {
        format!("{THIN}{}", self.path()).into()
    }
}

fn in_thin_strokes(drawing: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(drawing);
    let mut parts = text.split(STROKE_WIDTH);
    let mut thin = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let after_width = part.find('"').and_then(|end| part.get(end..));
        thin.push_str(STROKE_WIDTH);
        thin.push_str(THIN_STROKE_WIDTH);
        thin.push_str(after_width.unwrap_or(part));
    }
    thin.into_bytes()
}

/// The terminal glyph is wider than tall, as Apple's `apple.terminal` is.
pub(crate) const TERMINAL_ASPECT_RATIO: f32 = 1.25;
/// The split glyphs' rectangle, a little wider than tall.
pub(crate) const SPLIT_ASPECT_RATIO: f32 = 1.25;

/// Every icon above and every project glyph, by the path each names.
pub(crate) struct Icons;

impl Icons {
    fn all() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
        FILES.iter().chain(PROJECT_DRAWINGS)
    }
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let (path, is_thin) = match path.strip_prefix(THIN) {
            Some(path) => (path, true),
            None => (path, false),
        };
        let drawing = Icons::all().find(|(name, _)| *name == path);
        Ok(drawing.map(|(_, bytes)| {
            if is_thin {
                Cow::Owned(in_thin_strokes(bytes))
            } else {
                Cow::Borrowed(*bytes)
            }
        }))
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
    use std::sync::Arc;

    use gpui::SvgRenderer;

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
    fn a_thin_icon_is_the_same_drawing_with_every_stroke_thinned() {
        for (icon, strokes) in [
            (Icon::ChangedDocument, ["1.4", "1.4"]),
            (Icon::MagnifyingGlass, ["1.3", "1.5"]),
        ] {
            let text = |path: &str| {
                let bytes = Icons.load(path).unwrap().unwrap();
                String::from_utf8(bytes.into_owned()).unwrap()
            };
            let thinned = strokes.iter().fold(text(icon.path()), |drawing, width| {
                drawing.replace(&format!("stroke-width=\"{width}\""), "stroke-width=\"1.1\"")
            });

            assert_eq!(text(&icon.thin_path()), thinned, "{icon:?}");
        }
    }

    #[test]
    fn a_notched_pull_request_icon_leaves_its_corner_clear_for_the_dot() {
        let renderer = SvgRenderer::new(Arc::new(Icons));
        let painted_near_corner = |icon: Icon| {
            let bytes = Icons.load(icon.path()).unwrap().unwrap();
            let image = renderer.render_single_frame(&bytes, 10.0).unwrap();
            let side = image.size(0).width.0 as usize;
            let unit = side as f32 / 16.0;
            let alphas = image.as_bytes(0).unwrap().iter().skip(3).step_by(4);
            alphas
                .enumerate()
                .filter(|(index, alpha)| {
                    let (x, y) = ((index % side) as f32, (index / side) as f32);
                    **alpha > 0 && (x / unit - 13.0).hypot(y / unit - 3.0) < 2.8
                })
                .count()
        };

        for (whole, notched) in [
            (Icon::PullRequestOpen, Icon::PullRequestOpenNotched),
            (Icon::PullRequestDraft, Icon::PullRequestDraftNotched),
        ] {
            assert!(painted_near_corner(whole) > 0, "{whole:?}");
            assert_eq!(painted_near_corner(notched), 0, "{notched:?}");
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
