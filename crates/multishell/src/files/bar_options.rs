//! What a bar's switches and its view menu choose between: the change scope, the layout and the
//! rendering.

use gpui::App;
use multishell_core::model::settings::{ChangeScope, FileTabLayout, FileTabRendering};
use multishell_ui::components::segmented_control::Segment;

use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

pub(crate) trait BarOption: Copy + PartialEq + 'static {
    /// In the order a switch and a menu list them.
    const ALL: [Self; 2];

    /// What the two are a choice of.
    fn heading() -> String;
    fn name(self) -> String;
    fn chosen(cx: &App) -> Self;
    fn choose(self, cx: &mut App);
}

impl BarOption for ChangeScope {
    const ALL: [ChangeScope; 2] = [ChangeScope::Modified, ChangeScope::Branch];

    fn heading() -> String {
        t!("files-panel-change-scope")
    }

    fn name(self) -> String {
        match self {
            ChangeScope::Modified => t!("files-panel-modified"),
            ChangeScope::Branch => t!("files-panel-branch"),
        }
    }

    fn chosen(cx: &App) -> ChangeScope {
        saved_workspace(cx)
            .map(|it| it.change_scope)
            .unwrap_or_default()
    }

    fn choose(self, cx: &mut App) {
        change(cx, |store| store.set_change_scope(self));
    }
}

impl BarOption for FileTabLayout {
    const ALL: [FileTabLayout; 2] = [FileTabLayout::Unified, FileTabLayout::Split];

    fn heading() -> String {
        t!("file-layout")
    }

    fn name(self) -> String {
        match self {
            FileTabLayout::Unified => t!("file-unified"),
            FileTabLayout::Split => t!("file-split"),
        }
    }

    fn chosen(cx: &App) -> FileTabLayout {
        saved_workspace(cx)
            .map(|it| it.file_tab_layout)
            .unwrap_or_default()
    }

    fn choose(self, cx: &mut App) {
        change(cx, |store| store.set_file_tab_layout(self));
    }
}

impl BarOption for FileTabRendering {
    const ALL: [FileTabRendering; 2] = [FileTabRendering::Source, FileTabRendering::Rendered];

    fn heading() -> String {
        t!("file-rendering")
    }

    fn name(self) -> String {
        match self {
            FileTabRendering::Source => t!("file-source"),
            FileTabRendering::Rendered => t!("file-rendered"),
        }
    }

    fn chosen(cx: &App) -> FileTabRendering {
        saved_workspace(cx)
            .map(|it| it.file_tab_rendering)
            .unwrap_or_default()
    }

    fn choose(self, cx: &mut App) {
        change(cx, |store| store.set_file_tab_rendering(self));
    }
}

/// For a switch, the Files panel's included.
pub(crate) fn switch_segments<O: BarOption>(cx: &App) -> Vec<Segment> {
    let chosen = O::chosen(cx);
    O::ALL
        .into_iter()
        .map(|option| Segment {
            label: option.name().into(),
            is_chosen: option == chosen,
            on_click: Box::new(move |_, _, cx| option.choose(cx)),
        })
        .collect()
}
