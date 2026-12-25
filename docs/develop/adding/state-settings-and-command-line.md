# State, settings and the command line

What a command-line request, a persisted field, a setting or runtime state needs
beyond the code itself. Paths are from `crates/`.

## The command line

- **A request** is a `ControlRequest` case in
  `multishell-daemon/src/control/request.rs`, its parsing in its group's file
  under `multishell-cli/src/commands/`, its help in `usage/texts.rs`, and its
  answer in its group's file under `multishell/src/window_requests/`. Give it a
  line in `each_command_asks_for_what_its_words_say`, in
  `multishell-cli/tests/command_line/control.rs`.
- **A change to the wire moves `PROTOCOL_VERSION`**, since the app and a host's
  daemon exchange these types too. `CONTROL_PROTOCOL_VERSION`, between a helper
  and its app, moves only when a request already there comes to mean something
  else.
- **A request does what its menu item or click does**, through the same
  function. Where the click would ask first, the request is refused instead:
  over a working agent it takes `--force` and is refused with `AgentWorking`
  without it. Any other forcing, such as a branch delete git would refuse, gets
  a flag of its own.
- **A request that runs long stops when the helper hangs up**, as Ctrl+C does.
- **A refusal** is a `ControlRefusal` case in `control/reply.rs` and its English
  in the helper's `control/refusal_wording.rs`, naming the command that gets
  past it where there is one. The app's catalogue takes none.
- **A key `panes key` names** goes in `ControlKey::NAMES`, spelled as GPUI
  spells it. A test fails for one the terminal's encoder does not know.

## Persisted fields

- **Every field decodes with a default**, an enum value this build does not know
  included, so an older or newer build's file still loads. Add the case to that
  type's own tests.
- **A field on `SavedWorkspace` is read through `StoredWorkspace`.** The reading
  decides what a wrong type costs: `tolerant` in `shared/decoding.rs` costs that
  value alone, a lossy list drops the one broken element, and a plain field
  fails the whole file, which is then moved aside.
- **A key is never renamed.** `#[serde(rename)]` keeps it when the field is.
- **A field that holds an id of something else is repaired on load**, in
  `model/workspace/repair.rs`, and held to `check_invariants` in its
  `test_support`. The random tests there print the seed that broke.
- **A change is a method on `WorkspaceStore`**, in the file under `store/` for
  its kind. It must leave the invariants true, as every change is saved.

## Settings

- **A preference** is the field, its setter in `store/settings.rs`, its control
  in `multishell/src/settings/app_pages.rs`, or its page's own file under
  `app_pages/`, and its row in `window_requests/global_settings_requests.rs`,
  under its state-file key. The row is what `config global` reads: nothing
  forces it, and it must refuse a value the page could not set.
- **A project's own value** is a second field, on `ProjectSettings`, absent
  meaning that it follows the global. Read it through
  `settings/project/layering.rs`, draw it with what it follows from
  `settings/inherited.rs`, and name its key in `SETTABLE_KEYS` or
  `config project` refuses it.
- **One a repository may ship** is also a field of `SharedProjectSettings`,
  written by its `export.rs`. Decide what a blank means there: none, or no
  opinion. A blank hook left as a hook has the trust question ask about an empty
  script.
- **If it runs something or names a path, it is covered by trust**: a
  `TrustCoveredField` or `TrustCoveredStart` case in `trust.rs`, in its `ALL`,
  and its name in the question, in
  `multishell/src/shared_settings/trust_question.rs`. Left out of `ALL`, a
  repository runs it unasked.
- **A path goes in `ConfinedPaths` as well**, or a committed file can reach
  outside its own checkout (design/settings/values-and-trust.md).
- **A page that outgrows its window gets another part**, a `SettingsSection` in
  `settings/location.rs` listed under its page. A page of its own also needs a
  `ControlSettingsPage` for `ui show settings --page`, and its word in that
  command's usage, which nothing forces.
- **A row's words go in the page's search words**, `search_terms` in
  `settings/labels.rs`, or searching Settings for it finds nothing.
- **Help goes behind an (i).** A caption under a control is for a value worked
  out as you look, such as the folder a pattern gives.
- **A notified state** is a place in `NotifiableState::ALL`, the order the page
  lists them in, and a key in the preference's hand-written reading. Failed is
  kept under `error`.

## Runtime state

- **State belongs to what it describes**: a field of the tab's, pane's or
  panel's entity, which goes with it (app-architecture.md). Only what several
  parts read is a GPUI global.
- **A global keyed by a worktree, project or pane must be forgotten with it.**
  Add it to `forget_unlisted` in `unlisted.rs`, which nothing forces. Left out,
  the next worktree made in that folder inherits it.
- **Write a global only when the value changed.** Every observer wakes on a
  write, so a poll that writes the same answer redraws the window each tick.
- **Agent states belong to the daemon.** Change who clears what in its
  `sessions/agent_states`, never in a view.
- **A file this build keeps is on the variant pattern**, named in `StatePaths`,
  so a debug run never touches the installed app's state and two worktrees never
  touch each other's (state-on-disk.md). One a hook reads from outside has its
  path handed over in the environment, as the socket has.
