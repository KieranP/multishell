//! Each command's usage text: its forms, each under `usage: `, and what they
//! do. The Swift helper's words, cut to the forms this build answers.

pub(crate) const VERSION: &str = "\
usage: multishell --version
    Print the protocol versions this helper speaks to the app: reports
    as protocolVersion, and commands as controlProtocolVersion.
";

pub(crate) const APP: &str = "\
usage: multishell quit [--force]
    Quit the app without the confirmation, and return once it has gone.
    Refused while an agent is working, unless --force.
usage: multishell info
    Print the answering app's pid, state file and socket as JSON,
    whether its debug tools are on, its open windows, and every alert,
    dialog, sheet, quick switcher or name field up, topmost first.
";

pub(crate) const CONFIG: &str = "\
usage: multishell config global set KEY VALUE
    Change a setting, through what the Settings window does. This build
    takes themeID, a built-in theme's id such as multishell.light, and
    refuses the other keys until their settings land.
";

pub(crate) const DEBUG: &str = "\
usage: multishell debug screenshot [FILE] [--pane PANE_ID]
    Write the main window, or one pane on screen, to FILE as a PNG, or
    with no FILE to a new one under /tmp, and print its path.
";

pub(crate) const PROJECTS: &str = "\
usage: multishell projects list
    Print every project as JSON: its id, name and path.
usage: multishell projects add [PATH]
    Add the repository holding PATH, the directory this runs in by
    default, as New Project does, and print its id.
";

pub(crate) const TABS: &str = "\
usage: multishell tabs open WORKTREE_ID [--agent ID] [--prompt TEXT]
                            [-- COMMAND [ARGUMENT...]]
    Open a tab: a shell, an agent, or COMMAND through the login shell, a
    shell taking over when it quits. --prompt without --agent starts the
    project's agent, refused where none is chosen. In a worktree out of
    view it opens without switching to it. Prints the tab's and its
    pane's ids as JSON.
usage: multishell tabs select TAB_ID
    Show it, selecting its worktree first where that is out of view.
";

pub(crate) const WINDOW: &str = "\
usage: multishell window size WIDTH HEIGHT
    Size the main window in points, its top edge kept. Refused while it
    is minimized or in full screen.
";

pub(crate) const STATE: &str = "\
usage: multishell state <running|attention|done|error|idle> [--session ID]
                        [--cwd PATH] [--pid PID] [--message TEXT]
                        [--agent ID] [--shell true]
    Report a state for the terminal this runs in, to the app whose tab it
    is. Defaults come from the environment the app sets:
    MULTISHELL_PANE_ID, MULTISHELL_WORKTREE_PATH and MULTISHELL_SOCKET.
    The pid is sent only where --pid gives it. --agent names the agent at
    the prompt, by catalogue id, so the app can tell an agent's pane from
    a plain shell; the agents' own hooks set it. --shell says the
    injected shell integration sent this, which is what may take back
    the mark a command put on a pane; nothing else sets it.
";

pub(crate) const SHELL_REPORTS: &str = "\
usage: multishell command-started [--pid N] [--command WORD]
    Report that a foreground command has started (running). For a shell
    preexec hook; pass the shell's pid so the state clears if the shell
    exits without a prompt. --command names the program it runs, its
    first word without a path.
usage: multishell command-finished --exit N [--duration S]
    Report that it finished: done when N is 0 or a signal, failed
    otherwise. For a shell precmd hook; a short duration posts no
    notification.
usage: multishell relay [--pid N]
    Read `command-started PID WORD` and `command-finished EXIT SECONDS`
    lines from stdin until it closes or process N exits, reporting each
    as the two commands above do. One per bash shell, whose pid is N, so
    a command costs no process launch.
";
