//! Each command's usage text: its forms, each under `usage: `, and what they
//! do.

pub(crate) const VERSION: &str = "\
usage: multishell --version
    Print the protocol versions this helper speaks to the app: reports
    as protocolVersion, and commands as controlProtocolVersion.
";

pub(crate) const APP: &str = "\
usage: multishell open
    Start the app this helper came with, or bring it forward, and return
    once it answers.
usage: multishell quit [--force]
    Quit the app without the confirmation, and return once it has gone.
    Refused while an agent is working, unless --force.
usage: multishell info
    Print the answering app's pid, state file and socket as JSON,
    whether its debug tools are on, its open windows, and every alert,
    dialog, sheet, quick switcher or name field up, topmost first.
";

pub(crate) const CONFIG: &str = "\
usage: multishell config global list
usage: multishell config global get KEY
usage: multishell config global set KEY VALUE
    Read or change a setting, through what the Settings window does.
    Keys are the state file's: autoStartAgent, defaultShell, themeID,
    notifications.done, agentFlags.claude and the rest, which list
    prints. An empty VALUE clears a setting that may be empty.
    defaultShell takes a shell's full path, login or custom.
    renameModel and renameEffort take only what renameAgentID's agent
    lists, and are cleared when it changes; renameEffort is also cleared
    by a renameModel that does not take it. shortcuts.split-right and
    the rest take keys as the state file spells them, cmd+backslash, or
    as a menu draws them, \u{2318}\\, or none; an empty VALUE is the default.
    Keys the Settings page would refuse or another command holds are
    refused.
usage: multishell config project PROJECT_ID list
usage: multishell config project PROJECT_ID get KEY
usage: multishell config project PROJECT_ID set KEY VALUE
    Read or change a project's own settings, by the state file's keys.
    VALUE null hands a key back to the global; a key that takes text
    keeps VALUE as typed, quotes and all, and any other reads it as JSON,
    so `true` and `12` mean what they say. The shared-settings trust
    answers are the app's own question to ask, and actions and their keys
    are set on the project's Actions page, which judges the keys.
";

pub(crate) const DEBUG: &str = "\
usage: multishell debug tools on|off
    Turn View > Enable Debug Tools on or off. On samples once a second;
    off drops every sample.
usage: multishell debug info show|hide
    Show Debug Info over the panes, or put the panes back. Needs the
    debug tools on.
usage: multishell debug samples [--last N]
    Print the newest N samples, 1 by default, oldest first, as JSON:
    durations in milliseconds, memory in bytes, and nothing for a figure
    the system does not give. Needs the debug tools on.
usage: multishell debug samples --follow [--last N] [--count N]
    Print each sample as it lands, one JSON object a line, after the last
    N; stop after --count of them, or at an interrupt.
usage: multishell debug samples --summary [--last N]
    Sum up the newest N samples, 60 by default: each reading's least,
    mean and most, and the CLI runs, reports, saves, file events and
    marks in them.
usage: multishell debug memory
    Print what holds the app's memory as JSON, in bytes: the app in
    parts, each tab with a live shell, and what else the app started.
    Needs the debug tools on.
usage: multishell debug git [--last N]
    Print the newest N git, gh and circleci runs, 20 by default, one by
    one: command, directory, milliseconds, peak memory, the host where it
    was not this machine, and the sample each ended in. Needs the debug
    tools on.
usage: multishell debug mark NAME
    Put NAME into the next sample's marks, to line an action up with the
    readings around it, and print that sample's number; on macOS also into
    Instruments' Points of Interest. With the debug tools off it goes to
    Instruments alone, its sample null.
usage: multishell debug log [--since SPAN] [--follow] [--plain]
    Print what the running app logged in the last SPAN, such as 30s, 5m,
    2h or 1d, 5m by default, or follow it as it comes: one JSON object a
    line, or with --plain the time and the text. It keeps the newest
    1,000 lines.
usage: multishell debug notifications
    Print the Dock badge and the banners posted this run, oldest first,
    each with the pane it is about and whether it is still up.
usage: multishell debug report PANE_ID STATE [--agent ID] [--message TEXT]
    Report STATE for the pane as an agent's hook would, and print the
    pane as it then is: the dot, banner and board follow.
usage: multishell debug screenshot [FILE] [--pane PANE_ID | --settings]
    Write the main window, one pane on screen, or the settings window to
    FILE as a PNG, or with no FILE to a new one under /tmp, and print its
    path.
usage: multishell debug scroll VIEW [--up] [--speed POINTS]
                               [--seconds SECONDS]
    Turn the wheel over the middle of VIEW, on screen: sidebar,
    files-panel, tab TAB_ID for a file or All changes tab, or pane
    PANE_ID. Goes down unless --up, at 3000 points a second for 3 seconds
    by default, 20 at most. Prints how the window's frames came: the time
    from each to the next, and the display's refreshes missed. Give the
    view more than it will scroll past, as one at its end draws the same
    frame again. Refused while the main window is covered or minimized.
    The system's pointer stays where it is.
usage: multishell debug services stand-in FILE
usage: multishell debug services stand-in -
    Answer every pull request and CI read from FILE's JSON, or standard
    input's, in place of gh and circleci, until `debug services clear` or
    the app quits, and return once the projects in view are read through
    it. The JSON holds \"pullRequests\" and \"ciRuns\", keyed as `worktrees
    show` prints them; docs/design/services/debug-stand-in.md gives the
    whole shape. A worktree matches as with the tools: its branch pushed
    to a remote whose URL names the pull request's headRepository. A
    request holds 64 KB, the JSON's quotes and newlines escaped.
usage: multishell debug services clear
    Hand back to gh and circleci, and read the projects in view again.
";

pub(crate) const BOARD: &str = "\
usage: multishell board list
    Print the Agents Dashboard as JSON, as it would draw now: its columns,
    most urgent first, and in each its cards, by pane, tab, worktree,
    agent, isAction and state. Agents' and project actions' panes are
    always there; Show all terminals adds the other shells.
";

pub(crate) const UI: &str = "\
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
    now. Linux draws no menu bar, and the items are the same there but
    for the ones macOS alone has. Items macOS adds as a menu opens, such
    as View > Enter Full Screen, are left out; `window full-screen` is
    that one.
usage: multishell ui menu \"TITLE > TITLE...\"
usage: multishell ui menu TITLE TITLE...
    Choose the item, as a click on it: `ui menu \"View > Enable Debug
    Tools\"`, or each title a word. Refused where it is greyed out.
usage: multishell ui switcher [TEXT] [--scope SCOPE] [--next | --previous]
                              [--choose]
    Open the quick switcher where it is shut, then, in this order, turn
    it to SCOPE (all, agents, worktrees, tabs, files or commands), type
    TEXT into its field, press an arrow, and press Return on the row
    selected. Prints its sections and rows as JSON, the selected one
    marked, or nothing once a row is chosen. `ui dismiss` closes it.
";

pub(crate) const SIDEBAR: &str = "\
usage: multishell sidebar list
    Print the sidebar's rows as JSON, as it draws them now: the filter's
    text, each project in order with its chevron and dot, and under an
    open one its worktrees in the project's order, with their dots and
    counts, and the pane rows under the one in view.
";

pub(crate) const FILES: &str = "\
usage: multishell files list
    Print the Files panel's list as JSON, as it draws it now: the
    worktree, files or git, the filter, whether git's list is still
    being read, and each row with its depth, change and line counts.
    Refused while the panel is shut or shows Search, Review, a pull request
    or a CI page (`ui menu \"View > Files Pane\"` opens it), and while the main
    window is closed, covered or minimized, as the panel reads nothing
    then.
usage: multishell files filter [TEXT]
    Filter the list as typing in its field does; no TEXT clears it.
    Prints the list.
usage: multishell files expand|collapse PATH
    Open or close the folder at PATH in the list, as its chevron does,
    and print the list. PATH is the row's, as `files list` prints it.
usage: multishell files search TEXT [--case] [--word] [--regex] [--paths SPECS]
    Search the files git tracks or would add in the worktree in view, as
    the panel's Search page does, and print what it found as JSON once git
    has answered: each file and its matching lines. It stops past 5,000
    matches, though a first line holding more is kept whole. --case matches
    case, --word whole words, --regex reads TEXT as a POSIX extended
    expression. --paths takes git pathspecs split at spaces; one starting !
    leaves its paths out. A TEXT starting with - goes last, after --:
    `files search --case -- -x`.
";

pub(crate) const REVIEW: &str = "\
usage: multishell review list [--worktree WORKTREE_ID]
    Print the worktree's review comments as JSON, in the order Send
    writes them: each one's path, lines, state, the agent it went to
    and its text. Where none is named, the worktree of the pane this runs
    in, else the one in view; the same for every review command.
usage: multishell review add PATH LINES TEXT [--removed] [--worktree WORKTREE_ID]
    Comment on LINES of PATH, inside the worktree, as the composer in its
    file tab adds one, and print the list. LINES is one number or
    FIRST-LAST, numbered by the file on disk, or with --removed by the
    committed side for lines the file no longer has. The file must be
    shown in its own tab (`tabs open-file`), not the All changes tab, in
    the main window, not covered or minimized; its lines are read again
    first, as they now are. TEXT that starts with a dash goes after --.
usage: multishell review send [--to PANE_ID] [--worktree WORKTREE_ID]
    Write the comments waiting to be sent to a file and paste a mention
    of it into the agent's prompt, as Review's Send does, then print the
    list. No newline is typed. PANE_ID is a pane with an agent in the
    worktree, working or not; where none is named, the one Review's
    picker shows. Where no worktree is named, PANE_ID's comments go.
usage: multishell review clear [--sent] [--worktree WORKTREE_ID]
    Remove every comment, or with --sent only those already sent, as
    Review's Clear sent does, and print the list.
";

pub(crate) const PR: &str = "\
usage: multishell pr send [--checks] [--threads] [--to PANE_ID]
                          [--worktree WORKTREE_ID]
    Write the items the pull request page has checked, its failing
    checks with their logs' tails and its unresolved review threads, to
    a file and paste a mention of it into the agent's prompt, as the
    page's Send does, then print how many went to which pane. No newline
    is typed. --checks sends only the checks and --threads only the
    threads; neither sends both. Failing required checks and every
    thread start checked. Where the page is not showing the worktree, or
    the app is in the background, its checks and threads are read for
    the Send.
    PANE_ID is a pane with an agent in the worktree, working or not;
    where none is named, the one the page's picker shows. Where no
    worktree is named, PANE_ID's, else that of the pane this runs in,
    else the one in view.
";

pub(crate) const CI: &str = "\
usage: multishell ci send [--to PANE_ID] [--worktree WORKTREE_ID]
    Write the failures the CI page has checked in the newest run, each
    failed job with its part of the run's report, to a file and paste a
    mention of it into the agent's prompt, as the page's Send does, then
    print how many went to which pane. No newline is typed. Every
    failure starts checked. The page reads the run's jobs only while it
    shows, so show it first with `multishell ui show ci`. PANE_ID is a
    pane with an agent in the worktree, working or not; where none is
    named, the one the page's picker shows. Where no worktree is named,
    PANE_ID's, else that of the pane this runs in, else the one in view.
";

pub(crate) const ACTIONS: &str = "\
usage: multishell actions list WORKTREE_ID
    Print the worktree's project actions as JSON, as its play button
    lists them: each one's name, state and keys, then those a
    .multishell.json not yet trusted would add.
usage: multishell actions run WORKTREE_ID NAME [--restart] [--force]
    Run one in its own tab in the worktree, in the background as `tabs
    open` does. One whose tab still runs something, its own run or what
    came after it, is refused; --restart ends that and runs it again,
    and --force does so over an agent working in its tab. Quote a NAME
    with a space in it: \"Run Migrations\".
";

pub(crate) const PROJECTS: &str = "\
usage: multishell projects list
    Print every project as JSON: its id, name and path, and the host of
    one on another machine.
usage: multishell projects add [PATH] [--host HOST]
    Add the repository holding PATH, the directory this runs in by
    default, as New Project does, and print its id. Run in a shell on
    another host, it adds the project on that host. --host HOST, as ssh
    names it, adds the one at the absolute PATH there instead.
usage: multishell projects remove PROJECT_ID [--force]
    Remove it from the sidebar, closing its tabs; nothing on disk goes.
    Refused while an agent in it is working, unless --force.
usage: multishell projects expand|collapse PROJECT_ID
    Open or close its row, as its chevron does.
usage: multishell projects expand-hidden|collapse-hidden PROJECT_ID
    Open or close its Hidden row, as that row's chevron does. Refused
    where none of its worktrees is hidden.
usage: multishell projects move PROJECT_ID --before PROJECT_ID
usage: multishell projects move PROJECT_ID --after PROJECT_ID
    Move it above or below another project, as a drag does.
usage: multishell projects refresh PROJECT_ID
    Ask git for its worktrees again, as its Refresh does, and return once
    it has answered.
usage: multishell projects fetch PROJECT_ID
    Fetch from its default remote, as its Fetch does, and return once the
    worktrees and merge badges are read again. One under way already
    answers at once.
";

pub(crate) const TABS: &str = "\
usage: multishell tabs list [WORKTREE_ID]
    Print every worktree's tabs and panes, or one's, as JSON, with each
    pane's state: what a script waits on for done.
usage: multishell tabs open WORKTREE_ID [--agent ID] [--prompt TEXT]
                            [-- COMMAND [ARGUMENT...]]
    Open a tab: a shell, an agent, or COMMAND through the login shell, a
    shell taking over when it quits. --prompt without --agent starts the
    project's agent, refused where none is chosen. In a worktree out of
    view it opens without switching to it. Prints the tab's and its
    pane's ids as JSON.
usage: multishell tabs show TAB_ID
    Print the tab as JSON: its worktree, title, state, and its pane tree,
    each split with its axis and the share each side takes, each pane on
    screen with its frame in points from the window's top left.
usage: multishell tabs select TAB_ID
    Show it, selecting its worktree first where that is out of view.
usage: multishell tabs close TAB_ID [--force]
    Refused while an agent in it is working, unless --force.
usage: multishell tabs move TAB_ID --before TAB_ID | --after TAB_ID
    Move it beside another tab of its worktree, as a drag does.
usage: multishell tabs move TAB_ID --worktree WORKTREE_ID
    Move a terminal tab to another worktree, its shells still running, as
    a drop on that worktree's row does, and show that worktree.
usage: multishell tabs move TAB_ID --new-group
    Give it a group of its own, right of the one it was in, as Move to
    New Group does. Refused for a group's only tab.
usage: multishell tabs rename TAB_ID [--] [TITLE]
    Name it; no TITLE hands the title back to the shell. A TITLE that
    starts with a dash goes after --.
usage: multishell tabs resize TAB_ID SHARE... [--at INDEX,INDEX...]
    Set the shares of a terminal tab's split, as dragging its dividers
    does: one SHARE a side, relative, so 1 2 gives the second side two
    thirds. --at names a split inside another by each child's index from
    the root, as `tabs show` nests them; without it, the outermost.
    Prints the tab as `tabs show` does.
usage: multishell tabs clear-status TAB_ID
    Clear the dots of a terminal tab's panes, as its Clear Status does.
usage: multishell tabs open-all-changes WORKTREE_ID
    Open the worktree's All changes tab, every change in one diff, as the
    Changes page's button does, and print the tab's id as JSON. One open
    already is brought to the front. In a worktree out of view it opens
    without switching to it.
usage: multishell tabs open-file WORKTREE_ID PATH
    Open the worktree's file at PATH, relative to the worktree, as a tab,
    as a click on its Files panel row does, and print the tab's id as
    JSON. A file open already is brought to the front. In a worktree out
    of view it opens without switching to it.
usage: multishell tabs step TAB_ID --next | --previous
    Move a file or All changes tab's view to the next or previous change,
    as the arrows on its bar do. The tab must be on screen, its main
    window neither covered nor minimized; refused where its arrow is
    greyed out, or a file tab shows an image or a notice in place of the
    file's lines, which has no arrows.
usage: multishell tabs find TAB_ID TEXT
usage: multishell tabs find TAB_ID --next | --previous | --close
    As `panes find`, over a file or All changes tab on screen, and print
    the tab as `tabs show` does, its find bar with the matches in all and
    which is selected, from 0. Refused as `tabs step` is; --close works
    anywhere, dropping a find kept over a hidden tab or a notice.
";

pub(crate) const PANES: &str = "\
usage: multishell panes split [--down] [--tab TAB_ID] [--agent ID] [--prompt TEXT]
                              [-- COMMAND [ARGUMENT...]]
    Split the focused pane of TAB_ID, else the pane this runs in, else
    the focused pane of the tab in view, to the right or with --down
    below, and print the new pane's id as JSON. The new pane runs a
    shell, an agent, or COMMAND through the login shell, as `tabs open`
    does. A tab out of view is split where it is; the keyboard moves to
    the new pane only in the tab in view.
usage: multishell panes select PANE_ID
    Show its tab and give it the keyboard.
usage: multishell panes close PANE_ID [--force]
    The tab goes with its last pane. Refused while its agent is working,
    unless --force.
usage: multishell panes type PANE_ID TEXT [--enter]
usage: multishell panes type PANE_ID [--enter] -- TEXT
    Type TEXT into the pane as keystrokes, not a paste, then press Return
    with --enter, so a shell runs it. The keyboard stays where it was.
    TEXT that starts with a dash goes after --. A request holds 64 KB.
usage: multishell panes paste PANE_ID TEXT
usage: multishell panes paste PANE_ID -- TEXT
    Put TEXT in as a paste, as a drop or Cmd+V does: bracketed where the
    program asked, so a newline in it waits at a prompt.
usage: multishell panes key PANE_ID KEY...
    Press each KEY in turn, as a person would: a letter, digit or key of
    US punctuation (- = [ ] ; ' , . / ` \\), a lone capital being it with
    Shift, or enter, escape, tab, backspace, delete, space, up, down,
    left, right, home, end, pageup, pagedown or f1 to f12, after any of
    ctrl-, alt-, shift- and cmd-. So `panes key PANE_ID ctrl-c` interrupts,
    `shift-1` types !, and `escape` stops an agent's turn.
usage: multishell panes show PANE_ID
    Print the pane as JSON: its tab, worktree, title, agent, whether it
    is live and focused, its state, the workers its agent has out, and
    its find bar where one is up.
usage: multishell panes read PANE_ID [--lines N] [--scrollback] [--plain]
    Print the text on its screen, or with --scrollback every line it
    keeps; --lines N prints the last N. A pane out of view reads too.
    --plain prints the text alone rather than as JSON.
usage: multishell panes wait PANE_ID --state STATE [--timeout SECONDS]
usage: multishell panes wait PANE_ID --text PATTERN [--scrollback]
                             [--timeout SECONDS]
    Return once its state is STATE (none, idle, running, attention, done
    or error), printing the pane, or once a line on its screen matches
    the regular expression PATTERN, printing the pane's id and the line.
    --scrollback first reads every line the pane keeps, then watches its
    screen. Exits 1 after SECONDS, 30 by default.
usage: multishell panes find PANE_ID TEXT
usage: multishell panes find PANE_ID --next | --previous | --close
    Open the pane's find bar on TEXT, step to the next or previous
    match, or close it, and print the bar once the scrollback has been
    read: its text, the matches in all, and which is selected, from 0 at
    the prompt. TEXT that starts with a dash goes after --.
usage: multishell panes clear-status PANE_ID
    Clear the pane's dot, as a board card's Clear Status does.
";

pub(crate) const WORKTREES: &str = "\
usage: multishell worktrees list [PROJECT_ID]
    Print every worktree, or one project's, as JSON: its id, its
    project's, its name and path.
usage: multishell worktrees add [PROJECT_ID] BRANCH [--from REF] [--existing]
                                [--agent ID] [--prompt TEXT] [--background]
    Create a worktree on a new branch, as the New Worktree sheet does,
    and print its id once it exists, however long the pre-create hook
    takes; the post-create hook runs on in its pane. With no PROJECT_ID,
    in the project holding the folder this runs in.
    --from REF   start the branch at REF rather than the default branch
    --existing   check out BRANCH, which already exists, instead
    --agent ID   start that agent in the first tab, by catalogue id
    --prompt     give the agent TEXT as its task; without --agent, the
                 project's own agent
    With neither, the first tab follows the project's create settings.
    --background leaves the view where it is: the worktree is not
                 selected and its first tab starts out of view, so
                 several adds can run at once.
usage: multishell worktrees remove WORKTREE_ID [--delete-branch]
                                   [--force-delete-branch] [--force]
    Remove it as its row's Remove does, without the dialog, to the Trash
    where the settings say. Refused while an agent in it is working, or
    while it is detached with commits no branch holds, unless --force.
    --delete-branch deletes its branch too, as git branch -d;
    --force-delete-branch deletes one holding commits no other branch has,
    as git branch -D. Neither deletes the default branch or the one the
    project's own checkout is on.
usage: multishell worktrees update WORKTREE_ID --merge|--rebase [--force]
                                   [--rewrite-pushed]
    Fetch, then merge the project's default branch into it or rebase it
    onto that branch, as Merge from and Rebase onto its base do, and
    print how it ended. Stopped on conflicts, it stays in progress and
    prints the conflicted paths, and where the project sends conflicts
    to its agent, the pane opened for them. Refused over uncommitted
    changes, which are never stashed, and while an agent in it is
    working unless --force. A rebase of a branch its remote holds is
    refused unless --rewrite-pushed; its next push then needs
    --force-with-lease, and nothing is pushed.
usage: multishell worktrees show WORKTREE_ID
    Print the worktree as `worktrees list` does, with the port a shell
    opened there now gets in MULTISHELL_PORT, and what its row shows:
    git's status counts and tooltip, read afresh (isStatusFresh false
    where that read failed), the merge badge and the branch it landed
    in, the last commit, any create or remove stage under way or failed,
    with what the hook or git said, a merge or rebase stopped there with
    its conflict count, and the step of an update from the base under way.
usage: multishell worktrees rename WORKTREE_ID [--] [NAME]
    Name its row; no NAME hands the name back to the branch.
usage: multishell worktrees select WORKTREE_ID
    Select it, as a click on its row does.
usage: multishell worktrees auto-rename WORKTREE_ID
    Start Auto Rename, as its menu item does, and return once it starts.
    `sidebar list` says while it runs and why it left the name where it
    did. Refused where the item is greyed out.
usage: multishell worktrees hide|unhide WORKTREE_ID
    Move its row into its project's Hidden section or back, as Hide
    Worktree and Show Worktree do. Refused for the project's own checkout.
usage: multishell worktrees clear-status WORKTREE_ID
    Clear the dots of all its panes, as its Clear Status does.
usage: multishell worktrees resize-groups WORKTREE_ID SHARE...
    Set its tab groups' shares of the width, left to right, as dragging
    the dividers between them does: one SHARE a group, relative.
    `tabs list` prints them as groupShares.
";

pub(crate) const WINDOW: &str = "\
usage: multishell window size WIDTH HEIGHT
    Size the main window in points, its top edge kept. Refused while it
    is minimized or in full screen.
usage: multishell window full-screen on|off
    Put the main window into full screen or take it out, as View >
    Enter Full Screen does; `info` says which it is once it lands.
    Refused while it is minimized.
usage: multishell window sidebar-width WIDTH
usage: multishell window panel-width WIDTH
    Set the sidebar's or the Files panel's width in points, as dragging
    its edge does. Refused past what the drag reaches, half the room the
    other side leaves, the sidebar's other side an open Files panel, and
    refused with no window open. A debug build keeps these apart from the
    installed app's.
";

pub(crate) const STATE: &str = "\
usage: multishell state <running|attention|done|error|idle> [--session ID]
                        [--cwd PATH] [--pid PID] [--message TEXT]
                        [--agent ID]
                        [--subagent ID --subagent-phase <started|working|ended>
                         [--subagent-type NAME] [--subagent-parent ID]
                         [--subagent-wakes false]]
                        [--new-turn true] [--shell true] [--resumes true]
                        [--out ID,ID...]
    Report a state for the terminal this runs in, to the app whose tab it
    is. Defaults come from the environment the app sets:
    MULTISHELL_PANE_ID, MULTISHELL_WORKTREE_PATH,
    MULTISHELL_SOCKET, MULTISHELL_APP_PID. The pid defaults to the
    nearest ancestor that is not a shell: the program that ran this, or
    the shell or its login when the next ancestor is the app. --agent names
    the agent at the prompt, by catalogue id, so the app can tell an
    agent's pane from a plain shell; the agents' own hooks set it.
    --subagent names a worker the agent has out, so the app can list
    it: started and ended are its ends, working a tool call inside it.
    --subagent-parent names the worker that launched it, which the app
    lists it under.
    --subagent-wakes false marks an end the agent takes no turn over,
    such as a cancelled worker's. --resumes true on a done says the
    agent takes a turn when the work it left out ends, and --out
    lists every worker still out at it, empty for none.
    --new-turn marks the prompt starting a turn, after which no worker
    of the last one is still out. --shell says the injected shell
    integration sent this, which is what may take back the mark a
    command put on a pane; nothing else sets it.
";

/// Names every agent `agent_hooks::integrations` lists, which a test checks.
pub(crate) const AGENT_HOOKS: &str = "\
usage: multishell agent-hook --agent ID [--event NAME]
    Read that agent's hook payload from stdin and report the state its
    event stands for. --event names the event for an agent whose payload
    does not, as Antigravity's does not. Always exits 0. Known agents:
    claude, codex, gemini, antigravity, copilot, opencode.
usage: multishell install-agent-hooks --agent ID [--print]
    Write the hooks into that agent's own file and print the agent and
    the file, or with --print leave it and print what a write would put
    in an empty one, as it is, to redirect into the file.
usage: multishell remove-agent-hooks --agent ID
    Take this app's hooks back out of that agent's file, leaving the rest.
";

pub(crate) const SHELL_REPORTS: &str = "\
usage: multishell command-started [--pid N] [--command WORD]
    Report that a foreground command has started (running). For a shell
    preexec hook; pass the shell's pid so the state clears if the shell
    exits without a prompt. --command names the program it runs, its
    first word without a path, which marks the pane where that program
    is an agent nobody has installed hooks for.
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

pub(crate) const DAEMON: &str = "\
usage: multishell daemon [--stdio]
    Serve this host's shells and git state to the app, which runs it over
    ssh from where it copied this build. Shells outlive the connection, and
    the daemon ends ten minutes after the last app leaves and the last shell
    exits. --stdio relays standard input and output to the daemon, starting
    it if none runs; that is what the app's ssh runs.
";
