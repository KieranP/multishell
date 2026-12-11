action-cancel = Cancel
action-dismiss = Dismiss
action-ok = OK
action-remove-project = Remove Project…
auto-rename-agent-exited = { $agent } stopped with exit status { $status } and said nothing.
auto-rename-agent-said = { $agent } said: { $said }
auto-rename-could-not-start = { $agent } could not be started: { $reason }
auto-rename-no-name = { $agent } answered with no name.
auto-rename-no-shared-history = This branch shares no history with { $base }, so there is nothing to compare it with.
auto-rename-not-installed = { $agent } is not on your PATH. Settings > Agents says which agent Auto Rename runs.
auto-rename-nothing-to-name = Nothing is committed or staged on this branch, so there is nothing to name it from.
auto-rename-still-looking = Multishell is still asking your login shell where { $agent } is. Try again in a moment.
auto-rename-timed-out = { $agent } gave no name within { $seconds } seconds.
auto-rename-unreadable-branch = git could not read the branch: { $reason }
branch-name-clashes = git will not make { $branch } beside the branch { $existing }: it keeps one as a folder of the other.
branch-name-exists = A branch named { $branch } already exists. Choose it as an existing branch, or pick another name.
empty-no-terminals-shell-detail = Open a shell in this worktree.
error-agent-not-installed-message = The tab opened as a plain shell. Install { $agent }, or choose another agent in Settings > Agents, then quit and reopen Multishell.
error-branch-not-deleted = Worktree removed, but branch { $branch } was not deleted
error-host-dropped = The connection to { $host } dropped while adding { $path }. Try again once the host is back.
error-host-unreachable-title = Cannot reach { $host }
error-files-skipped-message = An entry is a path inside the repository, placed at the same path in the worktree, and ~ and variables are not expanded. These name somewhere else, so they were skipped and the rest placed:
error-files-skipped-title = Some listed files were not placed
error-hook-did-not-finish = did not finish
error-hook-failed = failed
error-hook-was-stopped = was stopped
error-invalid-branch-name = git would refuse the branch name { $name }.
error-not-a-repository-message = { $path } is not inside a repository and is not a bare one, or git could not read it.
error-not-a-repository-title = Not a git repository
error-not-a-repository-on-host = { $path } on { $host } is not inside a repository, or another host has a project at that path.
error-not-installed-title = { $agent } is not installed
error-post-delete-hook = Worktree removed, but its hook { $outcome }
error-pre-create-hook = Worktree not created: its pre-create hook { $outcome }
error-project-not-added-title = Project not added
error-project-on-another-host = { $path } is already a project on { $host }, and a path is one project on one host only.
error-project-on-this-computer = { $path } is already a project on this computer, and a path is one project on one host only.
error-worktree-busy = It is being created or removed, or shows a failed stage until its Dismiss.
error-worktree-not-created = Worktree not created
error-worktree-not-listed = git made { $path } but does not list it.
error-worktree-not-removed = Worktree not removed
error-worktree-path-listed = { $path } is already a worktree of this project.
menu-view = View
menu-quit = Quit Multishell
menu-filter-projects = Filter Projects
menu-new-shell-tab = New Shell Tab
menu-new-worktree = New Worktree…
menu-remove-worktree = Remove Worktree…
merged-removal-note = { $branch } is merged into { $into }.
merged-removal-note-upstream-gone = { $branch } tracked a remote branch that is gone, so it was likely squash-merged. Check before deleting it: a closed pull request leaves the same trace.
project-removal-nothing-on-disk = Nothing on disk is touched; the repository and its worktrees stay where they are.
project-removal-remove = Remove Project
project-removal-takes = Takes the project and its worktrees out of the sidebar.
project-removal-title = Remove project { $name }?
removal-branch-was-kept = The branch { $branch } was kept.
removal-changed-files = { $count ->
    [one] It has { $count } changed file, kept in the Trash with the directory.
   *[other] It has { $count } changed files, kept in the Trash with the directory.
}
removal-changed-files-deleted = { $count ->
    [one] It has { $count } changed file, deleted with the directory.
   *[other] It has { $count } changed files, deleted with the directory.
}
removal-changes-unread = Its changes could not be read in time; any it has are kept in the Trash with the directory.
removal-changes-unread-deleted = Its changes could not be read in time; any it has are deleted with the directory.
removal-commits-on-no-branch = { $count ->
    [one] It is on no branch and holds { $count } commit no branch has, which is lost with it.
   *[other] It is on no branch and holds { $count } commits no branch has, which are lost with it.
}
removal-commits-on-no-branch-unread = It is on no branch, and git could not count the commits no branch has; any it holds are lost with it.
removal-force-deletion = Force Deletion
removal-terminals-closed = { $count ->
    [one] { $count } open terminal will be closed.
   *[other] { $count } open terminals will be closed.
}
sheet-branch = Branch:
sheet-branch-prompt = feat/tabs
sheet-branch-refused = git will not take that as a branch name.
sheet-agent = Agent:
sheet-all-branches-checked-out = Every local branch is already checked out. Switch to New branch to create one.
sheet-based-on = Based on:
sheet-create-and-start = Create and Start { $agent }
sheet-create-and-start-custom = Create and Start Custom Command
sheet-create-worktree = Create Worktree
sheet-existing-branch = Existing branch
sheet-new-branch = New branch
sheet-no-commits = This repository has no commits yet. A worktree needs a commit to start from; make the first one, then come back.
sheet-start-agent = Start an agent:
sheet-task = Task:
sheet-task-prompt = Optional
sheet-creates-from = Creates a linked checkout of { $project }. Location and branch prefix come from project settings.
sheet-creates-from-chosen = Creates a linked checkout of the chosen project. Location and branch prefix come from project settings.
sheet-project = Project:
sheet-choose-project = Choose a project
sheet-no-projects = No projects yet. Add a repository first.
sheet-add-project = Add Project
sheet-adding-on = Connecting to { $host }…
sheet-host = Host:
sheet-host-prompt = me@build-box
sheet-location = Location:
sheet-new-remote-project = New Remote Project
sheet-path = Path:
sheet-path-prompt = /home/me/src/widgets
sheet-remote-project-note = A repository on another machine, reached with ssh as you would reach it. Multishell copies itself there on first connect.
sheet-new-worktree = New Worktree
sidebar-counts = { $worktrees ->
    [one] { $worktrees } worktree
   *[other] { $worktrees } worktrees
} · { $terminals ->
    [one] { $terminals } terminal
   *[other] { $terminals } terminals
}
sidebar-host-connecting = { $host } · connecting…
sidebar-host-installing = { $host } · copying Multishell…
sidebar-host-unreachable = { $host } · unreachable
sidebar-clear-filter = Clear filter
sidebar-filter = Filter
sidebar-filter-projects = Filter Projects{ $keys }
sidebar-hidden = Hidden
sidebar-new-project = New Project
sidebar-new-remote-project = New Remote Project
sidebar-nothing-matches = Nothing matches
sidebar-no-projects = No projects yet
sidebar-projects = Projects
sidebar-sort-worktrees = Sort Worktrees
sort-alphabetical = Name
sort-committed-newest-first = Last commit, newest first
sort-committed-oldest-first = Last commit, oldest first
sort-created-newest-first = Created, newest first
sort-created-oldest-first = Created, oldest first
worktrees-active-first = Show active at the top
status-ahead = ↑{ $count }
status-behind = ↓{ $count }
status-clean = Clean
status-conflicted = { $count } conflicted
status-deletions = −{ $count }
status-insertions = +{ $count }
status-lines = +{ $insertions } −{ $deletions }
status-modified = { $count } modified
status-staged = { $count } staged
status-unscored = { $count ->
    [one] { $count } file with no lines to count
   *[other] { $count } files with no lines to count
}
status-unscored-badge = ~{ $count }
status-untracked = { $count } untracked
step-adding-worktree = Running git worktree add…
step-copying-files = Copying files into the worktree…
step-after-removal-detail = Its terminals close when it is gone.
step-creation-detail = The first terminal opens here when it finishes.
step-deleting-branch = Deleting the branch…
step-deleting-worktree = Deleting the worktree…
step-deletion-detail = Its terminals close when it is gone; the directory is deleted.
step-files-failed-detail = The worktree was created, and nothing else ran in it. Dismiss to open its first terminal.
step-files-not-copied = Some files were not copied into the worktree
step-files-not-linked = Some files were not linked into the worktree
step-linking-files = Linking files into the worktree…
step-post-create-failed-detail = The worktree was created. Dismiss to open its first terminal.
step-post-create-hook = Running the post-create hook…
step-post-create-hook-failed = The post-create hook failed
step-post-create-hook-timed-out = The post-create hook did not finish
step-post-delete-hook = Running the post-delete hook…
step-pre-create-hook = Running the pre-create hook…
step-pre-delete-detail = The worktree stays if the hook refuses.
step-pre-delete-failed-detail = The worktree and its terminals stay. Dismiss to go back to them.
step-pre-delete-hook = Running the pre-delete hook…
step-pre-delete-hook-refused = The pre-delete hook refused the removal
step-pre-delete-hook-timed-out = The pre-delete hook did not finish
step-removal-detail = Its terminals close when it is gone; the directory is in the Trash.
step-removal-failed-detail = Dismiss to go back to the terminals.
step-removing-worktree = Moving the worktree to the Trash…
step-worktree-not-removed = The worktree could not be removed
tab-name-prompt = Tab name
tab-shell = Shell
worktree-removal-branch-asked = The branch { $branch } is kept unless you remove it too.
worktree-removal-branch-deleted = The branch { $branch } is deleted with it.
worktree-removal-branch-kept = The branch { $branch } is kept.
worktree-removal-deletes = Deletes { $name } and removes it from git.
worktree-removal-moves = Moves { $name } to the Trash and removes it from git.
worktree-removal-remove = Remove Worktree
worktree-removal-remove-with-branch = Remove Worktree and Branch
worktree-removal-title = Remove worktree { $name }?
board-empty-hint = A pane appears here once an agent reports from it. Agent hooks are installed under Settings › Agents.
board-show-all-terminals = Show all terminals
card-go-to-terminal = Go to Terminal
label-agents-dashboard = Agents Dashboard
board-summary = { $terminals } · { $waiting }
card-done = Done · { $elapsed }
card-failed = Failed · { $elapsed }
count-background-shells = { $count ->
    [one] { $count } background shell
   *[other] { $count } background shells
}
count-failed-workers = { $count } failed
count-subagents = { $count ->
    [one] { $count } subagent
   *[other] { $count } subagents
}
count-terminals = { $count ->
    [one] { $count } terminal
   *[other] { $count } terminals
}
count-waiting-on-you = { $count } waiting on you
elapsed-hours = { $hours }h { $minutes }m
elapsed-minutes = { $minutes }m
elapsed-minutes-seconds = { $minutes }m { $seconds }s
elapsed-seconds = { $seconds }s
elapsed-seconds-precise = { $seconds }s
lane-done = Done
lane-idle = Idle
lane-waiting = Waiting on you
lane-working = Working
notification-agent-question = An agent needs your input
notification-attention = Waiting on you.
notification-done = Finished.
notification-error = Finished with an error.
notification-title = { $subject } · { $project } › { $worktree }
option-custom-command = Custom command
state-running = Working
worker-background-shell = background shell
worker-occurrences = ×{ $count }
worker-unnamed = subagent
action-clear-status = Clear Status
action-rename = Rename…
count-worktrees = { $count ->
    [one] { $count } worktree
   *[other] { $count } worktrees
}
spoken-agent = agent
spoken-auto-rename-failed = Auto Rename failed
spoken-auto-renaming = Auto Rename running
spoken-branch = branch { $branch }
spoken-collapsed = collapsed
spoken-elapsed = for { $elapsed }
spoken-hidden-section = Hidden worktrees
spoken-lane-count = { $count } { $lane }
spoken-expanded = expanded
spoken-locked = locked
spoken-named = { $first }, { $second }
spoken-not-reachable = not reachable
spoken-operation-failed = failed: { $title }
spoken-pane-position = pane { $number } of { $count }
spoken-project = { $name }, project
spoken-selected = selected
spoken-split = split
spoken-tab = { $title }, tab
state-attention = Waiting on you
state-done = Done
state-error = Failed
state-idle = Nothing running
tab-close = Close Tab
tab-more-left = More tabs to the left
tab-more-right = More tabs to the right
tab-move-to-new-group = Move to New Group
tab-new = New Tab
tab-new-custom-agent = New Custom Command Tab
tab-new-in-group = New Tab in This Group
tab-new-named-agent = New { $agent } Tab
tab-scroll-left = Scroll tabs left
tab-scroll-right = Scroll tabs right
tab-split-down = Split Down
tab-split-down-here = Split Down{ $keys }
tab-split-down-in-group = Split Down in This Group
tab-split-right = Split Right
tab-split-right-here = Split Right{ $keys }
tab-split-right-in-group = Split Right in This Group
tab-state-clear-status = { $state }. Clear status
tab-state-click-to-clear = { $state }. Click to clear.
tab-use-shell-title = Use Shell Title
sidebar-collapse = Collapse
sidebar-collapsed-state = { $state } in a terminal of a collapsed worktree
sidebar-expand = Expand
sidebar-new-worktree = New Worktree
sidebar-not-reachable = { $path } is not reachable right now
kind-bare = Bare repository
kind-bare-in-sentence = bare repository
kind-detached = Detached at { $commit }
kind-detached-in-sentence = detached at { $commit }
kind-linked = Linked worktree
kind-linked-in-sentence = linked worktree
kind-main = Main worktree
kind-main-in-sentence = main worktree
merged-into = Merged into { $into }
merged-into-rebased = Merged into { $into }, rebased
merged-safe-to-remove = { $summary } · safe to remove
merged-upstream-gone = Its upstream branch is gone from the remote
sidebar-auto-rename-failed = Auto Rename failed: { $reason }
    Click to clear.
sidebar-auto-renaming = Auto Rename is asking the agent for a name
sidebar-kind-and-state = { $kind } · { $state }
sidebar-locked = Locked worktree
action-auto-rename = Auto Rename
action-copy-branch = Copy Branch
action-copy-path = Copy Path
action-hide-worktree = Hide Worktree
action-reveal-in-finder = Reveal in Finder
action-show-worktree = Show Worktree
action-use-branch-name = Use Branch Name
menu-new-agent-tab = New Agent Tab
sidebar-name-prompt = Name
board-show-all-terminals-info = Show terminals with no agent at the prompt
action-reveal-in-file-manager = Show in File Manager
menu-files-pane = Files Pane
menu-changes-pane = Changes Pane
menu-search-pane = Search Pane
files-panel-title = Files
files-panel-files = Files
files-panel-search = Search
files-panel-changes = Changes
files-panel-which = What the panel shows
files-panel-toggle = Files Panel
files-panel-toggle-help = Show or hide the Files panel
files-panel-filter = Filter files
files-panel-clear-filter = Clear Filter
files-panel-modified = Modified
files-panel-branch = Branch
files-panel-change-scope-help = Modified counts against the last commit; Branch, everything since the base branch, committed or not
files-panel-changed-files = { $count ->
    [one] { $count } changed file ·
   *[other] { $count } changed files ·
}
files-panel-no-changed-files = No changed files
files-panel-no-changes-since = No changes since { $base }
files-panel-no-base-branch = No base branch to compare with
files-panel-no-shared-history = No history shared with { $base }
files-panel-changes-unreadable = Could not read the changes since { $base }
files-panel-more-new-files = { $count ->
    [one] { $count } more new file not listed.
   *[other] { $count } more new files not listed.
}
files-panel-tracked-cap = Listing stops at { $count } tracked files.
files-panel-left-out = · { $omissions }
files-panel-git-not-found = Multishell runs git from your PATH and could not find it.
search-page-summary = { $matches } in { $files }
search-page-match-count = { $count ->
    [one] { $count } match
   *[other] { $count } matches
}
search-page-file-count = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
search-page-capped = First { $summary }
search-page-prompt = Search { $name }
search-page-prompt-detail = Every file git tracks or would add. Files git ignores are left out.
search-page-searching = Searching…
search-page-no-matches = No matches
search-page-git-failed-silently = git grep ended with status { $status } and said nothing.
search-page-field = Search files
search-page-clear = Clear Search
search-page-match-case = Match Case
search-page-whole-word = Whole Word
search-page-regular-expression = Regular Expression
search-page-paths = Paths, e.g. src/ !*.test.js
search-page-paths-help = Git pathspecs split at spaces; one starting ! leaves its paths out

# A file tab: its bar, notices and find.
file-mode-changed = Mode changed
file-previous-change = Previous Change
file-next-change = Next Change
file-layout = How changes are shown
file-unified = Unified
file-split = Split
file-image-size = { $width } × { $height } pixels, { $size }
file-image-before = Before: { $size }
file-image-after = After: { $size }
file-binary-notice = Binary file, { $size }. Open it in an editor to view it.
file-missing-notice = This file is neither on disk nor in the last commit.
file-too-large-notice = This file is { $size }, too large to show here.
file-unreadable-notice = git could not say what this file is compared with. It is read again on its next change.
find-prompt = Find
find-previous = Previous Match
find-next = Next Match
find-close = Close Find
all-changes-tab-title = All Changes

# The All changes tab
all-changes-title = All changes
all-changes-file-count = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
all-changes-show-unchanged = { $count ->
    [one] Show { $count } unchanged line
   *[other] Show { $count } unchanged lines
}
all-changes-fold-lines = lines { $first }–{ $last }
all-changes-reading = Reading…
all-changes-no-uncommitted = No uncommitted changes in { $name }
all-changes-branch-hint = Branch shows the changes since { $base }.
all-changes-only-nested-repositories = Only nested repositories changed
all-changes-only-nested-repositories-hint = The Changes list shows each one.
all-changes-empty-file = An empty file.
all-changes-image = An image. Open the file to see it beside its last commit.
all-changes-past-row-cap = Past the lines this tab holds. Open the file to read it.
all-changes-collapse = Collapse File
all-changes-expand = Expand File
all-changes-open-file = Open File

menu-quick-switcher = Quick Switcher…
menu-quick-switcher-commands = Quick Switcher Commands…
tab-all-changes = All changes
switcher-application-menu = Application
switcher-scope-all = All
switcher-scope-agents = Agents
switcher-scope-worktrees = Worktrees
switcher-scope-tabs = Tabs
switcher-scope-files = Files
switcher-scope-commands = Commands
switcher-prompt-all = Go to an agent, worktree, tab or file; > for commands
switcher-prompt-agents = Go to an agent
switcher-prompt-worktrees = Go to a worktree
switcher-prompt-tabs = Go to a tab
switcher-prompt-files = Open a file in this worktree
switcher-prompt-commands = Run a command
switcher-section-waiting = Waiting on you
switcher-section-recent = Recent
switcher-section-places = Go to
switcher-section-files = Files in { $worktree }
switcher-section-changed-files = Changed in { $worktree }
switcher-section-commands = Commands
switcher-section-worktrees = Worktrees
switcher-section-tabs = Tabs
switcher-empty = Nothing to list here yet.
switcher-no-match = Nothing matches { $text }.
switcher-reading-files = Reading this worktree's files…
switcher-hint-move = ↑↓  Move
switcher-hint-open = ↩  Open
switcher-hint-scope = ⇥  Scope
switcher-hint-close = esc  Close
