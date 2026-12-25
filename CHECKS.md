# Checks that need the owner

What no test, script or agent can do for the app. TODO.md has the rest of the
work. Each check has a code, so an answer can be as short as "C3 fine" or "C7:
the caret jumps". What a check finds becomes an item in TODO.md, and a check
that passes is taken out of here.

All of them are for the final build, which can be made now.

On the Mac, `make app` builds `target/bundle/debug/Multishell.app`, which keeps
its state apart from the installed app's.

## C. The app on the Mac

A rendered Markdown or SVG page:

- [ ] C11. No white flash as it opens or the theme changes.
- [ ] C12. A menu and a sheet over it, and a divider and a tab dragged across
      it.
- [ ] C13. Pinch zoom, Space, the arrows, Cmd+C, and Cmd+W while the page holds
      the keyboard.
- [ ] C14. Whether a page ever stays blank. In one screenshot run of three its
      cover was still up four seconds after it opened, for no cause found.

The system:

- [ ] C15. VoiceOver, starting with Rename and Show Modified Files on a worktree
      row.
- [ ] C16. A log out with a shell open: it asks as the Dock's Quit does, and
      Cancel calls the log out off.
- [ ] C17. The app used for a while as you would the installed one.
- [ ] C18. In a diff, a find match over a changed word: the match shows alone,
      without the word's own tint. Both would take the text of an added line in
      the default dark theme from 3.25:1 to 1.94:1, so it stays unless you say
      otherwise.

## E. With real accounts and hosts

Tests use scripts and a stand-in ssh in their place.

- [ ] E1. The pull request and CI pages with your own `gh` and `circleci`
      logins.
- [ ] E2. A merge from the app, on a scratch repository.
- [ ] E3. The same pages on a project of a real remote host.
