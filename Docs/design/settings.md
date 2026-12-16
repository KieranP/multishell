# Settings

- **Project over global; `nil` follows the global.** Blank means absent, since
  "none" and "no opinion" come to the same thing and a second sentinel would
  lose the distinction next load.
- **Four fields take blank as "none"**: worktree path, branch prefix, default
  branch, agent flags. They have no other spelling for it. Cost: a stray empty
  key there is an opinion, not a typo.
- **A repo's `.multishell.json` fills only gaps the user left.** A team default
  must never override a made choice. Of those four, agent flags are the one it
  cannot carry (agents/launch-arguments.md).
- **What it names on disk needs trust; what it draws does not.** "Runs nothing,
  so needs no trust" was wrong: `worktreeDirectory`, `linkedPaths` and
  `copiedPaths` are paths on the reader's machine. A repo could commit
  `worktreeDirectory: ~/.claude/skills` with a `SKILL.md` and install a global
  agent skill on any create, or link `~/.ssh/id_ed25519` into a tree an agent
  reads.
- **A repo turning on an agent or terminal start waits for the yes too**,
  reversing 14674ad9's "runs only what the user chose": the agent starts in a
  checkout the repo wrote, with the reader's flags, unasked. Owner's choice,
  2026-11-26. Turning one off runs nothing, so asks nothing.
- **So a repo's three are confined to the checkout**, once at read time and held
  on the project, since the sidebar asks per row per render. The read, and
  export's write, stamp and confine, run off the main actor: each touches the
  disk, and on a slow volume would hold the window.
- **The directory resolves symlinks**, so a committed link cannot carry it out.
- **Resolved as far as it exists, the rest appended**: the resolver returns a
  path that does not exist unchanged, links and all, and before the first create
  the container never exists. A link to nothing is refused, there being no
  telling where it will lead.
- **The lists are read lexically and must stay strictly under the root**, the
  file not being there yet. A `..` past the depth reached is refused, so
  `../{repo}/x`, back in by the root's own name, is refused where Swift took
  it: mirrored into a worktree, it would land outside it. The daemon's placing
  uses the same rule (`listed_path_stays_inside`).
- **A directory under `~` is refused while the host's home is unknown**:
  unexpanded it reads as a folder named `~` in the checkout, and the create,
  knowing the home, would put it elsewhere.
- **Three guards come first**, or the resolve would land inside:
  `appendingPathComponent` takes `/etc/passwd` as relative, `~` is not expanded,
  and a leading `$` is refused because nothing runs a shell.
- **A refused value is dropped whole and the user's stands.** In a list the
  value is the entry, the rest of the list kept. Pointing outside is the user's
  to do in settings, not the repository's. Cost: a repo can no longer ship
  `../{project}-worktrees`, and the drop is silent.
- **Refusal reaches only what the file ships.** A user's list entry spelled to
  leave the root is skipped and named rather than failing the create (hooks.md),
  and its symlinked sources may lead anywhere. Either list's entry is a path
  inside the repository, mirrored into the worktree; `~` and variables are never
  expanded.
- **A list is wholly the user's or the repo's**, the repo's taken only where the
  user's is blank, so a create decides it once and tells the daemon
  (`FilePlacing::is_repository_list`).
- **A create or a removal reads the file again each time it uses it**
  (`read_project_now`): before it plans the folder, before each hook, before git
  adds and before the lists. The watch's last reading can be older than the
  file, and a branch can commit a symlink without moving the file's bytes. The
  answers are those saved at that moment, so a file edited after a yes runs
  nothing, and the create goes on with the user's own settings. Swift confined
  the copy it had again, once, before the add. Cost: one read of the host per
  use.
- **A create whose folder the file no longer gives is refused**, where its
  pre-create hook pulled a new file or a link into the checkout: the folder was
  already claimed and shown, and the add would follow the link.
- **A create or a removal stops where the file could not be read** and last held
  settings, or was never read: going on would skip a hook that could refuse it.
  One last found absent, or read but not parsed, gave nothing, so stops
  nothing. A watch finding it unreadable in between changes neither.
- **Confinement is not enough.** `copiedPaths: .aws.json` names something inside
  the checkout, and a gitignored `.aws.json` there is not the repo's to ask for.
  So all three wait for the one-time yes the hooks wait for.
- **The question is built from the confined value**, so the dialog never offers
  to trust a line it could not turn on, and a file whose every path is refused
  asks nothing.
- **The stored answer's key is still `sharedHooks`.** Renaming it would drop
  every answer already given.
- **Trust is per file, held against the sha256 of its bytes**, re-read when
  mtime moves. An answer is kept per version of the file: the file is tracked,
  so one answer per project would be asked again on every branch switch.
- **The project's host reads the file and confines it** (`SharedSettingsReading`),
  its disk being the one the paths name, and sends the text whole: the app
  parses and hashes the bytes itself, so a yes is to what the question showed.
  Only a regular file of at most 1 MiB is read, as a repository can commit a
  link to a device.
- **Asked when the user turns to the project**, not as its file is first read,
  or a launch would open with a queue of questions, nor as a create selects its
  worktree. A file edited under the selected project asks at once. Never over
  another sheet or a create; the next turn to the project asks then.
- **A question whose file moved on goes**, edited, deleted or no longer JSON: a
  yes to it would be to bytes the disk no longer has.
- **The question is a sheet, not an alert**: an alert cannot be withdrawn, and
  its text cannot scroll. It says when there is more below, as blank lines
  could hide a command past the box, and spells out characters that hide or
  reorder text. Return ignores, Escape decides later, and Trust has no key.
- **Layering is asked of Core**, `ProjectSettings::layered` through the app's
  `project_in_force`, then `effective_worktree_settings` and
  `agents::effective_id`, never a field read alone. The layered copy is never
  saved, or the file's values would become the user's. The override table is
  the exception, where blank must keep meaning "follow the global".
- **A project page's captions come from the layered values**: where the folder
  resolves, what a typed branch is named and where it goes (through the New
  Worktree sheet's `planned_worktree`), and the branch merges are measured
  against. Where a scan found none, or the folder is gone and is never scanned,
  it says no branch, not that it is still looking.
- **Export writes the settings in force back over the file**, but keeps the
  file's own words where the user wrote none, or exporting would silently drop a
  teammate's committed hook.
- **Export reads the file again first**, and leaves one that will not parse as
  it is, saying why. Built from the last read, it wrote over a pull or an edit
  since, and over a file with a merge conflict in it, with the user's own fields
  alone.
- **Export carries the trust answer to the new digest**, records a yes where
  every word the yes covers is the user's own, and none where no answer was
  given. Comparing the two alone made trusting a file and then exporting it
  revoke the yes.
- **`carryingOver(from:)` covers every gated field, not the hooks alone.**
  Gating the directory and the lists on trust blanked them for an untrusted
  file, and export then wrote the file without those keys.
- **Grey in a hook editor means inherited, nothing else.**
- **Odd shapes, each from a bug**: no prefix on an existing branch; blank
  worktree directory is the default; `.`, `..` and an empty slug become `_`; a
  whitespace-only hook is "none".
- **Export puts the fields over the file's keys, never rebuilds the file.** A
  key this build has no field for, a `$schema` line, a newer build's order and a
  wrong-typed value all survive. Cost: the wrong type stays until someone who
  can read it changes it.
- **Integrations is per project with no global and no repository file**: it
  turns display-only reads off, and a repository without the service already
  shows nothing (services/reads.md).
- **Help goes behind an (i).** Captions doubled every form's height and were
  read once. A caption is left only for a value computed live. The (i) shows
  its help as a tooltip where the pointer rests and in a popover on a click, a
  tooltip alone being easy to miss. A press on the (i) again or anywhere outside
  the popover closes it; Escape does not, as the popover never takes the keys.
- **An (i) holds at most 200 characters once filled in**, leaving what another
  row's (i) says to it. The translation tests and AgentHooksRowTests hold the
  count.
- **A page taller than its window is split, not scrolled.** A grouped form's
  scroller is an overlay, so what is below the fold says nothing, and forcing
  the indicators changes nothing there. Project Hooks' six editors were 973 pt;
  All Projects' agent hooks grow with every agent installed; Shortcuts splits by
  menu (shortcuts.md). All Projects' Worktrees needed 602 pt of 558 once
  Updating from base joined it, so New worktrees holds Creating and Ports and
  Existing worktrees the rest. The parts are sidebar rows under their page, not
  a segmented control in the form, listed only while their page is open (owner,
  2026-11-19). The arrow keys step through the rows listed, a closed page's row
  opening its first part as a click does.
- **One settings window, a sidebar of pages, for All Projects and each
  project.** Chosen over two toolbar-tab windows (2026-11-05) from mockups of
  four designs. A close returns it to All Projects, so Multishell > Settings
  never opens on a project. Cost: two projects can no longer be open side by
  side, and the window is 860 by 640, the mockup's size.
- **The sidebar and page sit in one row the app draws**, a second GPUI window
  with a transparent title bar and the traffic lights at 9, 9, neither resized
  nor minimised. The search is a plain field in a grey well, as the mockup drew
  it. Cmd+W (Ctrl+Shift+W off macOS) closes it; Up and Down step the sidebar.
- **A project's page is a table: the setting, the Global column, the Override
  column.** The global value is read beside the override rather than in a
  caption under a greyed control, three rows becoming one.
- **A button, not a blank field, starts an override**, so the four fields where
  blank is "none" keep that meaning: an override cleared to blank is none, and
  only the arrow returns to following.
- **Default branch's "Detected" is what the scan finds with the override set
  aside**, else the Global column would echo the override back.
- **Search matches a page's title and row labels from a list kept beside the
  page** (`settings::labels::search_terms`). Cost: a row added to a page and not
  to that list cannot be found.
- **The pages are drawn to the mockup in the window's own colours**
  (`SettingsColors`), light or dark as the system is, not as the theme is: the
  mockup drew one look for every theme. `MULTISHELL_SETTINGS_APPEARANCE` forces
  one for a screenshot (Docs/develop/rust-helper.md).
- **Controls are the window's own, on 12 pt text with a 15 pt line**, AppKit's;
  gpui's taller default line made every row 3 pt over its 36 pt minimum.
- **A file's action shows two lines of its command and the rest in a tooltip**,
  which Swift did not have: the page's Trust button covers the part cut off.
- **A field writes the store as it is typed in**, a number only once it is a
  value the store accepts (a port block start or size from Core's lists). Its
  text entity lives while its page shows, so a page reopened reads the store.
- **The editor and agent pop-ups list what their host has**, in the catalogue's
  order, and the chosen one marked where it is missing, so the title never draws
  blank. An agent is not called missing before its host has answered, which one
  not connected never does. macOS finds an application by its bundle id through
  Launch Services, else by its command on the login shell's PATH. Linux has no
  bundle ids and goes by command alone, so Xcode and Zed Preview, which have
  none, never show.
- **What a page says of the host's tools is asked of that host's daemon as the
  page opens**: the shells, and `gh` and `circleci`'s version and login, which
  cost a network call each and so are never polled.
- **Refresh runs that host's login shell again** and looks for agents, shells
  and editors on the PATH it gives, whichever page it is on, so a PATH changed in
  an rc file needs no relaunch. The last answer serves meanwhile. Shells are
  listed by name and then path, a host's `/etc/shells` being in no order.
- **Which fonts are fixed-pitch is read from the font files**, GPUI not saying,
  once a run and on Refresh.
- **Reviewed and left as is**:
  - Section and command-line page words convert by two matches, not raw values:
    each is exhaustive, so a new case fails the build until both name it, where
    a raw value would fail only at run time (`settings::location`).
  - The Global column builds the shell or agent menu's options to word the value
    as the menu does: a catalogue's dozen entries, as the menu beside it builds
    anyway.
  - Up and Down step the sidebar only while it has the keyboard, which it takes
    as the window opens; the search field keeps them for its caret.
  - The Window menu does not list Project Settings; the sidebar's project menu
    and the scope menu reach a project.
  - `ui show settings` turns an open window to All Projects while Cmd+, brings
    it forward as it is: the command line's word names the scope.
  - Search does not find an agent's name: its hook rows exist only for agents
    installed, and the terms are fixed per page.
  - Hooks has no whole-page `--page` word, its three parts each having one.
  - A raw socket request naming a project with `inProject` false opens All
    Projects; the bundled command line never builds that shape.
  - An unknown `--page` word is answered with every word: the helper does not
    know which pages each scope has, and the app's refusal names them exactly.
  - With no agent chosen the auto-start switches grey alone, drawn as stored,
    their (i) still opening, and count as off in every project, a project with
    its own agent included: it turns one on by its own override (owner's choice,
    2026-11-27).
  - A path is written with home as `~` everywhere, the New Worktree sheet
    included, and cut at its head with an ellipsis where it is too wide.
- **Which states raise a banner is three toggles, not one picker.** The picker
  offered three of the eight answers and could not say "only when something
  failed", which is all some people want. Cost: a state file written by this
  build reads as off on a build with the picker. One caption at the card's foot
  says which tabs post and what holds for every toggle, where three (i) buttons
  said it three times. It sat under the card, the page's one caption there, its
  first sentence the card's title (2026-11-29).
- **Permission is asked as the toggle goes on**, not at the first report, so
  the dialog arrives while the user is looking at the thing it is about and a
  refusal can be answered where it is read. A toggle a hand edit turned on,
  never asked about, asks at its first banner instead.
- **The permission answer is runtime state**, re-read as the page opens and as
  the app returns to the front, the way back from the system settings the
  caption points at.
- **Export stores its trust answer before the write**, the digest being known
  from the bytes. Stored after, a poll reading the file in between asked the
  user to trust hooks they had just exported, and nothing withdrew it.
- **A project's exports run one at a time**, one asked for meanwhile running
  after. Two on a slow volume otherwise landed backwards, the older overwriting
  the newer.
- **An editor's tab turns to its worktree through `select`, as a click does.**
  It selected through the store and skipped the question, so a tab opened in
  another project's worktree ran with that file unasked about
  (AppModelSharedSettingsTests).
- **`config project set` decodes the new settings back before it saves them**,
  and refuses a value the decoder would drop or change: a blank agent id, a tint
  off the palette, `null` on a hook, which has no global to follow. Saved as
  given, it would read as unset on the next load. The trust answers are not
  settable there at all (agents/command-line.md;
  AppModelControlProjectSettingsTests).
- **One voice across the pages** (owner, 2026-11-29): group titles and row
  labels in sentence case, a menu item's title kept only in the menu; no colon
  after a row label, as the project tables and macOS's System Settings write
  them; an empty value is "None" wherever it is shown, a field's prompt
  included.
- **A project's table names its section in its first heading cell**, in All
  Projects' words: Terminal is two tables, New tabs and Open a terminal, rather
  than one table with shortened labels.
- **A label fits one line at the window's width.** The label column keeps what
  the Global and Override columns leave, the Override column holding a path
  field, so a long label is shortened on both pages alike.
- **A card's pop-ups share one width and one right edge**: a pop-up fills its
  row's control column, and a row without Refresh keeps an empty slot of its
  size. Number fields keep a slot for their unit the same way. Every ↻ in the
  window rescans or rereads; none resets, which is ↩.
- **A greyed switch's caption says where to pick an agent in one sentence**, its
  place chosen by the page (`AgentPickerPlace`): above, on the picker's own
  page.
- **The trust card names only what its page takes from the file**: hooks and
  file lists on Create, hooks on Delete and Environment, actions on Actions.
- **Its button answers for the bytes drawn with it.** A press redraws the page,
  so an edit heard just before was trusted by the release; the button is named
  by the file's digest, and a release over another file's is no click.
- **A chosen shell no longer installed gives way to the login shell**, or every
  saved tab it ran would close at the next launch.
- **On another host only a project's own Default shell applies**: the global
  names a file on this machine. A tab's agent still runs through the login
  shell, the chosen one taking over when it quits.
- **A caption wraps a path only after a slash**, a hyphen joined to what follows
  it: wrapped at any hyphen, a path broke mid-folder.
- **Agent hooks' row buttons are symbols in fixed slots**, so the status and
  buttons line up whatever a row offers, the words having differed in width.
  A row is listed for an agent on the login shell's PATH and for one whose
  hooks are still in its file, so leftovers can be taken out.
- **The page reads each agent's file from this machine's daemon as it opens**,
  in the login shell's environment, and each Add, Update or Remove answers with
  every file as it left them. A refusal raises an alert naming the file and
  pointing at the row's Show button, whose popover holds the file as that
  host would write it, with Copy. The host makes it, as it names the host's
  helper link.
- **Install CLI… links `/usr/local/bin/multishell` to this build's helper
  link**, which the daemon repoints as it starts, so the tool survives the app
  moving. It is offered over nothing or a dangling link only. Swift also
  offered it over the `bin` link every build shared; Rust's is per variant
  already (`bin.debug-<name>` for a debug build), so a link to it is that
  variant's own.
