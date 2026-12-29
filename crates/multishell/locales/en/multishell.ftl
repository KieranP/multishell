action-cancel = Cancel
action-dismiss = Dismiss
action-ok = OK
action-fetch = Fetch
action-quit = Quit
action-remove-project = Remove Project…
action-export = Export
auto-rename-agent-exited = { $agent } stopped with exit status { $status } and said nothing.
auto-rename-agent-said = { $agent } said: { $said }
auto-rename-banner-subject = Auto Rename failed
auto-rename-could-not-start = { $agent } could not be started: { $reason }
auto-rename-no-default-branch = This project has no default branch, so there is nothing to compare this branch with.
auto-rename-no-name = { $agent } answered with no name.
auto-rename-no-shared-history = This branch shares no history with { $base }, so there is nothing to compare it with.
auto-rename-not-installed = { $agent } is not on your PATH. Settings > Agents says which agent Auto Rename runs.
auto-rename-nothing-to-name = Nothing is committed or staged on this branch, so there is nothing to name it from.
auto-rename-still-looking = Multishell is still asking your login shell where { $agent } is. Try again in a moment.
auto-rename-timed-out = { $agent } gave no name within { $seconds } seconds.
auto-rename-unreadable-branch = git could not read the branch: { $reason }
branch-name-clashes = git will not make { $branch } beside the branch { $existing }: it keeps one as a folder of the other.
branch-name-exists = A branch named { $branch } already exists. Choose it as an existing branch, or pick another name.
close-pane-title = Close this pane?
close-tab-title = Close this tab?
close-review-draft-message = The review comment being written in it is lost with it.
dialog-agent-still-working = An agent here reported that it is still working. Closing ends it.
empty-add-project = Add a project to get started
empty-add-project-detail = Point Multishell at a git repository. Its worktrees appear in the sidebar, and each one gets its own set of terminals.
empty-no-terminals = No terminals in { $name }
empty-no-terminals-detail = Open a shell, or start an agent in this worktree.
empty-no-terminals-shell-detail = Open a shell in this worktree.
empty-select-worktree = Select a worktree
empty-select-worktree-detail = Pick one in the sidebar and its terminals open here.
error-agent-not-installed-message = The tab opened as a plain shell. Install { $agent }, or choose another agent in Settings > Agents, then use Refresh.
error-branch-not-pushed = { $branch } was not pushed
error-no-remote-to-push-to = This repository has no remote to push the branch to, so there is nowhere to open a pull request.
error-pull-request-not-started = No pull request started for { $branch }
error-remotes-unknown = git did not list the repository's remotes, so nothing was pushed or opened. Try again once it answers.
error-unpushed-commits-unknown = git did not say whether the branch has commits the remote lacks, so nothing was pushed or opened. Try again once it answers.
error-branch-not-deleted = Worktree removed, but branch { $branch } was not deleted
error-editor-failed-title = { $editor } failed
error-editor-not-installed-message = Install { $editor }, or choose another editor in Settings > General, then use Refresh.
error-ended-by-signal = Ended by a signal.
error-exit-status = Exit status { $status }.
error-command-failed-title = { $command } failed
error-fetch-failed-title = Fetch failed
error-fetch-timed-out-message = The remote did not answer in time, or it asked for a password. Multishell has no terminal to type one into: use an SSH key or a git credential helper.
error-fetch-timed-out-title = Fetch did not finish
error-connection-dropped-title = The connection to { $host } dropped
error-connection-dropped = The connection to { $host } dropped.
error-add-cut-off = The host may still finish creating { $path }, which is listed once the host is back. Its files were not placed and its post-create hook was not run.
error-removal-cut-off = The host may still finish removing { $path }, which is listed until the host is back. Its post-delete hook was not run and no branch was deleted.
error-post-delete-hook-cut-off = The worktree was removed, but its post-delete hook may not have finished.
error-branch-deletion-cut-off = The worktree was removed. Whether its branch { $branch } was deleted is not known.
error-base-update-cut-off = The host may still finish { $update }. The worktree's row shows how it ended once the host is back.
error-base-abort-cut-off = The host may still finish aborting { $update }. The worktree's row shows how it ended once the host is back.
error-fetch-cut-off = The host may still finish the fetch.
error-export-cut-off = The host may still finish writing { $file }.
error-push-cut-off = The host may still finish pushing { $branch }. No pull request was started for it.
error-host-dropped = The connection to { $host } dropped while adding { $path }. Try again once the host is back.
error-host-not-connected = Its connection is down. Try again once the host is back.
error-host-unreachable-title = Cannot reach { $host }
error-files-skipped-message = An entry is a path inside the repository, placed at the same path in the worktree, and ~ and variables are not expanded. These name somewhere else, so they were skipped and the rest placed:
error-files-skipped-title = Some listed files were not placed
ended-by-signal = Ended by a signal
hook-exited-with-status = Exited with status { $status }
hook-printed-nothing = { $ending } and printed nothing.
hook-said-then-ending = { $said }

    { $ending }.
hook-stopped-by-you = Stopped by you
hook-stopped-after = { $seconds ->
    [one] Stopped after { $seconds } second, the hook timeout
   *[other] Stopped after { $seconds } seconds, the hook timeout
}
error-hook-did-not-finish = did not finish
error-hook-failed = failed
error-hook-was-stopped = was stopped
error-invalid-branch-name = git will not take { $name } as a branch name.
error-no-editor-command-message = Type the command in Settings > General, with {"{"}path{"}"} for the worktree.
error-no-editor-command-title = No editor command
error-no-editor-message = Pick a preferred editor in Settings > General.
error-no-editor-title = No editor chosen
error-no-text-editor = No application is set to open plain text.
error-no-browser = No default browser is set.
error-no-page-folder = There is no folder to write the page in.
error-page-not-opened-title = The page did not open
error-not-a-repository-message = { $path } is not inside a repository and is not a bare one, or git could not read it.
error-not-a-repository-title = Not a git repository
error-not-a-repository-on-host = { $path } on { $host } is not inside a repository, or another host has a project at that path.
error-not-installed-title = { $name } is not installed
error-post-delete-hook = Worktree removed, but its hook { $outcome }
error-pre-create-hook = Worktree not created: its pre-create hook { $outcome }
error-project-not-added-title = Project not added
error-project-on-another-host = { $path } is already a project on { $host }, and a path is one project on one host only.
error-project-on-this-computer = { $path } is already a project on this computer, and a path is one project on one host only.
error-project-unreadable-title = git cannot read { $project }
error-something-went-wrong = Something went wrong
error-another-app-title = Another Multishell is running
error-another-app-message = It holds { $path }, so agent state reports go to it and this window's dots will not change. This window opens no terminals and saves nothing. Quit one of them.
error-socket-title = Session state reports are unavailable
error-socket-message = Could not listen on the socket: { $reason }
error-socket-path-too-long = the path { $path } is longer than a Unix socket address holds
error-socket-call-failed = { $operation } on { $path } was refused: { $reason } ({ $errno })
error-unreadable-state-title = Saved state could not be read
error-unreadable-state-message =
    It was moved to { $backup } and Multishell started empty.

    { $reason }
error-unmoved-state-message =
    It could not be moved aside either, so it is still at { $path } and Multishell started empty. Nothing will be saved over it. Move it away and Multishell saves this session again; make it readable and relaunch to get it back.

    { $reason }
error-dangling-state-link-message = { $link } is a link to { $target }, which is not there, so Multishell started empty and saves nothing through the link. Bring it back and relaunch to get your state, or remove the link to start afresh.
error-state-not-saved-title = State is not being saved
error-gone-state-link-message = { $link } is a link to { $target }, which has gone, so Multishell is not saving your state. It saves again once it is back.
error-git-not-found-title = git not found
error-git-not-found-message = Multishell runs git from your PATH and could not find it.
error-git-not-found-on-host-title = git not found on { $host }
error-git-not-found-on-host-message = Multishell runs git from the PATH on { $host } and could not find it.
error-note-not-written-message = The file the agent would read could not be written: { $reason }
error-no-agent-title = No agent chosen
error-no-agent-message = Pick a preferred agent in Settings > Agents, or in this project's settings.
error-no-commits-title = This repository has no commits yet
error-no-commits-message = A worktree needs a commit to start from. Make the first commit, then try again.
error-no-descriptor-title = A command could not be started
error-no-descriptor-message = The app has too many files open: { $reason } ({ $errno }). Closing some terminals may free enough.
error-no-port-block-title = No port block for a worktree
error-no-port-block-message = A port block would end past { $highest }, so MULTISHELL_PORT is unset in { $worktree }. Lower the starting port or the block size in Settings > Worktrees, or remove a worktree.
error-service-not-opened = { $service } did not open the page
error-link-not-opened-title = The link did not open
error-link-not-opened-message = No application opened { $link }.
error-theme-unreadable-title = A theme file could not be read
error-trash-refused = Worktree not removed: the directory could not be moved to the Trash or deleted
error-trash-took-nothing = The directory is still there.
error-forget-refused = Worktree directory gone, but git still lists it
error-not-the-checkout-title = Worktree not removed: something else is at its path
error-not-the-checkout-message = { $path } is no longer this worktree's checkout, so Multishell left it alone, and git keeps the record while it is there. Move it, then remove the worktree again.
error-holds-other-work-title = Worktree not removed: it holds other work
error-holds-worktree-message = { $path } holds the worktree { $inner }, which would go with it. Remove that worktree first, or move it elsewhere with git worktree move.
error-holds-submodules-message = { $path } holds a submodule with work its remote lacks: a change, an untracked file, a stash or a commit not pushed. The submodule's repository would go with the worktree. Push or discard that work, then remove the worktree again.
error-terminal-not-started-message = The terminal could not be started: { $reason }
error-worktree-busy = It is being created or removed, or shows a failed stage until its Dismiss.
error-worktree-missing-message = { $path } does not exist. If it was deleted by hand, remove the worktree to let git prune it.
error-worktree-missing-title = Worktree directory is missing
error-removal-still-running = { $path } is still being removed. Create it again once that removal has finished.
error-removal-still-running-title = A removal is still running there
error-git-worktree-add-failed = git worktree add failed
error-worktree-not-created = Worktree not created
error-worktree-not-listed = git made { $path } but does not list it.
error-worktree-not-removed = Worktree not removed
error-worktree-directory-changed = { $file } changed while the worktree was being made and no longer names the folder it was going to. The worktree was not made. Try again to use the current folder.
error-listed-file-leads-outside = It leads outside the repository or the worktree.
error-worktree-path-listed = { $path } is already a worktree of this project.
error-worktree-unanswered-message = { $path } did not answer within a second. Its volume may be disconnected or still waking; try again once it is back.
error-worktree-unanswered-title = Worktree directory is not answering
menu-view = View
menu-quit = Quit Multishell
menu-filter-projects = Filter Projects
menu-new-shell-tab = New Shell Tab
menu-new-worktree = New Worktree…
menu-remove-worktree = Remove Worktree…
merged-removal-note = { $branch } is merged into { $into }.
merged-removal-note-upstream-gone = { $branch } tracked a remote branch that is gone, so it was likely squash-merged. Check before deleting it: a closed pull request leaves the same trace.
paste-unsafe-message = The program in this pane could run this text as it lands, reading a line break or a sequence inside it as keys. Check it before pasting.
paste-unsafe-paste = Paste
paste-unsafe-title = Paste text that could run commands?
project-removal-nothing-on-disk = Nothing on disk is touched; the repository and its worktrees stay where they are.
project-removal-remove = Remove Project
project-removal-takes = Takes the project and its worktrees out of the sidebar.
project-removal-title = Remove project { $name }?
removal-branch-was-kept = The branch { $branch } was kept.
quit-agents-working = { $count ->
    [one] One of them has an agent that is still working.
   *[other] { $count } of them have agents that are still working.
}
quit-terminals-open = { $count ->
    [one] One terminal is still open and will be closed.
   *[other] { $count } terminals are still open and will be closed.
}
quit-title = Quit Multishell?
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
sheet-branches-not-read = The repository's branches could not be read: { $reason }
sheet-create-and-start = Create and Start { $agent }
sheet-create-and-start-custom = Create and Start Custom Command
sheet-create-worktree = Create Worktree
sheet-existing-branch = Existing branch
sheet-new-branch = New branch
sheet-host-not-connected = The project's host is not connected. Its branches are read once it is.
sheet-no-commits = This repository has no commits yet. A worktree needs a commit to start from; make the first one, then come back.
sheet-start-agent = Start an agent:
sheet-task = Task:
sheet-task-prompt = Optional
sheet-creates-from = Creates a linked checkout of { $project }. Location and branch prefix come from project settings.
sheet-creates-from-chosen = Creates a linked checkout of the chosen project. Location and branch prefix come from project settings.
sheet-project = Project:
sheet-choose-project = Choose a project
sheet-no-projects = No projects yet. Add a repository first{ $keys }.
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
sidebar-new-project = New Project{ $keys }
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
step-cancel-files-help = Ends the list once the file it is on is done. What is already in the worktree stays, and nothing else runs in it.
step-cancel-hook-help = Ends the hook now. It runs under the hook timeout in Settings > Worktrees otherwise.
step-copying-files = Copying files into the worktree…
step-after-removal-detail = Its terminals close when it is gone.
step-creation-detail = The first terminal opens here when it finishes.
step-creating-worktree = Creating the worktree…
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
step-removing-worktree = Moving the worktree to the Trash…
step-shared-settings-not-read = The project's { $file } could not be read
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
board-lane-count = { $lane }, { $count }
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
age-days = { $count ->
    [1] yesterday
   *[other] { $count } days ago
}
age-hours = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
}
age-minutes = { $count ->
    [one] { $count } minute ago
   *[other] { $count } minutes ago
}
age-months = { $count ->
    [1] last month
   *[other] { $count } months ago
}
age-seconds = { $count ->
    [0] now
    [one] { $count } second ago
   *[other] { $count } seconds ago
}
age-weeks = { $count ->
    [1] last week
   *[other] { $count } weeks ago
}
age-years = { $count ->
    [1] last year
   *[other] { $count } years ago
}
elapsed-hours = { $hours }h { $minutes }m
elapsed-minutes = { $minutes }m
elapsed-minutes-seconds = { $minutes }m { $seconds }s
elapsed-seconds = { $seconds }s
elapsed-seconds-precise = { $seconds }s
handoff-check-text = Failed. Its page: { $link }
handoff-check-text-no-link = Failed. The host gives it no page.
handoff-ci-introduction = Failed jobs from this branch's newest run on { $service }. Fix each, or say why it cannot be fixed here.
handoff-ci-job-text = Failed on { $service }.
handoff-ci-job-text-with-id = Failed on { $service }, job { $id }.
handoff-ci-report-cut = The run's report is long, so some of it is left out.
handoff-ci-report-cut-silent = The run's report is long, and what was kept says nothing of this job.
handoff-ci-report-not-read = Its report was not read.
handoff-ci-report-silent = The run's report says nothing of this job.
handoff-ci-report-unread = Its report was not read yet: the run was still going.
handoff-ci-run-output-text = What { $service }'s report says of this run that names no listed job.
handoff-ci-sentence = Fix the CI failures in { $path }
handoff-earlier-lines-cut = { $count ->
    [1] 1 earlier line cut.
   *[other] { $count } earlier lines cut.
}
handoff-failure-count = { $count ->
    [one] { $count } failure
   *[other] { $count } failures
}
handoff-gone-while-reading = { $agent } was gone by the time the logs were read. Nothing was sent.
handoff-item-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
}
handoff-job-count = { $count ->
    [one] { $count } job
   *[other] { $count } jobs
}
handoff-log-empty = Its log printed nothing.
handoff-log-not-read = Its log could not be read: { $reason }
handoff-no-agent = No agent in this worktree
handoff-not-pasted = Nothing was sent to { $agent }: its pane took no paste.
handoff-pane-gone = The pane picked has closed. Pick another.
handoff-preparing = Reading what to send
handoff-pull-request-introduction = Failing checks and unresolved review comments on pull request #{ $number }. Fix each, or say why it should stay as it is.
handoff-pull-request-sentence = Address the pull request feedback in { $path }
handoff-ran-on-other-commit = This ran on { $commit }, not the worktree's current commit.
handoff-reading-logs = { $count ->
    [one] Reading { $count } log
   *[other] Reading { $count } logs
}
handoff-recipient-at-prompt = at its prompt
handoff-recipient-item = { $agent } · { $tab } · { $state }
handoff-recipient-menu = Agent to send to
handoff-recipient-working-for = working for { $elapsed }
handoff-run-output = Run output
handoff-send = Send
handoff-send-again-hint = Click to send it again
handoff-send-all-checks = Send every failing check
handoff-send-all-failures = Send all failures
handoff-send-all-threads = Send every unresolved comment
handoff-send-item = Send { $name }
handoff-send-to = Send to
handoff-sent-summary = { $items } sent to { $agent }
handoff-sent-to = Sent to { $agent }
handoff-thread-comment = { $author }: { $text }
handoff-thread-link = On the pull request: { $link }
handoff-thread-outdated = Outdated: the lines it was written on have changed since.
handoff-to-send-count = { $count } to send
lane-done = Done
lane-done-in-sentence = done
lane-idle = Idle
lane-idle-in-sentence = idle
lane-waiting = Waiting on you
lane-waiting-in-sentence = waiting on you
lane-working = Working
lane-working-in-sentence = working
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
action-rename-spoken = Rename
count-worktrees = { $count ->
    [one] { $count } worktree
   *[other] { $count } worktrees
}
spoken-action = action
spoken-agent = agent
spoken-auto-rename-failed = Auto Rename failed
spoken-auto-renaming = Auto Rename running
spoken-branch = branch { $branch }
spoken-checked = checked
spoken-ci-cancelled = cancelled
spoken-ci-failed = failed
spoken-ci-on-hold = on hold
spoken-ci-passed = passed
spoken-ci-running = running
spoken-ci-unknown = status unknown
spoken-collapsed = collapsed
spoken-cpu = { $percent } CPU
spoken-cpu-time = { $duration } CPU time
spoken-disk-per-second = { $memory } of disk a second
spoken-elapsed = for { $elapsed }
spoken-fetching = fetching
spoken-file = file { $name }
spoken-file-added = new file
spoken-file-deleted = deleted
spoken-file-modified = modified
spoken-find-match = match { $number } of { $count }
spoken-focused = focused
spoken-folder = folder { $name }
spoken-hidden-section = Hidden worktrees
spoken-holds-changes = holds changes
spoken-in-folder = in { $folder }
spoken-nothing-running = nothing running
spoken-lane-count = { $count } { $lane }
spoken-expanded = expanded
spoken-line = line { $line }: { $text }
spoken-line-added = Added, { $staging }, line { $line }: { $text }
spoken-line-added-unmarked = Added, line { $line }: { $text }
spoken-line-removed = Removed, { $staging }, was line { $line }: { $text }
spoken-line-removed-unmarked = Removed, was line { $line }: { $text }
spoken-line-text = Line { $line }, { $text }
spoken-lines-added = { $count ->
    [one] { $count } line added
   *[other] { $count } lines added
}
spoken-lines-removed = { $count ->
    [one] { $count } line removed
   *[other] { $count } lines removed
}
spoken-locked = locked
spoken-mean-cpu = mean { $percent } CPU
spoken-memory = { $memory } memory
spoken-named = { $first }, { $second }
spoken-new-tab-group-left = New tab group left
spoken-new-tab-group-right = New tab group right
spoken-not-reachable = not reachable
spoken-operation-failed = failed: { $title }
spoken-part-of-row-above = part of the row above
spoken-pane-position = pane { $number } of { $count }
spoken-pull-request = pull request { $number }, { $state }
spoken-project = { $name }, project
spoken-runs-in-terminal = runs in the terminal above
spoken-selected = selected
spoken-self-memory = { $memory } self
spoken-shell = shell
spoken-sorted-ascending = sorted ascending
spoken-sorted-descending = sorted descending
spoken-split = split
spoken-staged = staged
spoken-tab = { $title }, tab
spoken-tab-group = Tab group { $number } of { $count }
spoken-total = { $figure } total
spoken-tree-depth = started by the process above, { $depth } deep
spoken-unstaged = unstaged
spoken-worker-described = { $worker }: { $description }
spoken-worker-failed = { $worker } failed
spoken-worker-under = { $worker } under { $parent }
state-attention = Waiting on you
state-done = Done
state-error = Failed
state-idle = Nothing running
tab-close = Close Tab
tab-editor = Editor
tab-more-left = More tabs to the left
tab-more-right = More tabs to the right
tab-move-to-new-group = Move to New Group
tab-move-to-this-group = Move tab to this group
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
sidebar-fetching = Fetching from the remote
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
ci-cancelled = { $service } cancelled
ci-failed = { $service } failed
ci-not-the-local-tip = not the local tip
ci-on-hold = { $service } on hold, waiting on an approval
ci-other-commit = { $status } on { $commit }, not the local tip
ci-passed = { $service } passed
ci-running = { $service } running
ci-started = Started { $age }
ci-the-local-tip = the local tip
ci-unknown = { $service } status unknown
publish-message-new-branch = A pull request is made from what { $remote } has, and it has no { $branch } yet.
publish-message-unpushed = { $count ->
    [one] A pull request is made from what { $remote } has, and { $count } commit is not there yet.
   *[other] A pull request is made from what { $remote } has, and { $count } commits are not there yet.
}
publish-message-untracked-branch = { $remote } already has { $branch }, which this branch does not track. The push adds its commits to it, if they follow on.
publish-push = Push
publish-title = Push { $branch } to { $target }?
error-auto-merge-cancel-unanswered = The request was sent, and auto-merge may be off by now. Multishell reads the pull request again.
error-auto-merge-not-cancelled = Auto-merge for #{ $number } was not cancelled
error-auto-merge-not-turned-on = Auto-merge was not turned on for #{ $number }
error-auto-merge-unanswered = The request was sent, and auto-merge may be on, or the merge made. Multishell reads the pull request again before it offers another.
error-merge-already-under-way = An earlier merge of this pull request has no answer yet.
error-merge-unanswered = The merge was sent and may have gone through. Multishell reads the pull request again before it offers another.
error-pull-request-not-merged = #{ $number } was not merged
error-write-unanswered-title = { $service } gave no answer about #{ $number }
merge-form-accepted = { $service } took the merge. Reading #{ $number } again.
merge-form-accepted-when-ready = { $service } took it: it merges now, or once its checks pass. Reading #{ $number } again.
merge-form-auto-merge-off = Auto-merge is turned off for this repository on { $service }. Merge once the checks pass.
merge-form-confirm-merge = Merge
merge-form-confirm-rebase = Rebase and Merge
merge-form-confirm-squash = Squash and Merge
merge-form-confirm-when-ready = Enable Auto-Merge
merge-form-done = Done
merge-form-heading = Merge #{ $number } into { $base }
merge-form-heading-when-ready = Merge #{ $number } when checks pass
merge-form-lede = { $service } merges it once its required checks pass, or at once if they have, with Multishell closed or not and with anything pushed before then.
merge-form-message = Commit message
merge-form-method = Merge method
merge-form-no-message = Each commit lands on { $base } with its own message, so there is nothing to write here.
merge-form-page-names-no-repository = The pull request's page, { $page }, names no repository to ask how it may merge.
merge-form-reading = Asking { $service } how it may be merged
merge-form-restore-default = Restore Default
merge-form-role-refused = Your account on { $service } cannot merge into this repository.
merge-form-subject = Commit subject
merge-form-unanswered = { $service } did not say whether it took the merge of #{ $number }. Reading it again.
merge-method-merge = Merge
merge-method-rebase = Rebase
merge-method-squash = Squash
merge-path-auto-merges = Merges into { $base } by itself
merge-path-auto-merges-hint = Once the steps above clear
merge-path-checking-conflicts = Checking for conflicts with { $base }
merge-path-checks = Checks
merge-path-closed-hint = Open a new one, or reopen it on { $service } where it allows
merge-path-comments = Comments
merge-path-draft = Still a draft
merge-path-draft-hint = Mark it ready for review on { $service }
merge-path-failing = { $count } failing
merge-path-merge-base = Merge { $base } into this branch and push
merge-path-merge-into = Merge into { $base }
merge-path-merge-when-ready = Merge when ready
merge-path-merge-when-ready-hint = Merges once the steps above clear, after you confirm
merge-path-no-conflicts = No conflicts with { $base }
merge-path-none-required = None required
merge-path-not-read = Checks not read
merge-path-not-read-again = Checks not read again: { $reason }
merge-path-not-run = { $count } not run
merge-path-optional-failed = { $count } optional failed
merge-path-outgrown-hint = Open a new pull request for the commits since
merge-path-read-again = Multishell reads again at the next poll. Last read: { $reason }
merge-path-reading = Reading the checks
merge-path-required-passed = { $passed } of { $count } required passed
merge-path-review-approved = Review approved
merge-path-review-hint = A person, so this may take a while
merge-path-rule = A rule on { $base }
merge-path-rule-hint = { $service } names it on the pull request
merge-path-running = { $count } running
merge-path-stale-checks = The checks shown may be out of date. Last read: { $reason }
merge-path-steps-left = { $count ->
    [one] { $count } step above to clear first
   *[other] { $count } steps above to clear first
}
merge-path-taken-hint = { $service } took the merge; the list shows it at the next read
merge-path-unanswered-hint = { $service } did not say whether it took the merge; the list shows it at the next read
merge-path-unresolved = { $count } unresolved
merge-path-unresolved-comments = { $count ->
    [one] { $count } unresolved comment
   *[other] { $count } unresolved comments
}
merge-path-waiting-on-review = Waiting on a review
merge-path-waits-on-read = Once Multishell can read the checks
merge-path-waits-on-reading = Once the checks are read
panel-branch-into-base = { $head } → { $base }
panel-ci-lines-cut = { $count ->
    [one] { $count } earlier line is not shown.
   *[other] { $count } earlier lines are not shown.
}
panel-checks-not-read = Checks not read: { $reason }
panel-ci-not-applicable = A worktree with no branch has no runs
panel-ci-not-configured = This repository does not use a supported CI.
panel-ci-off = CI is turned off for this project
panel-ci-report-after-run = Its report is read once the run ends. Sent now, it goes without it.
panel-ci-report-cut = The report is long, so some of it is not shown.
panel-earlier-runs = Earlier runs · { $count }
panel-latest-run = Latest run
panel-no-pull-request = No pull request for this branch
panel-no-pull-request-pushed = This branch is pushed and has no pull request yet.
panel-no-pull-request-unpushed = The remote has no copy of this branch yet. Create Pull Request asks before it pushes.
panel-no-runs = No runs of this branch
panel-not-hosted = This repository is not on a pull request host
panel-not-pushed = Nothing runs on a branch until it is pushed.
panel-not-read = Not read yet
panel-pull-request-not-applicable = A worktree with no branch has no pull request
panel-pull-request-trunk = The trunk has no pull request
panel-pull-requests-off = Pull requests are turned off for this project
panel-required = Required
panel-thread-no-author = A deleted account
panel-threads-not-read = Review comments not read: { $reason }
panel-turned-off-detail = Turn it on in the project's Integrations settings.
pull-request-approved = Approved
pull-request-auto-merge = Merges when ready
pull-request-behind-base = Behind { $base }
pull-request-blocked = Blocked from merging into { $base }
pull-request-changes-requested = Changes requested
pull-request-closed = Closed without merging
pull-request-conflicts = Conflicts with { $base }
pull-request-draft = Draft
pull-request-merged = Merged into { $base }
pull-request-number-title = #{ $number } { $title }
pull-request-number = #{ $number }
pull-request-open = Open
pull-request-outgrown = #{ $number } was merged before this branch's last commits
pull-request-ready = Ready to merge
pull-request-review-required = Review required
services-ended-by-signal = { $tool } was ended by signal { $signal }
services-exited = { $tool } exited with status { $status }
services-logged-out = { $service } is not logged in
services-never-read = Not read yet: { $reason }
services-not-hosted = This repository is not on { $service }
services-not-run = { $tool } could not be run
services-page-names-no-repository = The pull request's page, { $page }, names no repository.
services-stale = Not updated since { $when }: { $reason }
services-timed-out = It did not answer in time.
services-unreadable-answer = Its answer could not be read.
merged-into = Merged into { $into }
merged-into-pull-request = Merged into { $into } by pull request #{ $number }
merged-into-rebased = Merged into { $into }, rebased
merged-safe-to-remove = { $summary } · safe to remove
merged-upstream-gone = Its upstream branch is gone from the remote
sidebar-auto-rename-failed = Auto Rename failed: { $reason }
    Click to clear.
sidebar-auto-renaming = Auto Rename is asking the agent for a name
sidebar-kind-and-state = { $kind } · { $state }
sidebar-locked = Locked worktree
action-auto-rename = Auto Rename
action-clear-auto-rename-failure = Clear Auto Rename Failure
action-cancel-auto-merge = Cancel Auto-Merge
action-conflicts-recipient = { $tab } · { $agent }
action-copy-branch = Copy Branch
action-copy-path = Copy Path
action-create-pull-request = Create Pull Request…
action-hide-worktree = Hide Worktree
action-reveal-in-finder = Reveal in Finder
action-open-ci = Open in { $service }
action-open-job = Open { $job } in the browser
action-open-on = Open on { $service }
action-open-pull-request = Open Pull Request #{ $number }
action-show-ci-runs = Show CI Runs
action-show-modified-files = Show Modified Files
action-show-pull-request = Show Pull Request
action-show-worktree = Show Worktree
action-send-conflicts-to = Send Conflicts To
action-use-branch-name = Use Branch Name
action-worktree-actions = Worktree actions
menu-new-agent-tab = New Agent Tab
action-merge = Merge…
action-merge-when-ready = Merge When Ready…
action-merge-from-base = Merge from { $base }
action-rebase-onto-base = Rebase onto { $base }
sidebar-name-prompt = Name
base-update-abort-agent-working-message = { $agent } is working in this worktree and may be resolving its conflicts. Aborting puts the branch back where it was and throws that work away.
base-update-abort-merge = Abort Merge
base-update-abort-rebase = Abort Rebase
base-update-abort-skipped-message = The merge or rebase you asked to abort ended and another began there, which was left as it is.
base-update-abort-skipped-title = Nothing was aborted in { $name }
base-update-abort-title = Abort { $update } of { $name }?
base-update-aborting = Putting the branch back where it was
base-update-agent-working-message = { $agent } is working in this worktree and may edit or commit during { $update }.
base-update-an-agent = An agent
base-update-base-changed-message = Its project updates from { $base } now, so nothing was merged or rebased.
base-update-base-changed-title = { $branch }'s base changed
base-update-base-gone-message = Its project has no base to update from now, so nothing was merged or rebased.
base-update-branch-moved-message = The worktree moved to { $to } while it was checked or fetched, so nothing was merged or rebased.
base-update-branch-moved-title = { $branch } is no longer checked out
base-update-checking = Checking the worktree before updating it
base-update-conflicts = { $count ->
    [one] { $count } conflict
   *[other] { $count } conflicts
}
base-update-doing-with-conflicts = { $doing } · { $conflicts }
base-update-fetching = Fetching the base
base-update-index-locked = Another git command in this worktree, perhaps its agent's, holds the index lock. Try again once it finishes; Multishell does not retry on its own.
base-update-index-locked-title = The index is locked
base-update-merge = Merge
base-update-merge-title = Merge { $base } into { $branch }?
base-update-merging = Merging
base-update-merging-from-base = Merging from the base
base-update-picking-message = Finish it with its own --continue, or abort it, before updating from the base.
base-update-picking-title = { $branch } has a cherry-pick, revert or git am stopped partway
base-update-pushed-message = The branch is on its remote. After the rebase, its next push needs --force-with-lease. Multishell does not push.
base-update-rebase = Rebase
base-update-rebase-title = Rebase { $branch } onto { $base }?
base-update-rebasing = Rebasing
base-update-rebasing-onto-base = Rebasing onto the base
base-update-remote-missing = Its remote has been renamed or removed, so it cannot be fetched. Set the project's default branch in its Worktrees settings, or add the remote back.
base-update-remote-missing-title = No remote holds { $base }
base-update-the-merge = the merge
base-update-the-rebase = the rebase
base-update-uncommitted-merge-message = Commit them, or ask the worktree's agent to, before merging { $base }. Multishell does not stash them.
base-update-uncommitted-more = and { $count } more
base-update-uncommitted-rebase-message = Commit them, or ask the worktree's agent to, before rebasing onto { $base }. Multishell does not stash them.
base-update-uncommitted-title = { $branch } has uncommitted changes
base-update-unfinished-conflicts-help = Stopped on conflicts. The worktree's menu sends them to an agent or aborts.
base-update-unfinished-help = Stopped with nothing unmerged. Finish it with { $command }, or abort it from the worktree's menu.
base-update-unfinished-message = Finish it with { $command }, or abort it from the worktree's menu, before updating it from the base.
base-update-unfinished-title = { $branch } has { $update } stopped partway
conflicts-handoff-merge-introduction = A merge in this worktree stopped on conflicts in the files below. Resolve each one, keeping what both sides meant, and git add it. Then run { $command } to finish the merge.
conflicts-handoff-prompt = Resolve the conflicts listed in { $path }, then run { $command }.
conflicts-handoff-rebase-introduction = A rebase in this worktree stopped on conflicts in the files below. Resolve each one, keeping what both sides meant, and git add it. Then run { $command }. The rebase may stop again at a later commit; resolve those the same way until it finishes.
conflicts-handoff-sentence = Resolve the conflicts listed in { $path }
conflicts-not-sent-title = Conflicts not sent
board-show-all-terminals-info = Show terminals with no agent at the prompt
action-reveal-in-file-manager = Show in File Manager
menu-files-pane = Files Pane
menu-changes-pane = Changes Pane
menu-search-pane = Search Pane
files-panel-title = Files
files-panel-files = Files
files-panel-search = Search
files-panel-changes = Changes
files-panel-pull-request = PR
files-panel-ci = CI
files-panel-review = Review
files-panel-which = What the panel shows
files-panel-toggle = Files Panel
files-panel-toggle-help = Show or hide the Files panel
files-panel-filter = Filter files
files-panel-clear-filter = Clear Filter
files-panel-open-all-changes = Show All Changes in One Tab
files-panel-modified = Modified
files-panel-branch = Branch
files-panel-change-scope = What changes are counted against
files-panel-change-scope-help = Modified counts against the last commit; Branch, everything since the base branch, committed or not
files-panel-changed-files = { $count ->
    [one] { $count } changed file ·
   *[other] { $count } changed files ·
}
files-panel-changed-files-since-head = { $count ->
    [one] { $count } changed file since HEAD ·
   *[other] { $count } changed files since HEAD ·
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
match-count = { $count ->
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
search-page-git-failed-silently = git grep ended with { $ending } and said nothing.
search-page-field = Search files
search-page-clear = Clear Search
search-page-match-case = Match Case
search-page-whole-word = Whole Word
search-page-regular-expression = Regular Expression
search-page-paths = Paths, e.g. src/ !*.test.js
search-page-paths-help = Git pathspecs split at spaces; one starting ! leaves its paths out

# A file tab: its bar, notices and find.
file-actions = File Actions
file-view-options = View Options
file-mode-changed = Mode changed
file-previous-change = Previous Change
file-next-change = Next Change
file-layout = How changes are shown
file-unified = Unified
file-split = Split
file-rendering = How the file is drawn
file-source = Source
file-rendered = Rendered
file-page-undrawable-notice = This page could not be drawn. Its text is under Source.
file-page-in-browser-notice = This page opens in your default browser.
file-page-opening-notice = Opening this page in your default browser.
action-open-in-browser = Open in Browser
file-image-size = { $width } × { $height } pixels, { $size }
file-image-before = Before: { $size }
file-image-after = After: { $size }
file-size-zero = Zero KB
file-size-bytes = { $count ->
    [one] { $count } byte
   *[other] { $count } bytes
}
file-size-kilobytes = { $size } KB
file-size-megabytes = { $size } MB
file-size-gigabytes = { $size } GB
file-size-terabytes = { $size } TB
file-binary-notice = Binary file, { $size }. Open in Editor to view it.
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
all-changes-actions = All Changes Actions
all-changes-collapse = Collapse File
all-changes-collapse-all = Collapse All Files
all-changes-expand = Expand File
all-changes-expand-all = Expand All Files
all-changes-open-file = Open File
all-changes-show-branch = Show Branch

menu-quick-switcher = Quick Switcher…
menu-quick-switcher-commands = Quick Switcher Commands…
tab-all-changes = All changes
switcher-name = Quick Switcher
switcher-toggle-hidden-files = Toggle Hidden Files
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
action-copy = Copy
action-copy-value = Copy { $value }
action-more-info = More Info
action-open-in-editor = Open in Editor
editor-text-editor = The text editor
action-project-settings = Project Settings…
action-refresh = Refresh
actions-add = Add Action
actions-added-here = Added here
actions-column-command = Command
actions-column-keys = Keys
actions-command = Command
actions-drag-help = Drag to reorder; the order is the play menu's and, on Export, .multishell.json's
actions-edit = Edit Actions…
actions-empty = No actions yet
actions-info = Each command runs as sh in a login shell, in a tab of its own in the worktree, with MULTISHELL_PORT set where it has a port, and MULTISHELL_BRANCH, MULTISHELL_WORKTREE_NAME, MULTISHELL_WORKTREE_PATH, MULTISHELL_PROJECT_NAME and MULTISHELL_PROJECT_PATH.
actions-keys-clear-help = Remove the keys for { $name }
actions-keys-held = { $keys } belongs to { $command } in the menus.
actions-keys-help = Set keys for { $name }
actions-move-down = Move Down
actions-move-up = Move Up
actions-name = Name
actions-play-help = Run an Action
actions-remove-help = Remove { $name }
actions-replaced-by-added-here = An action added here with the same name runs in its place.
actions-review-and-trust = Review and Trust…
actions-untrusted-title = From .multishell.json, not trusted yet
agents-auto-rename = Auto rename
agents-auto-start-create = Auto-start in new worktrees
agents-auto-start-create-info = Turns on Start an agent in the New Worktree sheet, so a new worktree's first tab runs the agent. Any project can override this.
agents-auto-start-tab = Auto-start on tab open
agents-auto-start-tab-info = New Tab{ $new_tab }, and the first tab of a worktree you turn to, run the agent instead of a shell. New Shell Tab{ $shell_tab } and splits stay shells.
agents-command-info = Run as typed through your login shell when an agent tab opens. Placeholders such as {"{"}{"{"}branch{"}"}{"}"} are filled in from the worktree.
agents-command-line-tool = Command line tool
agents-command-prompt = my-agent --flag
agents-flags = CLI flags
agents-flags-info = Added to the agent's command line every time a tab starts it, resuming included. Quotes group a value with a space in it. Kept per agent.
agents-flags-none = None
agents-helper-conflict = Conflict in /usr/local/bin
agents-helper-conflict-info = /usr/local/bin/multishell is not Multishell's, so it is left as it is. Move or delete it, then open this page again to install the tool.
agents-helper-info = Drives the app from a terminal; `multishell help` lists how. In your own hooks, `multishell state running|attention|done|error|idle` marks the tab it runs in. Asks for an administrator password.
agents-helper-installed = Installed in /usr/local/bin
agents-helper-label = multishell
agents-hooks-section = Agent hooks
agents-install-helper = Install CLI…
agents-not-installed = Not installed
agents-path-asking = Asking your login shell for its PATH…
agents-path-fallback = Your login shell did not answer ({ $reason }), so agents are looked up on the PATH it last gave, or else the app's own. Refresh to try again.
agents-path-from-login-shell = Agents are looked up on the PATH of { $shell } as an interactive login shell, the same one your terminals get. Refresh after installing one.
agents-preferred-agent = Preferred agent
agents-rename-agent = Rename agent
agents-rename-agent-info = Runs once, unable to change the worktree, to name it from its commits and staged changes. The project's agent is the one its tabs start, run at its own model and effort.
agents-rename-effort = Rename effort
agents-rename-effort-info = How hard the model thinks. An agent with no effort flag runs at its own default, and this is greyed.
agents-rename-model = Rename model
agents-rename-model-info = A model this agent's recent releases take. The agent's default is whatever its own settings name.
agents-section-preferred = Preferred agent
agents-add-help = Add the hooks to { $path }
agents-remove-help = Remove the hooks from { $path }
agents-show-help = Show { $contents }
agents-update-help = Update the hooks in { $path }
agent-hooks-installed-in = Installed in { $path }
agent-hooks-json = JSON
agent-hooks-plugin = Plugin
agent-hooks-reports = { $agent } reports Working, Waiting on you and Done through its hooks.
agent-hooks-reports-no-waiting = { $agent } reports Working and Done through its hooks, which say nothing while it waits for you.
agent-hooks-ours-alone = { $path } is Multishell's own file: adding the hooks writes it and removing them deletes it.
agent-hooks-shared = Other hooks in { $path } stay, and the first write keeps a copy.
agent-hooks-trust = Run { $command } in { $agent } once to trust Multishell's.
error-agent-hooks-unchanged-title = The hooks were not changed
error-agent-hooks-unknown-agent = { $agent } has no hooks Multishell knows how to write.
error-agent-hooks-no-home = There is no home folder to find Multishell's helper in.
error-agent-hooks-file-failed = { $path } could not be read or written: { $reason }
error-settings-shape-title = That settings file is not a JSON object
error-settings-shape-message = { $path } holds something else at its top level, so Multishell will not rewrite it. Show the JSON with the document button beside the agent in Settings, and add the entries yourself.
error-unknown-hooks-title = That settings file has hooks Multishell does not recognise
error-unknown-hooks-message = { $path } holds something under { $section }.{ $event } that is not the list of hooks the agent documents, and writing ours there would lose it. Show the JSON with the document button beside the agent in Settings, and add the entries yourself.
error-unknown-hooks-section-message = { $path } holds something under { $section } that is not the object of events the agent documents, and writing ours there would lose it. Show the JSON with the document button beside the agent in Settings, and add the entries yourself.
error-unparsable-settings-title = That settings file is not plain JSON
error-unparsable-settings-message = { $path } has something in it Multishell cannot read back, such as a comment or a trailing comma, and rewriting the file would lose it. Show the JSON with the document button beside the agent in Settings, and add the entries yourself.
appearance-file-font = File font
appearance-file-font-info = Monospaced families first, then the rest. Applies to every open file tab.
appearance-file-size = File size
appearance-file-size-info = A file tab's text, apart from the UI size. Applies to every open file tab.
appearance-font-info = Monospaced families first, then the rest, since some programming fonts are not marked fixed-pitch. Applies to every open terminal.
appearance-open-folder = Open Folder
appearance-reload-themes = Reload theme files
appearance-points = { $size } pt
appearance-section-file-tabs = File tabs
appearance-section-interface = Sidebar, tabs and headers
appearance-section-terminal = Terminal
appearance-section-theme = Theme
appearance-terminal-font = Terminal font
appearance-terminal-size = Terminal size
appearance-terminal-size-info = Terminal text. Applies to every open terminal.
appearance-theme = Theme
appearance-theme-files = Theme files
appearance-theme-files-info = Any .json in the folder appears in the list. The examples/ subfolder holds the built-ins to copy from; nothing in there is loaded.
appearance-theme-info = Colours the terminals, sidebar, tabs and panels. The built-in themes are listed with every .json in the theme files folder, and one saved there is drawn at once.
appearance-ui-font = UI font
appearance-ui-font-info = The sidebar's, the tabs', the headers' and the panels'. Code, paths and the settings window keep their own.
appearance-ui-size = UI size
appearance-ui-size-info = Sidebar, tabs and header. Row heights follow it.
debug-app-activity = App Activity
debug-app-part-file-tabs = File tabs, { $count } open, estimated
debug-app-part-gpu = GPU
debug-app-part-freed-heap = Freed heap malloc keeps
debug-app-part-heap-in-use = Heap in use
debug-app-part-libraries-and-other = Libraries, stacks and other
debug-app-row = Multishell
debug-axis-now = now
debug-bytes = { $count ->
    [one] { $count } byte
   *[other] { $count } bytes
}
debug-cli-activity = CLI Activity
debug-column-activity = Activity
debug-column-command = Command
debug-column-count = Count
debug-column-mean = Mean
debug-column-mean-memory = Mean memory
debug-column-peak-memory = Peak memory
debug-column-processes = Processes
debug-column-runs = Runs
debug-column-self = Self
debug-column-slowest = Slowest
debug-column-slowest-in = Slowest in
debug-column-tab = Tab
debug-column-thread = Thread
debug-column-threads = Threads
debug-column-total = Total
debug-column-worktree = Worktree
debug-column-written = Written
debug-count-and-self = { $count } · { $memory } self
debug-cpu-breakdown = CPU Breakdown
debug-file-events-detail = Directories the file watcher reported changed
debug-frames-per-second = { $frames } fps
debug-location = { $project } / { $worktree }
debug-main-thread = Main thread
debug-many-bytes = { $count } bytes
debug-memory-breakdown = Memory Breakdown
debug-memory-breakdown-caption = By { $sort }; Self and Total count RAM and GPU memory together
debug-memory-pressure-detail = System-wide; past Normal, macOS takes freed memory back
debug-memory-pressure-detail-linux = System-wide, by how long programs waited for memory
debug-metric-cli-activity = CLI Activity
debug-metric-cpu = CPU
debug-metric-disk = Disk
debug-metric-file-events = File Events
debug-metric-frame-rate = Frame Rate
debug-metric-memory = Memory
debug-metric-memory-pressure = Memory Pressure
debug-metric-open-files = Open Files
debug-metric-peak-memory = Peak Memory
debug-metric-state-reports = State Reports
debug-metric-threads = Threads
debug-metric-wakeups = Wakeups
debug-milliseconds = { $figure } ms
debug-no-app-activity = No reports or saves in this range
debug-no-cli-activity = Nothing ran in this range
debug-no-memory = Zero KB
debug-no-threads = No thread readings in this range
debug-no-value = –
debug-open-files-detail = Files, pipes and sockets the app holds
debug-other-processes-row = Other processes
debug-other-processes-subtitle = Git runs, hooks and panes not matched to a tab
debug-other-threads = Other threads
debug-pause = Pause
debug-peak-memory-detail = The app at its largest since launch
debug-per-second = { $figure }/s
debug-percent = { $figure }%
debug-pressure-critical = Critical
debug-pressure-normal = Normal
debug-pressure-warning = Warning
debug-process-count = { $count ->
    [one] { $count } process
   *[other] { $count } processes
}
debug-quick-cpu = CPU
debug-quick-disk = Disk/s
debug-quick-help = Open Debug Info
debug-quick-memory = Memory
debug-range = Range
debug-range-caption = Last { $range }, by { $sort }
debug-range-fifteen-minutes = 15 min
debug-range-fifteen-minutes-ago = 15 min ago
debug-range-five-minutes = 5 min
debug-range-five-minutes-ago = 5 min ago
debug-range-one-minute = 1 min
debug-range-one-minute-ago = 1 min ago
debug-reports-handled = Handled in { $mean } mean, { $slowest } slowest
debug-run-count = { $count ->
    [one] { $count } run
   *[other] { $count } runs
}
debug-run-memory-summary = Memory { $mean } mean, { $peak } peak
debug-runs-under-way = { $count } running
debug-seconds = { $figure } s
debug-self-of-total = { $own } self of { $total }
debug-series-app = App
debug-series-child-processes = Child processes
debug-series-disk-read = Read
debug-series-disk-written = Written
debug-series-main-thread = Main
debug-series-other-interrupt-wakeups = Other interrupts
debug-series-other-threads = Other
debug-series-package-idle-wakeups = Package idle
debug-series-terminals = Terminals
debug-sort-activity = activity
debug-sort-bytes-written = bytes written
debug-sort-command = command
debug-sort-count = count
debug-sort-cpu-time = total CPU time
debug-sort-mean-duration = mean time
debug-sort-mean-peak-memory = mean memory
debug-sort-mean-percent = mean CPU
debug-sort-peak-memory = peak memory
debug-sort-process-count = processes
debug-sort-runs = runs
debug-sort-self-memory = self memory
debug-sort-slowest-duration = slowest time
debug-sort-slowest-location = where the slowest ran
debug-sort-tab = tab
debug-sort-thread = thread
debug-sort-thread-count = threads
debug-sort-total-duration = total time
debug-sort-total-memory = total memory
debug-sort-worktree = worktree
debug-split-cpu = Main { $main } · Terminals { $terminals } · Other { $other } · Child processes { $children }
debug-split-disk = Read { $read } · Written { $written }
debug-split-memory = App { $app } · Terminals { $terminals } · Child processes { $children }
debug-split-wakeups = Interrupt { $interrupts }, of which package idle { $idle }
debug-stalled-seconds = { $count ->
    [one] { $count } second with a frame over { $threshold }
   *[other] { $count } seconds with a frame over { $threshold }
}
debug-state-reports-handled = State reports handled
debug-state-saves = State saves
debug-subtitle-count-and-self = { $subtitle } · { $count } · { $memory } self
debug-terminal-row = Terminal
debug-terminal-threads = Terminals
debug-thread-count = { $count ->
    [one] { $count } thread
   *[other] { $count } threads
}
debug-thread-summary = { $threads } · mean { $mean }
debug-time-count = { $count ->
    [one] { $count } time
   *[other] { $count } times
}
debug-timing-summary = { $count } · mean { $mean } · slowest { $slowest }
debug-timing-summary-in = { $timing } in { $location }
debug-title = Debug Info
debug-total-row = Total, app and child processes
debug-unnamed-thread = Unnamed
debug-written = { $memory } written
diff-algorithm-histogram = Histogram
diff-algorithm-minimal = Minimal
diff-algorithm-myers = Myers (git's default)
diff-algorithm-patience = Patience
general-editor = Editor
general-editor-command-info = Run as a new tab in the worktree through your login shell. {"{"}path{"}"} is the worktree's path, or a text file's whose link you clicked, inside quotes or out, and is appended if absent.
general-editor-command-prompt = code-insiders {"{"}path{"}"}
general-editor-info = What Open in Editor{ $keys } and a ⌘-clicked text file's link use. Found by bundle identifier, or by a command on the login shell's PATH; a terminal editor opens as a new tab.
general-section-editor = Open in editor
general-section-files-panel = Files panel
general-section-storage = Storage
general-show-hidden-files = Show hidden files
general-show-hidden-files-info = On, the Files panel lists what git ignores, greyed, and the quick switcher finds those files. Off, git's ignored files are neither read nor listed.
general-state-file = State file
general-state-file-info = Projects, worktrees, tabs and these settings. Running shells are not saved.
hook-variable-branch = Its branch
hook-variable-port = First port of its block
hook-variable-project-name = Repository folder name
hook-variable-project-path = Repository root
hook-variable-worktree-path = The worktree created or removed
hooks-copied-paths = Copy into new worktrees
hooks-copied-paths-info = Copied from the repository into the new worktree before the post-create hook. One path per line from the repository root; * and ? match within a name. A list in { $file } fills a blank one.
hooks-create = Create
hooks-delete = Delete
hooks-environment = Environment
hooks-environment-info = Each script runs as sh with these variables, started by the project's shell: your startup files' exports reach it, their functions and aliases do not. The first failing line stops it.
hooks-linked-paths = Link into new worktrees
hooks-linked-paths-info = Symlinked from the new worktree to the repository's own copy, so node_modules or a build cache is shared. Same paths and patterns as the copy list. A list in { $file } fills a blank one.
hooks-post-create = Post-create
hooks-post-create-info = Runs in the new worktree after git worktree add. A failure is reported; the worktree stays.
hooks-post-delete = Post-delete
hooks-post-delete-info = Runs in the repository after git worktree remove, once the directory is gone.
hooks-pre-create = Pre-create
hooks-pre-create-info = Runs in the repository before git worktree add, with MULTISHELL_WORKTREE_PATH set to the planned path and MULTISHELL_PORT unset. A non-zero exit stops the create; git is never asked.
hooks-pre-delete = Pre-delete
hooks-pre-delete-info = Runs in the worktree before git worktree remove, after the confirmation, or in the repository when the directory is already gone. A non-zero exit stops the removal; the worktree stays.
icon-group-animals = Animals
icon-group-code = Code
icon-group-data = Data
icon-group-devices = Devices
icon-group-files = Files
icon-group-infra = Infra
icon-group-media = Media
icon-group-nature = Nature
icon-group-network = Network
icon-group-symbols = Symbols
icon-group-time = Time
icon-group-tools = Tools
icon-group-travel = Travel
icon-group-work = Work
icon-picker-folder = Folder
indicator-staged = Staged Only
indicator-staged-unstaged = Staged & Unstaged
inherited-detected = Detected: { $branch }
inherited-detecting = Detecting…
inherited-from-file = From { $file }
inherited-default = Default
inherited-not-detected = Not detected
inherited-off = Off
inherited-on = On
integrations-checking = Asking { $tool }…
integrations-circleci-info = Each worktree's newest CircleCI run, read through circleci every two minutes while Multishell is in front, and every minute while one is running.
integrations-circleci-label = Show CircleCI runs
integrations-github-info = Each worktree's pull request, read through gh every two minutes while Multishell is in front. A merged one marks its branch as landed.
integrations-github-label = Show GitHub pull requests
integrations-logged-out = { $tool } is not logged in. Run { $tool } auth login in a terminal.
integrations-no-login = It did not say whether it is logged in.
integrations-no-version = It did not say which version it is.
integrations-needs-git = { $tool } is installed, but nothing is read without git.
integrations-not-installed = { $homebrew ->
    [yes] { $tool } is not on your login shell's PATH. Install it with brew install { $tool }.
   *[no] { $tool } is not on your login shell's PATH.
}
integrations-not-configured = This repository has no { $service } configuration, so no runs are read.
integrations-not-hosted = This repository is not on { $service }, so nothing is read.
integrations-ready = { $tool } { $version }, logged in.
integrations-ready-as = { $tool } { $version }, logged in as { $account }.
integrations-too-old = { $homebrew ->
    [yes] { $tool } { $version } is too old: version { $minimum } or later is needed. Run brew upgrade { $tool }.
   *[no] { $tool } { $version } is too old: version { $minimum } or later is needed.
}
integrations-unreadable = { $tool } said: { $said }
label-agents = Agents
label-command = Command
about-licence = Licensed under the GNU AGPL v3.
about-version = Version { $version }
about-version-and-commit = Version { $version } ({ $commit })
menu-about = About Multishell
menu-actions = Actions
menu-arrange-in-front = Arrange in Front
menu-bring-all-to-front = Bring All to Front
menu-close-find = Close Find
menu-close-pane = Close Pane
menu-close-tab = Close Tab
menu-cut = Cut
menu-edit = Edit
menu-file = File
menu-find = Find
menu-find-item = Find…
menu-find-next = Find Next
menu-find-previous = Find Previous
menu-enable-debug-tools = Enable Debug Tools
menu-full-screen = Enter Full Screen
menu-focus-next-group = Focus Next Group
menu-focus-next-pane = Focus Next Pane
menu-focus-previous-group = Focus Previous Group
menu-focus-previous-pane = Focus Previous Pane
menu-help = Help
menu-hide = Hide Multishell
menu-hide-others = Hide Others
menu-minimize = Minimize
menu-minimize-all = Minimize All
menu-move-tab-to-new-group = Move Tab to New Group
menu-new-project = New Project…
menu-new-tab = New Tab
menu-next-tab = Next Tab
menu-paste = Paste
menu-previous-tab = Previous Tab
menu-redo = Redo
menu-review-pane = Review Pane
menu-select-all = Select All
menu-services = Services
menu-settings = Settings…
menu-show-all = Show All
menu-show-hidden-files = Show Hidden Files
menu-split-down = Split Down
menu-split-right = Split Right
menu-terminal = Terminal
menu-theme = Theme
menu-undo = Undo
menu-window = Window
menu-zoom = Zoom
menu-zoom-all = Zoom All
notifications-attention-info = An agent stopped for a permission prompt or a question.
notifications-done-info = An agent finished its turn, or a shell command exited cleanly. A command that ran under { $seconds } seconds is not reported.
notifications-error-info = An agent's turn failed, or a shell command exited non-zero. A command that ran under { $seconds } seconds is not reported.
notifications-not-asked = { $shown_tab } Permission is asked for the first time you turn one of these on.
notifications-refused = Notifications from Multishell are turned off, so these do nothing until they are allowed again.
notifications-refused-at = Notifications from Multishell are turned off in { $location }. Turn them on there, or these do nothing.
notifications-section-states = Reported states
notifications-shown-tab = The active tab on screen does not send notifications while you are working in Multishell.
notifications-which-tabs = A tab you are not looking at posts a notification when it reports one of these.
option-agent-default-effort = The agent's default effort
option-agent-default-model = The agent's default model
option-custom-command-item = Custom command…
option-custom-path = Custom path…
option-login-shell = Login shell ({ $shell })
option-login-shell-not-installed = Login shell ({ $shell }) (not installed)
option-none = None
option-not-installed = { $name } (not installed)
option-project-agent = The project's agent
option-shell-path = { $name }  { $path }
option-system-font = System
option-system-monospace = System monospace
platform-notification-settings = System Settings > Notifications
project-action-done = done
project-action-failed = failed
project-action-running-for = running { $elapsed }
project-action-restart-button = Restart
project-action-restart-message = Something is still running in its tab. Restarting stops it first.
project-action-restart-title = Restart { $name }?
project-active-first-info = Whether this project's worktrees with a terminal open, or with a reported state, are listed above the rest, whatever the global says.
project-auto-start-create-info = Whether the New Worktree sheet starts with Start an agent on for this project, whatever the global says.
project-auto-start-tab-info = Whether New Tab, and the first tab of a worktree turned to here, start the agent, whatever the global says.
project-branch-prefix = Branch prefix
project-branch-prefix-info = Prepended to branch names typed in the new-worktree sheet for this project. Override on and left blank means no prefix.
project-column-global = Global
project-column-override = Override
project-default-branch = Default branch
project-default-branch-info = The branch this project's work is merged into; a worktree whose branch has landed on it gets a badge. Detected from origin/HEAD, then origin/main, origin/master, main, master.
project-default-shell = Default shell
project-default-shell-info = New tabs in this project's worktrees run this shell instead of the global choice. Its hooks start in it for your startup files, then run as sh.
project-flags = CLI flags
project-flags-info = Added to this project's agent command line instead of the global flags. Blank runs it with none, whatever the global passes.
project-icon-info = Drawn in the sidebar, the header and the project picker in place of the folder. The arrows walk the grid and Return picks.
project-icon-label = Icon
project-icon-from-file = From { $file }. A choice here replaces it.
project-no-tint = No tint
project-open-on-create-info = Whether a worktree created here opens a terminal once the create, and any post-create hook, is done, whatever the global says.
project-open-on-select-info = Whether turning to a worktree here with no tabs starts its first shell, whatever the global says. A worktree just created is the setting below's to decide.
project-override-help = Override "{ $setting }" for this project
project-override-same = Same
project-override-start = Override
project-open-global = Open { $page } in All Projects
project-preferred-agent = Preferred agent
project-preferred-agent-info = New Agent Tab{ $keys } in this project's worktrees starts this agent instead of the global one. None opts the project out.
project-refresh-from-git = Refresh from git
project-remove-info = Takes the project out of the sidebar and closes its terminals, after asking. Nothing on disk is touched.
project-export-info = Writes this project's settings, hooks and file lists, as they are in effect, to { $file } at the repository root for the team to commit. Anyone who adds the repository gets them as defaults.
project-repository = Repository
project-send-conflicts-info = Whether conflicts from a merge or rebase here open a new tab running this project's agent, whatever the global says. Greyed while the project has no agent.
project-sort-worktrees = Sort worktrees
project-sort-worktrees-info = The order this project's worktree rows are listed in, whatever the global says. The main worktree, and the one on the default branch, stay at the top.
project-table-new-worktrees = New worktrees
project-table-sidebar = Sidebar
project-table-updating = Updating from base
project-tint-info = One of the theme's sixteen project icon colours, so a later theme change recolours the icon with it.
project-tint-label = Tint
project-tint-slot = { $slot ->
    [0] Black
    [1] Red
    [2] Green
    [3] Yellow
    [4] Blue
    [5] Magenta
    [6] Cyan
    [7] White
    [8] Bright black
    [9] Bright red
    [10] Bright green
    [11] Bright yellow
    [12] Bright blue
    [13] Bright magenta
    [14] Bright cyan
   *[15] Bright white
}
project-use-global = Use the value in the Global column
project-worktree-path = Worktree path
project-worktree-path-info = Where this project's worktrees are created. {"{"}project{"}"} is the repository folder name, ~ is home. Relative paths start at the repository. A value the repository ships fills a blank one here.
project-worktrees-discovered = { $count } discovered
project-worktrees-label = Worktrees
settings-actions = Actions
settings-agent-hooks = Agent hooks
settings-agent-needed-above = Needs a preferred agent. Pick one above.
settings-agent-needed-all-projects = Needs a preferred agent. Pick one in Agents > Agent settings.
settings-agent-needed-project = Needs a preferred agent. Pick one on this project's Agents page.
settings-agent-settings = Agent settings
settings-all-projects = All Projects
settings-appearance = Appearance
settings-applies-to-all = Applies to every project
settings-general = General
settings-hooks = Hooks
settings-integrations = Integrations
settings-no-results = No Results for “{ $query }”
settings-no-results-help = Check the spelling or try a new search.
settings-notifications = Notifications
settings-pages = Pages
settings-part-crumb = › { $part }
settings-part-title = { $page } › { $part }
settings-scope = Show settings for
settings-search = Search
settings-shortcuts = Shortcuts
settings-shortcuts-edit = Edit
settings-shortcuts-file = File
settings-shortcuts-terminal = Terminal
settings-shortcuts-view = View
settings-terminal = Terminal
settings-worktrees = Worktrees
settings-worktrees-existing = Existing worktrees
settings-worktrees-new = New worktrees
shell-path-blank = Blank, so tabs run the login shell, { $shell }.
shell-path-not-executable = Nothing executable at that path; a new tab would fail to start.
shortcuts-change-help = Type new keys for { $command }
shortcuts-column-default = Default
shortcuts-column-yours = Yours
shortcuts-default-taken = { $keys } is { $command } now, so this has no shortcut.
shortcuts-fixed = Fixed
shortcuts-in-parentheses = {" "}({ $keys })
shortcuts-none = None
shortcuts-recording-hint = Esc cancels, ⌫ removes the shortcut.
shortcuts-recording-hint-linux = Esc cancels, Backspace removes the shortcut.
shortcuts-refused-edits-text = These keys move, select or delete in every text field. Add ⌥, or a different modifier.
shortcuts-refused-edits-text-linux = These keys move, select or delete in every text field. Try other modifiers.
shortcuts-refused-fixed = { $keys } is { $command }, which cannot change.
shortcuts-refused-needs-modifier = A shortcut needs ⌘, ⌃ or ⌥, unless it is an F-key.
shortcuts-refused-needs-modifier-linux = A shortcut needs Ctrl, Alt or Super, unless it is an F-key.
shortcuts-refused-option-character = ⌥ with a character types a character on many layouts. Add ⌘ or ⌃.
shortcuts-refused-option-edits-text = ⌥ with this key moves, deletes or breaks a line in every text field. Add ⌘ or ⌃.
shortcuts-refused-program-key = { $keys } belongs to the program in a pane, so it cannot be used here.
shortcuts-refused-reserved = { $keys } is { $purpose }, so it cannot be used here.
shortcuts-replace = Replace
shortcuts-reserved-accessibility-shortcuts = the Accessibility Shortcuts panel
shortcuts-reserved-app-switcher = the app switcher
shortcuts-reserved-app-switcher-backwards = the app switcher, backwards
shortcuts-reserved-app-windows = the app's windows
shortcuts-reserved-cancel = Cancel
shortcuts-reserved-dock-hiding = the Dock's hiding
shortcuts-reserved-emoji-and-symbols = Emoji & Symbols
shortcuts-reserved-finder-search = a Finder search
shortcuts-reserved-full-screen = Enter Full Screen
shortcuts-reserved-help-search = the Help menu's search
shortcuts-reserved-hide = Hide Multishell
shortcuts-reserved-hide-others = Hide Others
shortcuts-reserved-lock-screen = Lock Screen
shortcuts-reserved-log-out = Log Out
shortcuts-reserved-log-out-now = Log Out without asking
shortcuts-reserved-look-up = Look Up
shortcuts-reserved-minimize = Minimize
shortcuts-reserved-minimize-all = Minimize All
shortcuts-reserved-mission-control = Mission Control
shortcuts-reserved-new-window = kept by macOS
shortcuts-reserved-next-input-source = the next input source
shortcuts-reserved-previous-input-source = the previous input source
shortcuts-reserved-quit = Quit Multishell
shortcuts-reserved-screenshot = a screenshot
shortcuts-reserved-screenshot-of-area = a screenshot of an area
shortcuts-reserved-screenshot-of-area-to-clipboard = a screenshot of an area to the clipboard
shortcuts-reserved-screenshot-to-clipboard = a screenshot to the clipboard
shortcuts-reserved-screenshot-tools = the screenshot tools
shortcuts-reserved-send = a review comment's Send
shortcuts-reserved-settings = Settings
shortcuts-reserved-show-all-tabs = Show All Tabs
shortcuts-reserved-space-left = the Space to the left
shortcuts-reserved-space-right = the Space to the right
shortcuts-reserved-spotlight = Spotlight
shortcuts-reserved-voice-over = VoiceOver
shortcuts-reserved-window-cycling = the next window
shortcuts-reserved-window-cycling-backwards = the previous window
shortcuts-reset-help = Back to the default, { $keys }
shortcuts-restore = Restore
shortcuts-restore-defaults = Restore Defaults
shortcuts-restore-question = Restore every shortcut?
shortcuts-shell-back-one-character = back one character
shortcuts-shell-clear-screen = clear screen
shortcuts-shell-delete-line = delete line
shortcuts-shell-delete-to-end-of-line = delete to end of line
shortcuts-shell-delete-word = delete word
shortcuts-shell-end-of-line = end of line
shortcuts-shell-forward-one-character = forward one character
shortcuts-shell-history-search = history search
shortcuts-shell-next-command = next command
shortcuts-shell-paste-deleted = paste of deleted text
shortcuts-shell-previous-command = previous command
shortcuts-shell-start-of-line = start of line
shortcuts-shell-swap-characters = swap of two characters
shortcuts-taken = { $keys } is { $command }. Replace leaves { $command } with no shortcut.
shortcuts-type = Type shortcut
shortcuts-warning = Programs in a pane no longer get { $keys }.
shortcuts-warning-shell = Programs in a pane no longer get { $keys }, the shell's { $purpose }.
terminal-default-shell = Default shell
terminal-default-shell-info = What new tabs run. Project hooks start in it for your startup files, then run as sh. Running terminals keep their shell. zsh, bash and fish get the command-status hooks. Any project can override this.
terminal-failed-at-start = This terminal's program failed as soon as it started.
terminal-failed-at-start-close = Press any key to close this terminal.
terminal-failed-at-start-runtime = Runtime:
terminal-failed-at-start-signal = Ended by signal:
terminal-failed-at-start-status = Exit status:
terminal-open-on-create = When a worktree is created
terminal-open-on-create-info = On, a worktree gets its first shell as soon as it is created, or once its post-create hook has finished. Off, it is shown empty unless the sheet starts an agent. Any project can override this.
terminal-open-on-select = When a worktree is selected
terminal-open-on-select-info = On, clicking a worktree with no tabs starts its first shell, or the agent where auto-start on tab open is on. A worktree just created is the setting below's to decide. Any project can override this.
terminal-path = Path
terminal-path-info = The shell's executable, for one that is neither in /etc/shells nor on the login shell's PATH. Run as a login shell like any other choice.
terminal-path-prompt = /opt/homebrew/bin/nu
terminal-section-first-terminal = Open a terminal
terminal-section-new-tabs = New tabs
worktrees-branch-prefix = Branch prefix
worktrees-branch-prefix-info = Prepended to branch names typed in the new-worktree sheet. An existing branch keeps its name. Any project can override it.
worktrees-confirm-removal = Ask before removing a worktree
worktrees-confirm-removal-info = Asks before a removal, counting uncommitted changes and open terminals. Off, a removal still asks about the branch unless the branch toggle settles it.
worktrees-delete-branch = Always delete the branch with its worktree
worktrees-delete-branch-info = Runs git branch -d once the post-delete hook has run. Off, removing a worktree asks whether the branch goes too. A branch with commits nothing else has is offered again forced.
worktrees-diff-algorithm = Diff algorithm
worktrees-diff-algorithm-info = How every diff, the badge's line counts included, matches old lines to new; one edit can count differently under each. Your own git config is not read, so a setting counts the same for everyone.
worktrees-example-branch-name = tabs
worktrees-hook-timeout = Hook timeout
worktrees-hook-timeout-info = How long a project hook may run before it is stopped and reported, in seconds. Cancel on the pane ends one sooner; 0 is no limit.
worktrees-indicator = Git status indicator
worktrees-indicator-info = What the badge on a worktree row and a board card counts. Staged & Unstaged counts every line in the working tree; Staged Only counts what git diff --cached shows. Uncountable files follow a ~.
worktrees-path = Worktree path
worktrees-path-info = Where each project's worktrees are created. Absolute, or relative to the repository. {"{"}project{"}"} is the repository folder name, ~ is home. Default ../{"{"}project{"}"}-worktrees. Any project can override it.
worktrees-port-block-size = Port block size
worktrees-port-block-size-info = How many ports each worktree's block holds. A project counts up from MULTISHELL_PORT, a web server on + 1 and so on. A block that would end past 65535 is not given.
worktrees-port-block-start = Starting port
worktrees-port-block-start-info = Each worktree gets a block of ports from here, its first in MULTISHELL_PORT and {"{"}{"{"}port{"}"}{"}"}. A change moves every block's ports; open shells keep theirs until reopened.
worktrees-without-ports = No port block ending by { $highest } is left for { $names }, so MULTISHELL_PORT is unset there.
worktrees-without-ports-many = { $names }, and { $last }
worktrees-without-ports-name = { $worktree } ({ $project })
worktrees-without-ports-two = { $first } and { $last }
worktrees-ports = ports
worktrees-prefix-example = A branch typed as "{ $typed }" is named { $branch }.
worktrees-prefix-none = None
worktrees-seconds = seconds
worktrees-section-change-counts = Change counts
worktrees-section-creating = Creating
worktrees-section-ports = Ports
worktrees-section-removing = Removing
worktrees-section-updating = Updating from base
worktrees-send-conflicts = Send conflicts to the agent
worktrees-send-conflicts-info = When a merge or rebase from the base stops on conflicts, open a new tab running the preferred agent on them. Greyed until Agents names one; off, conflicts wait for Send Conflicts To.
worktrees-trash-removed = Move a removed worktree to the Trash
worktrees-trash-removed-info = On, the directory and any uncommitted work can be put back from the Trash. Off, it is deleted outright, for trees too large to keep there. A volume with no Trash deletes it either way.
project-merge-base-finding = Finding the branch merges are measured against…
project-no-merge-base = No branch to measure merges against, so no worktree is badged as merged.
project-merges-measured = Merges are measured against { $branch }.
project-prefix-example = A branch typed as "{ $typed }" is named { $branch } and goes to { $path }.
project-prefix-example-from-file = A branch typed as "{ $typed }" is named { $branch } and goes to { $path }. The prefix comes from { $file }.
project-resolves-to = Resolves to { $path }.
project-resolves-to-from-file = Resolves to { $path }, from { $file }.
dialog-decide-later = Decide Later
error-shared-settings-unreadable = { $file } could not be read: { $error }
error-unreadable-review-title = Review comments could not be read
error-unreadable-review-message =
    It was moved to { $backup } in the reviews folder, and its comments are not shown.

    { $error }
error-unmoved-review-message =
    It could not be moved aside, so it stays at { $path } and its comments are not shown.

    { $error }
review-add = Add comment
review-card = { $lines }, { $state }
review-chip-lines-changed = Lines changed
review-chip-outdated = Outdated
review-chip-sent = Sent to { $agent }
review-chip-to-send = To send
review-clear-sent = Clear sent
review-comment-count = { $count ->
    [one] { $count } comment
   *[other] { $count } comments
}
review-comment-on-lines = Comment on Lines…
review-comments-to-send = { $count ->
    [one] { $count } comment to send
   *[other] { $count } comments to send
}
review-comments-waiting = Comments waiting to be sent
review-composer-line = Comment on line { $line }
review-composer-lines = Comment on lines { $first }–{ $last }
review-composer-placeholder = What should the agent change here?
review-composer-removed-line = Comment on removed line { $line }
review-composer-removed-lines = Comment on removed lines { $first }–{ $last }
review-delete = Delete
review-dismiss = Dismiss
review-edit = Edit
review-empty = No comments in this worktree
review-empty-hint = Start one with the + left of a line number in a file tab, or a drag down the + column.
review-handoff-introduction = Address each review comment below. Each names a file and lines in this worktree, quotes the code it is about, and says what to change.
review-handoff-lines-changed = These lines have changed since this comment was written.
review-handoff-removed-lines-base = removed { $lines } from the base branch
review-handoff-removed-lines-head = removed { $lines } from HEAD
review-handoff-sentence = Address the review comments in { $path }
review-line = Line { $line }
review-lines = Lines { $first }–{ $last }
review-quote-heading = When you wrote it, the lines read:
review-removed-line = Removed line { $line }
review-removed-lines = Removed lines { $first }–{ $last }
review-save = Save
review-scope-branch = (Branch)
review-scope-modified = (Modified)
error-unreadable-shared-settings-title = Settings not exported
error-unreadable-shared-settings-message =
    { $file } is not JSON Multishell can read, so Export left it as it is: rewriting it would lose what it holds. Fix the file, or remove it, and export again.

    { $error }
shared-settings-title = Trust what { $project }'s { $file } asks for?
shared-settings-message = The repository asks for this. A hook runs through your shell when a worktree is created or removed, where your own hook for that stage is blank. A linked or copied path is read from your checkout into each new worktree, including files git does not track. An agent it starts runs with your own flags. An action runs through your shell when you pick it.
sheet-more-below = Scroll to read the rest
shared-settings-trust = Trust
shared-settings-stop-trusting = Stop Trusting
shared-settings-create-run = Its hooks and file lists are used where yours are blank.
shared-settings-create-ignored = Its hooks and file lists are shown in grey below and are not used.
shared-settings-create-info = The repository ships hooks and file lists in { $file }. They stay off until you trust them, and an edit asks again. A whitespace-only hook or list of yours turns the repository's off.
shared-settings-hooks-run = Its hooks are used where yours are blank.
shared-settings-actions-run = Its actions run beside the ones added here.
shared-settings-actions-ignored = Its actions are listed below and do not run.
shared-settings-actions-info = The repository ships actions in { $file }. They stay off until you trust them, and an edit asks again. An action added here with the same name runs in its place.
shared-settings-delete-ignored = Its hooks are shown in grey below and are not used.
shared-settings-environment-ignored = Its hooks are not used until you trust them.
shared-settings-hooks-info = The repository ships hooks in { $file }. They stay off until you trust them, and an edit asks again. A whitespace-only hook of yours turns the repository's off.
shared-settings-decline = Ignore
shared-settings-worktree-directory = worktree directory
shared-settings-pre-create = pre-create
shared-settings-post-create = post-create
shared-settings-pre-delete = pre-delete
shared-settings-post-delete = post-delete
shared-settings-linked = linked
shared-settings-copied = copied
shared-settings-actions = actions
shared-settings-starts-agent = start the agent in a worktree's first tab
shared-settings-starts-agent-on-create = start the agent in each new worktree
shared-settings-opens-terminal = open a terminal when a worktree is turned to
shared-settings-opens-terminal-on-create = open a terminal in each new worktree
