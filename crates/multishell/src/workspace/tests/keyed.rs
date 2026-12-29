use gpui::VisualTestContext;
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::layout::SplitAxis;
use multishell_terminal::config::KeybindAction;

use super::*;

pub(super) const KEY: &str = "ctrl-b";

pub(super) fn bind(keybinds: &[&str], cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        crate::terminal::change_settings_for_test(
            |settings| {
                for keybind in keybinds {
                    settings.keybinds.apply(keybind).unwrap();
                }
            },
            cx,
        );
        window.refresh();
    });
    cx.run_until_parked();
}

pub(super) struct Keyed {
    pub(super) folder: TempDir,
    pub(super) cx: VisualTestContext,
    pub(super) window: WindowHandle<Workspace>,
}

impl Keyed {
    pub(super) fn over(prepare: impl FnOnce(&mut WorkspaceStore)) -> Keyed {
        let (folder, mut store) = store_with_one_project();
        prepare(&mut store);
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
        let (cx, window) = window_over(store);
        cx.update(menus::init);
        let cx = activated(cx, window);
        Keyed { folder, cx, window }
    }

    pub(super) fn over_tabs(count: usize) -> Keyed {
        Keyed::over(|store| {
            for _ in 0..count {
                store
                    .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                    .unwrap();
            }
        })
    }

    pub(super) fn over_one_split(axes: &[SplitAxis]) -> Keyed {
        Keyed::over(|store| {
            let tab = store
                .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                .unwrap();
            for axis in axes {
                store.split_focused_pane(tab.id, *axis).unwrap();
            }
        })
    }

    pub(super) fn turn_to_settings(&mut self) -> VisualTestContext {
        self.cx.update(|_, cx| crate::settings::show(None, cx));
        self.cx.run_until_parked();
        let main = self.window.window_id();
        let settings = self.cx.update(|_, cx| {
            let mut windows = cx.windows().into_iter();
            windows.find(|it| it.window_id() != main).unwrap()
        });
        let mut in_settings = VisualTestContext::from_window(settings, &self.cx);
        in_settings.update(|window, _| window.activate_window());
        in_settings.run_until_parked();
        assert!(in_settings.update(|_, cx| crate::settings::is_in_front(cx)));
        in_settings
    }

    pub(super) fn press(&mut self, action: &str) {
        bind(&[&format!("ctrl+b={action}")], &mut self.cx);
        self.cx.simulate_keystrokes(KEY);
        self.cx.run_until_parked();
    }

    pub(super) fn let_pass(&mut self, milliseconds: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_millis(milliseconds));
        self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
    }

    pub(super) fn let_motion_end(&mut self) {
        self.let_pass(1000);
    }

    pub(super) fn can_run(&mut self, action: &str) -> bool {
        let pane = self.tab().focused_session_id;
        self.can_run_from(pane, action)
    }

    pub(super) fn can_run_from(&mut self, pane: PaneId, action: &str) -> bool {
        let Some(KeybindAction::InWindow(action)) = KeybindAction::parse(action) else {
            panic!("{action}")
        };
        self.cx
            .update(|_, cx| crate::window_keybinds::run(action, pane, cx))
    }

    pub(super) fn saved<R>(&mut self, read: impl FnOnce(&SavedWorkspace) -> R) -> R {
        self.cx.update(|_, cx| read(saved_workspace(cx).unwrap()))
    }

    pub(super) fn strip(&mut self) -> Vec<TabId> {
        self.saved(|workspace| {
            let worktree = WorktreeId::new(REPOSITORY);
            let group = workspace.focused_group(&worktree).unwrap();
            group.tab_order.clone()
        })
    }

    pub(super) fn tab(&mut self) -> TerminalTab {
        self.saved(|workspace| {
            let worktree = WorktreeId::new(REPOSITORY);
            let tab = workspace.active_tab(&worktree);
            tab.unwrap().clone()
        })
    }

    pub(super) fn shown(&mut self) -> usize {
        let (tab, strip) = (self.tab().id, self.strip());
        strip.iter().position(|id| *id == tab).unwrap()
    }

    pub(super) fn focused(&mut self) -> usize {
        let tab = self.tab();
        let panes = tab.root.session_ids();
        let focused = |id: &PaneId| *id == tab.focused_session_id;
        panes.iter().position(focused).unwrap()
    }

    pub(super) fn weights(&mut self) -> Vec<f64> {
        self.tab().root.weights_at(&[]).unwrap_or_default()
    }

    pub(super) fn has_keyboard_in_focused_pane(&mut self) -> bool {
        let pane = self.tab().focused_session_id;
        has_keyboard(self.window, pane, &mut self.cx)
    }
}
