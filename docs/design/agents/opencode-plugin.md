# The OpenCode plugin

The plugin OpenCode 2 reports through, the service it runs under, a run's end
and how the plugin subscribes.

- **OpenCode 2 alone is supported**: it runs no plugin written for 1.x, so
  serving both would take a second adapter for a line about to go. The plugin is
  at `plugin/multishell.js`, which 2.1.4 scans beside `plugins/`.
- **Under OpenCode's background service a report marks the worktree, not a
  tab.** The service keeps the environment of the tab that first started it, so
  every tab's sessions would name that one. The plugin knows it by `--service`
  in the process's arguments and drops the tab's variables from the service's
  environment. A `multishell` command the agent runs there then follows the
  view, and a server it starts takes no port of that first tab's worktree. Cost:
  two OpenCode tabs in one worktree share one dot.
- **A TUI started with `--standalone` keeps its tab**, as it runs the plugin in
  its own process.
- **A run interrupted by the user is Idle**, as Codex's `Interrupt` is, nothing
  having finished. One ended for inactivity is Failed, never having finished. A
  run superseded by a prompt sent mid-turn reports nothing, the next run
  carrying on. A shutdown is the service going, so it reports nothing and the
  pid poll clears the pane as the service's pid goes.
- **A cancelled child wakes its parent**, which hears of it as a message, so no
  end the plugin sends says it wakes nobody.
- **No hook of the plugin's may throw**: a throw fails the user's prompt or tool
  call.
- **It subscribes to the bus before it registers its hooks**, as the bus replays
  nothing. If a hook fails to register, the subscription is ended before `setup`
  throws: OpenCode counts the plugin as failed, and its loop would read on with
  nothing to stop it.
- **Each session's last Working is kept apart**, or with two sessions in one
  directory one's Done would swallow the other's.
- **The plugin's own comments name no doc path**: an installed plugin reads as
  out of date when its text differs at all, so moving a doc would ask every
  install to Update. `opencode_plugin.rs`, which holds it, names them instead.

## Reviewed and left as is

- **A closed bus stream is not subscribed to again**: nothing shows 2.1.4 ending
  the stream while the plugin runs, and a reload calls `setup` afresh. Unproven,
  so no retry loop.
- **A prompt sent mid-turn starts a turn, emptying the roster**: the prompt
  hook's `delivery` cannot tell it apart, the probe of 2.1.4 showing an idle
  session's first prompt as `steer` too, and whether a superseded run keeps its
  children is unread.
- **Events queued before a hook fails to register may still report**: the window
  is between the subscription and one registration rejecting, and nothing shows
  it reached.
- **`reports_waiting` true for any plugin**: OpenCode's is the only plugin and
  reports Waiting; another would say so when it comes.
- **Under the service a session moving to another worktree clears the dot of the
  one it leaves**, another session's turn there with it: the cost recorded above
  for two OpenCode tabs sharing one dot. Two sessions in one standalone TUI
  share its tab's dot the same way: a child that reported as its own session,
  and whose parent has since moved away, sends its own Idle over the other
  session's turn.
- **"child" and "worker" in the plugin**: a child is OpenCode's session
  relation, by `parentID`; a worker is the roster's entry the app counts.

### Asked both ways

- **A standalone Done lists only its own session's children**, not every
  session's. Two sessions in one standalone TUI share its pane, so one's Done
  drops the other's running children until their next report, which is the cost
  of the shared dot. Only the service, with every tab's sessions in one plugin,
  lists them all.
- **The plugin source test checks each state's report call**, rather than any
  quoted state or nothing: the behaviour suite does not check that each state is
  spelled as the helper takes it.
