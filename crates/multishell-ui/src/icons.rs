//! The chrome's glyphs, embedded and served to GPUI's SVG renderer, which
//! tints each in its text colour.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use crate::picker_glyphs::PICKER_DRAWINGS;
use crate::state_dot_rings;

/// An SVG by the path it is asked for.
pub(crate) type Drawing = (&'static str, &'static [u8]);

macro_rules! icons {
    ($($variant:ident = $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon {
            $($variant),+
        }

        impl Icon {
            #[cfg(test)]
            const ALL: &[Icon] = &[$(Icon::$variant),+];

            pub const fn path(self) -> &'static str {
                match self {
                    $(Icon::$variant => concat!("icons/", $file)),+
                }
            }
        }

        const FILES: &[Drawing] = &[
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
    Cross = "cross.svg",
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
    Warning = "warning.svg",
    WarningOutline = "warning-outline.svg",
    XCircle = "x-circle.svg",
    XCircleFill = "x-circle-fill.svg",
}

/// The square every icon is drawn on.
const GRID_SIDE: f32 = 16.0;
/// Before a stroke's units of the grid and the path of the icon served in it.
const IN_STROKES_OF: &str = "in-strokes-of/";
/// Units of the grid, for an icon drawn large on a page with nothing to list,
/// or beside a pane's number, where Apple's strokes are as thin.
const THIN_STROKE_WIDTH: f32 = 1.1;
const STROKE_WIDTH: &str = "stroke-width=\"";

impl Icon {
    /// The drawing's width as a share of its height.
    pub fn aspect_ratio(self) -> f32 {
        match self {
            Icon::FolderPlus => FOLDER_PLUS_ASPECT_RATIO,
            Icon::SplitDown | Icon::SplitRight => SPLIT_ASPECT_RATIO,
            Icon::Terminal => TERMINAL_ASPECT_RATIO,
            _ => 1.0,
        }
    }

    pub fn thin_path(self) -> SharedString {
        self.path_in_strokes_of(THIN_STROKE_WIDTH)
    }

    /// Every stroke `line_width` points wide where the icon is `side` tall.
    pub(crate) fn path_in_lines_of(self, line_width: f32, side: f32) -> SharedString {
        self.path_in_strokes_of(line_width * GRID_SIDE / side)
    }

    fn path_in_strokes_of(self, units: f32) -> SharedString {
        format!("{IN_STROKES_OF}{units}/{}", self.path()).into()
    }
}

/// The path of an icon and the stroke it is asked for in.
fn split_stroke(path: &str) -> Option<(f32, &str)> {
    let (units, path) = path.strip_prefix(IN_STROKES_OF)?.split_once('/')?;
    Some((units.parse().ok()?, path))
}

fn in_strokes_of(units: f32, drawing: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(drawing);
    let mut parts = text.split(STROKE_WIDTH);
    let mut redrawn = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let after_width = part.find('"').and_then(|end| part.get(end..));
        redrawn.push_str(STROKE_WIDTH);
        redrawn.push_str(&units.to_string());
        redrawn.push_str(after_width.unwrap_or(part));
    }
    redrawn.into_bytes()
}

/// The terminal glyph is wider than tall, as Apple's `apple.terminal` is.
const TERMINAL_ASPECT_RATIO: f32 = 1.25;
/// The new project folder's disc stands out past its square, as Apple's does.
const FOLDER_PLUS_ASPECT_RATIO: f32 = 17.0 / 16.0;
/// The split glyphs' rectangle, a little wider than tall.
const SPLIT_ASPECT_RATIO: f32 = 1.25;

/// Every icon above and every glyph of the icon picker's, by the path each names.
pub struct Icons;

fn every_drawing() -> impl Iterator<Item = &'static Drawing> {
    FILES.iter().chain(PICKER_DRAWINGS)
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(ring) = state_dot_rings::drawing(path) {
            return Ok(Some(Cow::Owned(ring)));
        }
        let (stroke, path) = match split_stroke(path) {
            Some((units, path)) => (Some(units), path),
            None => (None, path),
        };
        let drawing = every_drawing().find(|(name, _)| *name == path);
        Ok(drawing.map(|(_, bytes)| match stroke {
            Some(units) => Cow::Owned(in_strokes_of(units, bytes)),
            None => Cow::Borrowed(*bytes),
        }))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(every_drawing()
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
    fn an_icon_is_drawn_in_lines_as_wide_as_asked_at_its_size() {
        let path = Icon::Plus.path_in_lines_of(2.0, 8.0);
        let across_the_upright = painted_across_path(&path, 5.0);
        assert_near(
            across_the_upright[0].1 - across_the_upright[0].0,
            4.0,
            "2 pt",
        );
    }

    /// Where a level line crosses a drawing's paint, from and to, in its units.
    fn painted_across(icon: Icon, height: f32) -> Vec<(f32, f32)> {
        painted_across_path(icon.path(), height)
    }

    fn painted_across_path(path: &str, height: f32) -> Vec<(f32, f32)> {
        const PIXELS_PER_UNIT: f32 = 20.0;
        let bytes = Icons.load(path).unwrap().unwrap();
        let image = SvgRenderer::new(Arc::new(Icons))
            .render_single_frame(&bytes, PIXELS_PER_UNIT / 2.0)
            .unwrap();
        let width = image.size(0).width.0 as usize;
        assert_eq!(image.size(0).height.0 as f32, 16.0 * PIXELS_PER_UNIT);
        let alphas: Vec<u8> = image
            .as_bytes(0)
            .unwrap()
            .iter()
            .skip(3)
            .step_by(4)
            .copied()
            .collect();
        let row = (height * PIXELS_PER_UNIT) as usize * width;
        let mut start = 0;
        alphas[row..row + width]
            .chunk_by(|left, right| (*left > 127) == (*right > 127))
            .filter_map(|run| {
                let from = start;
                start += run.len();
                let units = |pixels: usize| pixels as f32 / PIXELS_PER_UNIT;
                (run[0] > 127).then(|| (units(from), units(start)))
            })
            .collect()
    }

    fn assert_near(measured: f32, expected: f32, what: &str) {
        let is_near = (measured - expected).abs() < 0.2;
        assert!(is_near, "{what} is {measured} units, not {expected}");
    }

    #[test]
    fn an_icons_shape_is_its_drawings() {
        for icon in Icon::ALL {
            let bytes = Icons.load(icon.path()).unwrap().unwrap();
            let image = SvgRenderer::new(Arc::new(Icons))
                .render_single_frame(&bytes, 10.0)
                .unwrap();
            let size = image.size(0);
            let drawn = size.width.0 as f32 / size.height.0 as f32;
            assert!(
                (icon.aspect_ratio() - drawn).abs() < 0.01,
                "{icon:?}: {drawn}"
            );
        }
    }

    #[test]
    fn the_new_project_icon_has_the_proportions_of_apples_folder_badge_plus() {
        let across_the_disc = painted_across(Icon::FolderPlus, 5.7);
        let [wall, left_of_plus, right_of_plus] = across_the_disc[..] else {
            panic!("{across_the_disc:?}");
        };
        assert_near(right_of_plus.1 - wall.0, 17.0, "the whole icon");
        assert_near(right_of_plus.1 - left_of_plus.0, 6.5, "the disc");
        assert_near(right_of_plus.0 - left_of_plus.1, 4.1, "the plus");

        let across_the_line = painted_across(Icon::FolderPlus, 6.5);
        assert_near(
            across_the_line[1].0 - across_the_line[0].1,
            0.8,
            "the gap before the line",
        );
    }

    #[test]
    fn the_folders_tab_is_as_long_as_apples() {
        let tab = painted_across(Icon::Folder, 2.1)[0];
        let wall = painted_across(Icon::Folder, 8.0)[0];
        assert_near(tab.1 - wall.0, 4.6, "the tab's top");
    }

    #[test]
    fn a_warning_outline_is_open_beside_its_mark_where_the_warning_is_filled() {
        assert_eq!(painted_across(Icon::WarningOutline, 8.0).len(), 3);
        assert_eq!(painted_across(Icon::Warning, 8.0).len(), 2);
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
    fn the_icon_folder_lists_every_icon_and_every_glyph_of_the_picker() {
        let drawn = Icon::ALL.len() + PICKER_DRAWINGS.len();
        assert_eq!(Icons.list("icons/").unwrap().len(), drawn);
        assert!(Icons.load("icons/picker/hammer.svg").unwrap().is_some());
    }
}
