extension Helper {
  static let worktreeUsage = """
    usage: multishell worktrees list [PROJECT_ID]
        Print every worktree, or one project's, as JSON: its id, its
        project's, its name and path.
    usage: multishell worktrees add [PROJECT_ID] BRANCH [--from REF] [--existing]
                                    [--agent ID] [--prompt TEXT] [--background]
        Create a worktree on a new branch, as the New Worktree sheet does,
        and print its id once it exists, however long the hooks take. With
        no PROJECT_ID, in the project holding the folder this runs in.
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
        --delete-branch deletes its branch too, as
        git branch -d; --force-delete-branch deletes one holding commits no
        other branch has, as git branch -D. Neither deletes the default branch.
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
        where that read failed), the merge badge and the
        branch it landed in, the last commit, any create or remove stage
        under way or failed, with what the hook or git said, a merge or
        rebase stopped there with its conflict count, and the step of an
        update from the base under way.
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

    """
}
