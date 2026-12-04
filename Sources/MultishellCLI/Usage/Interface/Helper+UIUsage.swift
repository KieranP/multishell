extension Helper {
  static let uiUsage = """
    usage: multishell ui show board|all-terminals
    usage: multishell ui show settings [--page PAGE]
    usage: multishell ui show project-settings [PROJECT_ID] [--page PAGE]
        Open what the menu item or click opens: the Agents Dashboard, its Show
        all terminals, or the Settings window on All Projects or on a
        project, turned to PAGE as its sidebar's row would. All Projects
        has general, worktrees-new, worktrees-existing, terminal,
        agent-settings, agent-hooks, notifications, appearance,
        shortcuts-file, shortcuts-edit, shortcuts-view and
        shortcuts-terminal, and worktrees and agents open their first part.
        A project has general, worktrees, hooks-create, hooks-delete,
        hooks-environment, terminal, agents, actions and integrations.
    usage: multishell ui show pull-request|ci [WORKTREE_ID]
        Open the Files panel on the worktree's pull request or CI page, as a
        click on its row's glyph does: by default the page of the pane this
        runs in, else of the worktree in view.
        Refused where the row draws no such glyph.
    usage: multishell ui hide board|all-terminals|settings|project-settings
        Close what `ui show` opened.
    usage: multishell ui filter [TEXT]
        Filter the sidebar as typing in its field does; no TEXT clears it.
    usage: multishell ui dismiss
        Cancel the alert, dialog, sheet, quick switcher or name field on
        top, and print what went as JSON. `multishell info` lists what is up.
    usage: multishell ui menu
        List every item of the menu bar as JSON, by its titles from the bar
        down, enabled, ticked and with its keys as the menu would draw it
        now. Items macOS adds as a menu opens, such as View > Enter Full
        Screen, are left out until someone has opened it; `window
        full-screen` is that one.
    usage: multishell ui menu "TITLE > TITLE..."
    usage: multishell ui menu TITLE TITLE...
        Choose the item, as a click on it: `ui menu "View > Enable Debug
        Tools"`, or each title a word. Refused where it is greyed out.
    usage: multishell ui switcher [TEXT] [--scope SCOPE] [--next | --previous]
                                  [--choose]
        Open the quick switcher where it is shut, then, in this order, turn
        it to SCOPE (all, agents, worktrees, tabs, files or commands), type
        TEXT into its field, press an arrow, and press Return on the row
        selected. Prints its sections and rows as JSON, the selected one
        marked, or nothing once a row is chosen. `ui dismiss` closes it.

    """
}
