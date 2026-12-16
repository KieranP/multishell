//! The glyphs a project's icon can be, in Swift's groups and order, each saved
//! by its SF Symbol name and drawn by a Phosphor icon; resources/icons/projects.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::icons::Icon;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProjectGlyph {
    pub(crate) name: &'static str,
    pub(crate) path: &'static str,
}

/// What a project with no glyph is drawn as, and the way back to none.
pub(crate) const FOLDER: ProjectGlyph = ProjectGlyph {
    name: "folder",
    path: Icon::Folder.path(),
};

pub(crate) struct ProjectGlyphGroup {
    pub(crate) title: fn() -> String,
    pub(crate) glyphs: &'static [ProjectGlyph],
}

macro_rules! project_glyph_groups {
    ($($title:expr => [
        $($drawn_elsewhere:ident,)?
        $($name:literal = $file:literal,)+
    ],)+) => {
        pub(crate) const PROJECT_GLYPH_GROUPS: &[ProjectGlyphGroup] = &[$(
            ProjectGlyphGroup {
                title: $title,
                glyphs: &[
                    $($drawn_elsewhere,)?
                    $(ProjectGlyph {
                        name: $name,
                        path: concat!("icons/projects/", $file, ".svg"),
                    },)+
                ],
            },
        )+];

        pub(crate) const PROJECT_DRAWINGS: &[(&str, &[u8])] = &[$($((
            concat!("icons/projects/", $file, ".svg"),
            include_bytes!(concat!("../resources/icons/projects/", $file, ".svg")),
        ),)+)+];
    };
}

/// Every group's glyphs in one run, the folder first.
pub(crate) static OFFERED_GLYPHS: LazyLock<Vec<ProjectGlyph>> = LazyLock::new(|| {
    PROJECT_GLYPH_GROUPS
        .iter()
        .flat_map(|group| group.glyphs)
        .copied()
        .collect()
});

// The sidebar asks for a glyph per project row on every draw.
static GLYPHS_BY_NAME: LazyLock<HashMap<&'static str, ProjectGlyph>> =
    LazyLock::new(|| OFFERED_GLYPHS.iter().map(|it| (it.name, *it)).collect());

/// The glyph for a project's saved name, else the folder: for none, an emoji
/// an old build saved, or a name this build does not offer.
pub(crate) fn project_glyph(saved_name: Option<&str>) -> ProjectGlyph {
    saved_name
        .and_then(|name| GLYPHS_BY_NAME.get(name.trim()))
        .copied()
        .unwrap_or(FOLDER)
}

project_glyph_groups! {
    || t!("icon-group-files") => [
        FOLDER,
        "folder.fill" = "folder-fill",
        "folder.circle" = "folder-open",
        "folder.badge.plus" = "folder-plus",
        "folder.badge.minus" = "folder-minus",
        "folder.badge.gearshape" = "folder-star",
        "folder.badge.questionmark" = "folder-dashed",
        "folder.badge.person.crop" = "folder-user",
        "tray" = "tray",
        "tray.full" = "tray-fill",
        "tray.2" = "dresser",
        "tray.and.arrow.down" = "tray-arrow-down",
        "tray.and.arrow.up" = "tray-arrow-up",
        "archivebox" = "archive",
        "trash" = "trash",
        "doc.zipper" = "file-zip",
        "doc" = "file",
        "doc.fill" = "file-fill",
        "doc.text" = "file-text",
        "doc.richtext" = "file-doc",
        "doc.plaintext" = "file-txt",
        "doc.on.doc" = "files",
        "doc.on.clipboard" = "clipboard",
        "doc.badge.plus" = "file-plus",
        "doc.badge.clock" = "file-dashed",
        "doc.badge.gearshape" = "file-code",
        "doc.viewfinder" = "scan",
        "note.text" = "note",
        "list.bullet.clipboard" = "clipboard-text",
        "list.bullet" = "list-bullets",
        "list.number" = "list-numbers",
        "text.quote" = "quotes",
        "text.alignleft" = "text-align-left",
        "scroll" = "scroll",
        "book" = "book-open",
        "book.closed" = "book",
        "books.vertical" = "books",
        "text.book.closed" = "notebook",
        "book.pages" = "book-open-text",
        "book.and.wrench" = "book-bookmark",
        "newspaper" = "newspaper",
        "magazine" = "newspaper-clipping",
        "bookmark" = "bookmark-simple",
        "bookmark.fill" = "bookmark-simple-fill",
        "tag" = "tag",
        "tag.fill" = "tag-fill",
        "paperclip" = "paperclip",
        "square.and.arrow.down" = "download-simple",
        "square.and.arrow.up" = "export",
        "arrow.down.doc" = "file-arrow-down",
        "arrow.up.doc" = "file-arrow-up",
        "square.on.square" = "copy",
        "rectangle.stack" = "cards-three",
        "square.stack" = "cards",
    ],
    || t!("icon-group-code") => [
        "terminal" = "terminal-window",
        "terminal.fill" = "terminal-window-fill",
        "chevron.left.forwardslash.chevron.right" = "code",
        "chevron.left.slash.chevron.right" = "code-simple",
        "curlybraces" = "brackets-curly",
        "curlybraces.square" = "code-block",
        "curlybraces.square.fill" = "code-block-fill",
        "doc.text.magnifyingglass" = "file-magnifying-glass",
        "magnifyingglass" = "magnifying-glass",
        "text.magnifyingglass" = "list-magnifying-glass",
        "text.cursor" = "cursor-text",
        "function" = "function",
        "sum" = "sigma",
        "percent" = "percent",
        "x.squareroot" = "radical",
        "plus.forwardslash.minus" = "plus-minus",
        "minus.forwardslash.plus" = "math-operations",
        "number" = "hash",
        "numbersign" = "hash-straight",
        "number.square" = "number-square-one",
        "command" = "command",
        "option" = "option",
        "control" = "control",
        "keyboard" = "keyboard",
        "macwindow" = "app-window",
        "cursorarrow" = "cursor",
        "brain" = "brain",
        "brain.head.profile" = "head-circuit",
        "macwindow.on.rectangle" = "browsers",
        "macwindow.badge.plus" = "browser",
        "text.and.command.macwindow" = "textbox",
        "ladybug" = "bug-beetle",
        "ladybug.fill" = "bug-beetle-fill",
        "flask" = "flask",
        "testtube.2" = "test-tube",
        "atom" = "atom",
        "puzzlepiece" = "puzzle-piece",
        "puzzlepiece.extension" = "puzzle-piece-fill",
        "arrow.triangle.branch" = "git-branch",
        "arrow.triangle.pull" = "git-pull-request",
        "arrow.triangle.merge" = "git-merge",
        "arrow.triangle.swap" = "swap",
        "arrow.triangle.2.circlepath" = "arrows-clockwise",
        "arrow.2.squarepath" = "repeat",
        "arrow.clockwise" = "arrow-clockwise",
        "gearshape.arrow.triangle.2.circlepath" = "gear-fine",
        "checkmark.seal" = "seal-check",
        "flowchart" = "tree-structure",
        "flowchart.fill" = "tree-structure-fill",
        "point.3.connected.trianglepath.dotted" = "share-network",
        "point.3.filled.connected.trianglepath.dotted" = "share-network-fill",
        "app.dashed" = "rectangle-dashed",
        "app.connected.to.app.below.fill" = "flow-arrow",
        "square.split.2x1" = "square-split-horizontal",
        "sidebar.left" = "sidebar-simple",
        "square.split.1x2" = "square-split-vertical",
    ],
    || t!("icon-group-network") => [
        "network" = "network",
        "network.slash" = "network-slash",
        "network.badge.shield.half.filled" = "shield-chevron",
        "globe" = "globe",
        "globe.americas" = "globe-hemisphere-west",
        "globe.europe.africa" = "globe-hemisphere-east",
        "globe.asia.australia" = "globe-hemisphere-east-fill",
        "globe.central.south.asia" = "globe-hemisphere-west-fill",
        "globe.desk" = "globe-stand",
        "globe.badge.chevron.backward" = "globe-simple",
        "wifi" = "wifi-high",
        "wifi.router" = "broadcast-fill",
        "wifi.exclamationmark" = "wifi-x",
        "wifi.slash" = "wifi-slash",
        "antenna.radiowaves.left.and.right" = "cell-tower",
        "dot.radiowaves.left.and.right" = "broadcast",
        "dot.radiowaves.forward" = "contactless-payment",
        "dot.radiowaves.up.forward" = "rss",
        "personalhotspot" = "link-simple",
        "bonjour" = "asterisk-simple",
        "link" = "link",
        "link.badge.plus" = "link-simple-horizontal",
        "link.circle" = "link-fill",
        "cable.connector" = "plugs-connected",
        "cable.coaxial" = "usb",
        "airport.express" = "wifi-medium",
        "airport.extreme" = "cell-signal-full",
        "airport.extreme.tower" = "cell-tower-fill",
        "icloud" = "cloud-check",
        "icloud.and.arrow.up" = "cloud-arrow-up",
        "icloud.and.arrow.down" = "cloud-arrow-down",
        "cloud" = "cloud",
        "cloud.fill" = "cloud-fill",
        "arrow.up.arrow.down" = "arrows-down-up",
        "arrow.left.arrow.right" = "arrows-left-right",
        "arrow.up.arrow.down.circle" = "caret-circle-up-down",
        "rectangle.connected.to.line.below" = "projector-screen",
        "esim" = "sim-card-fill",
        "simcard" = "sim-card",
    ],
    || t!("icon-group-infra") => [
        "server.rack" = "hard-drives",
        "xserve" = "hard-drives-fill",
        "xserve.raid" = "rows",
        "macpro.gen3.server" = "computer-tower",
        "macstudio" = "desktop-tower-fill",
        "cylinder" = "cylinder",
        "cylinder.fill" = "cylinder-fill",
        "cylinder.split.1x2" = "database",
        "externaldrive" = "hard-drive",
        "externaldrive.fill" = "hard-drive-fill",
        "externaldrive.connected.to.line.below" = "plugs",
        "externaldrive.badge.checkmark" = "box-arrow-down",
        "externaldrive.badge.timemachine" = "clock-counter-clockwise-fill",
        "internaldrive" = "floppy-disk-back",
        "opticaldisc" = "disc",
        "opticaldiscdrive" = "vinyl-record",
        "sdcard" = "floppy-disk",
        "memorychip" = "memory",
        "cpu" = "cpu",
        "shippingbox" = "package",
        "shippingbox.fill" = "package-fill",
        "cube" = "cube",
        "cube.fill" = "cube-fill",
        "square.stack.3d.up" = "stack",
        "square.3.layers.3d" = "stack-fill",
        "square.2.layers.3d" = "stack-simple",
        "rectangle.3.group" = "layout",
        "circle.hexagongrid" = "circles-three-plus",
        "hexagon" = "hexagon",
        "powerplug" = "plug",
        "power" = "power",
        "batteryblock" = "car-battery",
        "fanblades" = "fan",
        "thermometer" = "thermometer",
        "lock.shield" = "shield-checkered",
        "checkmark.shield" = "shield-check",
        "key.radiowaves.forward" = "password",
    ],
    || t!("icon-group-data") => [
        "chart.bar" = "chart-bar",
        "chart.bar.fill" = "chart-bar-fill",
        "chart.bar.xaxis" = "chart-bar-horizontal",
        "chart.pie" = "chart-pie-slice",
        "chart.dots.scatter" = "chart-scatter",
        "chart.line.uptrend.xyaxis" = "chart-line-up",
        "chart.line.downtrend.xyaxis" = "chart-line-down",
        "chart.line.flattrend.xyaxis" = "arrow-line-right",
        "chart.xyaxis.line" = "chart-line",
        "waveform.path.ecg" = "pulse",
        "gauge" = "gauge",
        "gauge.high" = "gauge-fill",
        "gauge.low" = "speedometer-fill",
        "speedometer" = "speedometer",
        "dial.medium" = "circle-half",
        "barometer" = "compass",
        "tablecells" = "table",
        "square.grid.2x2" = "squares-four",
        "square.grid.3x3" = "grid-nine",
        "circle.grid.3x3" = "dots-nine",
        "rectangle.3.offgrid" = "kanban",
        "circle.grid.cross" = "circles-four",
        "waveform" = "waveform",
        "waveform.path" = "wave-sine",
    ],
    || t!("icon-group-tools") => [
        "hammer" = "hammer",
        "hammer.fill" = "hammer-fill",
        "wrench.and.screwdriver" = "toolbox",
        "wrench.adjustable" = "wrench",
        "screwdriver" = "screwdriver",
        "gearshape" = "gear-six",
        "gearshape.2" = "gear-six-fill",
        "gear" = "gear",
        "slider.horizontal.3" = "sliders-horizontal",
        "switch.2" = "toggle-left",
        "paintbrush" = "paint-brush-broad",
        "paintbrush.pointed" = "paint-brush",
        "paintpalette" = "palette",
        "eyedropper" = "eyedropper",
        "scissors" = "scissors",
        "pencil" = "pencil-simple",
        "highlighter" = "highlighter",
        "wand.and.stars" = "magic-wand",
        "wand.and.rays" = "magic-wand-fill",
        "gyroscope" = "planet",
        "lifepreserver" = "lifebuoy",
        "bandage" = "bandaids",
    ],
    || t!("icon-group-devices") => [
        "iphone" = "device-mobile",
        "ipad" = "device-tablet",
        "laptopcomputer" = "laptop",
        "desktopcomputer" = "desktop",
        "macpro.gen3" = "desktop-tower",
        "display" = "monitor",
        "display.2" = "devices",
        "applewatch" = "watch",
        "airpods" = "ear",
        "headphones" = "headphones",
        "computermouse" = "mouse",
        "printer" = "printer",
        "scanner" = "barcode",
        "camera" = "camera",
        "video" = "video-camera",
        "tv" = "television-simple",
        "gamecontroller" = "game-controller",
        "homepod" = "speaker-hifi-fill",
        "appletvremote.gen4" = "calculator",
        "hifispeaker" = "speaker-hifi",
    ],
    || t!("icon-group-work") => [
        "building" = "building",
        "building.2" = "buildings",
        "building.columns" = "bank",
        "house" = "house",
        "house.fill" = "house-fill",
        "storefront" = "storefront",
        "briefcase" = "briefcase",
        "graduationcap" = "graduation-cap",
        "person" = "user",
        "person.2" = "users",
        "figure.walk" = "person-simple-walk",
        "cart" = "shopping-cart",
        "bag" = "bag",
        "giftcard" = "gift",
        "creditcard" = "credit-card",
        "banknote" = "money",
        "dollarsign.circle" = "currency-circle-dollar",
        "eurosign.circle" = "currency-eur",
        "signature" = "signature",
        "envelope" = "envelope-simple",
        "envelope.open" = "envelope-simple-open",
        "bubble.left.and.bubble.right" = "chats",
        "calendar" = "calendar-blank",
    ],
    || t!("icon-group-nature") => [
        "leaf" = "leaf",
        "tree" = "tree",
        "camera.macro" = "flower-tulip",
        "drop" = "drop",
        "flame" = "flame",
        "bolt" = "lightning",
        "sun.max" = "sun",
        "sun.min" = "sun-dim",
        "sunrise" = "sun-horizon",
        "sunset" = "sun-horizon-fill",
        "moon" = "moon",
        "moon.stars" = "moon-stars",
        "sparkles" = "sparkle",
        "cloud.rain" = "cloud-rain",
        "cloud.bolt" = "cloud-lightning",
        "cloud.snow" = "cloud-snow",
        "snowflake" = "snowflake",
        "wind" = "wind",
        "tornado" = "tornado",
        "hurricane" = "hurricane",
        "water.waves" = "waves",
        "mountain.2" = "mountains",
        "microbe" = "virus",
        "allergens" = "flower",
        "carrot" = "carrot",
    ],
    || t!("icon-group-animals") => [
        "ant" = "bug",
        "tortoise" = "shrimp",
        "hare" = "rabbit",
        "bird" = "bird",
        "fish" = "fish",
        "dog" = "dog",
        "cat" = "cat",
        "lizard" = "butterfly",
        "pawprint" = "paw-print",
        "teddybear" = "baby",
    ],
    || t!("icon-group-media") => [
        "music.note" = "music-note",
        "music.mic" = "microphone-stage",
        "music.quarternote.3" = "music-notes",
        "film" = "film-strip",
        "photo" = "image",
        "photo.stack" = "images",
        "play.circle" = "play-circle",
        "speaker.wave.2" = "speaker-high",
        "mic" = "microphone",
        "theatermasks" = "mask-happy",
        "ticket" = "ticket",
        "guitars" = "guitar",
        "radio" = "radio",
        "waveform.circle" = "equalizer",
    ],
    || t!("icon-group-travel") => [
        "airplane" = "airplane",
        "car" = "car",
        "bus" = "bus",
        "tram" = "tram",
        "bicycle" = "bicycle",
        "scooter" = "scooter",
        "sailboat" = "sailboat",
        "ferry" = "boat",
        "truck.box" = "truck",
        "fuelpump" = "gas-pump",
        "road.lanes" = "road-horizon",
        "map" = "map-trifold",
        "mappin.and.ellipse" = "map-pin-area",
        "signpost.right" = "signpost",
        "location" = "navigation-arrow",
        "suitcase" = "suitcase",
        "beach.umbrella" = "umbrella",
        "tent" = "tent",
        "binoculars" = "binoculars",
        "figure.hiking" = "person-simple-hike",
    ],
    || t!("icon-group-time") => [
        "clock" = "clock",
        "alarm" = "alarm",
        "timer" = "timer",
        "stopwatch" = "timer-fill",
        "hourglass" = "hourglass",
        "calendar.badge.clock" = "calendar-dots",
        "deskclock" = "clock-fill",
        "clock.arrow.circlepath" = "clock-counter-clockwise",
        "clock.arrow.2.circlepath" = "clock-clockwise",
        "arrow.triangle.capsulepath" = "arrows-counter-clockwise",
    ],
    || t!("icon-group-symbols") => [
        "star" = "star",
        "star.fill" = "star-fill",
        "heart" = "heart",
        "heart.fill" = "heart-fill",
        "flag" = "flag",
        "flag.fill" = "flag-fill",
        "flag.checkered" = "flag-checkered",
        "bell" = "bell",
        "pin" = "push-pin",
        "mappin" = "map-pin",
        "target" = "target",
        "scope" = "crosshair",
        "triangle" = "triangle",
        "square" = "square",
        "circle" = "circle",
        "diamond" = "diamond",
        "seal" = "seal",
        "rosette" = "medal",
        "crown" = "crown",
        "trophy" = "trophy",
        "exclamationmark.triangle" = "warning",
        "lock" = "lock-simple",
        "lock.fill" = "lock-simple-fill",
        "lock.open" = "lock-simple-open",
        "key" = "key",
        "shield" = "shield",
        "shield.fill" = "shield-fill",
        "sparkle" = "star-four",
        "bolt.fill" = "lightning-fill",
        "asterisk" = "asterisk",
        "infinity" = "infinity",
        "circle.dashed" = "circle-dashed",
        "square.dashed" = "selection",
    ],
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use gpui::{AssetSource, SvgRenderer};

    use super::*;
    use crate::icons::Icons;

    #[test]
    fn only_a_name_on_the_curated_list_is_drawn_and_the_rest_draw_the_folder() {
        for name in [
            None,
            Some(""),
            Some("  "),
            Some("folder"),
            Some("not.a.symbol"),
            Some("\u{1F680}"),
        ] {
            assert_eq!(project_glyph(name), FOLDER, "{name:?}");
        }
        for name in ["hammer", " hammer "] {
            let glyph = project_glyph(Some(name));
            assert_eq!(
                (glyph.name, glyph.path),
                ("hammer", "icons/projects/hammer.svg")
            );
        }
    }

    #[test]
    fn every_glyph_swift_offers_is_offered_once_by_a_plain_name_with_a_drawing_of_its_own() {
        let names: HashSet<&str> = OFFERED_GLYPHS.iter().map(|it| it.name).collect();
        let paths: HashSet<&str> = OFFERED_GLYPHS.iter().map(|it| it.path).collect();
        assert_eq!(OFFERED_GLYPHS.len(), 387);
        assert_eq!((names.len(), paths.len()), (387, 387));
        assert!(names.iter().all(|it| it.is_ascii()));
    }

    #[test]
    fn every_glyph_is_in_one_named_group_and_the_folder_comes_first() {
        let titles: Vec<String> = PROJECT_GLYPH_GROUPS
            .iter()
            .map(|group| (group.title)())
            .collect();
        assert_eq!(
            titles,
            [
                "Files", "Code", "Network", "Infra", "Data", "Tools", "Devices", "Work", "Nature",
                "Animals", "Media", "Travel", "Time", "Symbols",
            ]
        );
        assert!(PROJECT_GLYPH_GROUPS.iter().all(|it| !it.glyphs.is_empty()));
        assert_eq!(OFFERED_GLYPHS[0], FOLDER);
    }

    #[test]
    fn every_drawing_fills_part_of_the_square_gpui_masks() {
        let renderer = SvgRenderer::new(Arc::new(Icons));
        for glyph in OFFERED_GLYPHS.iter() {
            let bytes = Icons.load(glyph.path).unwrap().unwrap();
            let image = renderer.render_single_frame(&bytes, 0.2).unwrap();
            let alphas = image.as_bytes(0).unwrap().iter().skip(3).step_by(4);
            let (painted, clear): (Vec<u8>, Vec<u8>) = alphas.partition(|alpha| **alpha > 0);
            assert!(!painted.is_empty() && !clear.is_empty(), "{}", glyph.name);
        }
    }
}
