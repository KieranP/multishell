//! The keys a theme file's sections set, each spelled in the file as its
//! `name()`.

/// An enum whose every variant is a key spelled in the theme file; `listed`
/// adds `ALL`, for the keys a parse walks one by one.
macro_rules! theme_keys {
    ($(#[$meta:meta])* listed $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        theme_keys! { $(#[$meta])* $name { $($variant = $text),+ } }

        impl $name {
            pub(crate) const ALL: &[Self] = &[$(Self::$variant),+];
        }
    };
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub(crate) enum $name {
            $($variant),+
        }

        impl $name {
            pub(crate) fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }
    };
}

theme_keys! {
    /// A colour of the `terminal` section. libghostty takes no alpha, so one
    /// is dropped on all but the focus ring, which the app draws.
    listed TerminalColorKey {
        Background = "background",
        Cursor = "cursor",
        CursorText = "cursor_text",
        FocusRing = "focus_ring",
        Foreground = "foreground",
        SearchBackground = "search_background",
        SearchForeground = "search_foreground",
        SearchSelectedBackground = "search_selected_background",
        SearchSelectedForeground = "search_selected_foreground",
        SelectionBackground = "selection_background",
        SelectionForeground = "selection_foreground",
    }
}

impl TerminalColorKey {
    /// `""` sets no colour: no focus ring, and the cursor's and a selection's
    /// text left to the user's Ghostty config, else to libghostty's default.
    pub(crate) fn takes_none(self) -> bool {
        matches!(
            self,
            Self::CursorText | Self::FocusRing | Self::SelectionForeground
        )
    }
}

theme_keys! {
    /// A colour of the `file` section, which file tabs and what finds in
    /// files draw in.
    listed FileColorKey {
        Added = "added",
        AddedBackground = "added_background",
        AddedWordBackground = "added_word_background",
        Attribute = "attribute",
        Background = "background",
        Comment = "comment",
        Divider = "divider",
        FindMatch = "find_match",
        Function = "function",
        Keyword = "keyword",
        LineNumber = "line_number",
        Number = "number",
        PaddingBackground = "padding_background",
        Punctuation = "punctuation",
        Removed = "removed",
        RemovedBackground = "removed_background",
        RemovedText = "removed_text",
        RemovedWordBackground = "removed_word_background",
        SelectionBackground = "selection_background",
        String = "string",
        Text = "text",
        Type = "type",
    }
}

theme_keys! {
    /// A colour an area of the `ui` section may set; which ones it takes is
    /// `InterfaceSection::color_keys`.
    InterfaceColorKey {
        Accent = "accent",
        Added = "added",
        Background = "background",
        BlockBackground = "block_background",
        Border = "border",
        Changed = "changed",
        ChangesRequested = "changes_requested",
        Conflicts = "conflicts",
        Divider = "divider",
        Done = "done",
        Failed = "failed",
        FieldBackground = "field_background",
        FieldBorder = "field_border",
        FieldText = "field_text",
        FieldTextSecondary = "field_text_secondary",
        Fill = "fill",
        Highlight = "highlight",
        Hitch = "hitch",
        Knob = "knob",
        Merged = "merged",
        OnHold = "on_hold",
        Passed = "passed",
        Queued = "queued",
        ReadyToMerge = "ready_to_merge",
        Removed = "removed",
        Running = "running",
        Selection = "selection",
        SelectionBackground = "selection_background",
        SeriesApp = "series_app",
        SeriesChildren = "series_children",
        SeriesTerminals = "series_terminals",
        Stall = "stall",
        Text = "text",
        TextSecondary = "text_secondary",
        TextTertiary = "text_tertiary",
        Waiting = "waiting",
        Working = "working",
    }
}

theme_keys! {
    /// An area of the `ui` section: a part of the window, or colours several share.
    /// `CiRuns` is a worktree's latest CI run, `Detail` the detail with no tab in it.
    listed InterfaceSection {
        AgentsCard = "agents_card",
        AgentsColumn = "agents_column",
        AgentsPanel = "agents_panel",
        CiRuns = "ci",
        DebugInfo = "debug_info",
        Detail = "detail",
        FilesPanel = "files_panel",
        FileTab = "file_tab",
        FindBar = "find_bar",
        Git = "git",
        Header = "header",
        ProjectsPanel = "projects_panel",
        PullRequests = "pull_requests",
        QuickSwitcher = "quick_switcher",
        States = "states",
        TabBar = "tab_bar",
        TerminalTab = "terminal_tab",
    }
}

impl InterfaceSection {
    /// The colours the area takes; a key it does not list is never read, so
    /// a theme cannot set a colour nothing draws.
    pub(crate) fn color_keys(self) -> &'static [InterfaceColorKey] {
        use InterfaceColorKey::*;
        match self {
            Self::AgentsCard => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Fill,
                Highlight,
            ],
            Self::AgentsColumn => &[Background, Text, TextTertiary, Border],
            Self::AgentsPanel => &[Background, TextTertiary, Border],
            Self::CiRuns => &[Passed, Failed, Running, OnHold],
            Self::DebugInfo => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Fill,
                BlockBackground,
                SeriesApp,
                SeriesTerminals,
                SeriesChildren,
                Hitch,
                Stall,
            ],
            Self::Detail => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                BlockBackground,
            ],
            Self::FileTab | Self::FilesPanel => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Fill,
                SelectionBackground,
            ],
            Self::FindBar => &[
                Background,
                Text,
                TextSecondary,
                Border,
                Fill,
                SelectionBackground,
                FieldBackground,
                FieldText,
                FieldTextSecondary,
                FieldBorder,
            ],
            Self::Git => &[Added, Removed, Changed, Merged],
            Self::Header => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Fill,
                SelectionBackground,
                Accent,
                Highlight,
                Knob,
            ],
            Self::ProjectsPanel | Self::TabBar => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Fill,
                Selection,
                SelectionBackground,
            ],
            Self::PullRequests => &[ChangesRequested, Conflicts, Queued, ReadyToMerge],
            Self::QuickSwitcher => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                SelectionBackground,
                FieldBackground,
                FieldText,
                FieldTextSecondary,
                FieldBorder,
            ],
            Self::States => &[Working, Waiting, Done, Failed],
            Self::TerminalTab => &[
                Background,
                Text,
                TextSecondary,
                TextTertiary,
                Border,
                Divider,
                Selection,
                SelectionBackground,
            ],
        }
    }
}
