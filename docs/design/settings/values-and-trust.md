# Setting values and the repository's file

Where a value comes from, what a `.multishell.json` may set and when it needs
the user's yes. "The repository's file" and "the file" here are that
`.multishell.json`.

## Layering

- **A project's value goes over the global one; no value follows the global.** A
  blank field counts as no value, since "none" and "no opinion" come to the same
  thing there.
- **Four fields take blank as "none"**: worktree path, branch prefix, default
  branch and agent flags. They have no other spelling for it. Cost: a stray
  empty key there is an opinion, not a typo.
- **A repository's file fills only gaps the user left.** A team default must
  never override a made choice. Of the four fields above, agent flags are the
  one it cannot carry (agents/launch-arguments.md).
- **A value is always asked for layered, never read off one field**:
  `ProjectSettings::layered` through the app's `project_in_force`, then
  `effective_worktree_settings` and `agents::effective_id`. The layered copy is
  never saved, or the file's values would become the user's. The override table
  is the exception, where blank must keep meaning "follow the global".
- **Four odd values have a fixed reading.** An existing branch gets no prefix. A
  blank worktree directory is the default one. `.`, `..` and an empty slug
  become `_`. A whitespace-only hook is "none".
- **Integrations is per project, with no global and nothing in the repository's
  file**: it turns display-only reads off, and a repository without the service
  already shows nothing (services/reads.md).
- **`config project set` decodes the new settings back before it saves them**,
  and refuses a value the decoder would drop or change: a blank agent id, a tint
  off the palette, `null` on a hook, which has no global to follow. Saved as
  given, it would read as unset on the next load. The trust answers cannot be
  set there at all (agents/command-line.md).

## What a repository's file may name

- **What it names on disk needs trust; what it draws does not.**
  `worktreeDirectory`, `linkedPaths` and `copiedPaths` run nothing, but they are
  paths on the reader's machine. A repository could commit
  `worktreeDirectory: ~/.claude/skills` with a `SKILL.md` and install a global
  agent skill on any create, or link `~/.ssh/id_ed25519` into a tree an agent
  reads.
- **Turning on an agent or terminal start waits for the yes too**: the agent
  would start in a checkout the repository wrote, with the reader's flags,
  unasked. Turning one off runs nothing, so asks nothing.
- **That pair's keys in the file stay `autoStartAgent` and
  `autoStartAgentOnCreate`**, whatever the code calls the settings: teams have
  committed them.
- **Those three path settings are confined to the checkout**, once at read time,
  and the answer is held on the project, since the sidebar asks per row per
  render. The read, and export's write, run off the main thread: each touches
  the disk, and a slow volume would hold the window.
- **Confinement is not enough.** `copiedPaths: .aws.json` names something inside
  the checkout, and a gitignored `.aws.json` there is not the repository's to
  ask for. So all three wait for the one-time yes the hooks wait for.

### How a path is confined

- **The directory's symlinks are resolved**, so a committed link cannot carry it
  out of the checkout.
- **It is resolved as far as it exists and the rest appended**: a resolver
  returns a path that does not exist unchanged, links and all, and before the
  first create the container never exists. A link to nothing is refused, as
  nothing says where it will lead.
- **A directory under `~` is refused while the host's home is unknown.** Read
  unexpanded it is a folder named `~` in the checkout, and the create, knowing
  the home, would put it elsewhere.
- **A list's entries are read as text and must stay strictly under the root**,
  as the files are not there yet. A `..` past the depth reached is refused, so
  `../{repo}/x`, back in by the root's own name, is refused too: mirrored into a
  worktree, it would land outside it. The daemon's placing uses the same rule
  (`listed_path_stays_inside`).
- **A list entry starting `/`, `~` or `$` is refused first.** Nothing expands
  the last two, so read as written `~/x` and `$HOME/x` would pass as folders of
  those names in the checkout.
- **A refused value is dropped whole and the user's stands.** In a list only the
  entry goes. Pointing outside the checkout is for the user's settings, not the
  repository's. Cost: a repository cannot ship `../{project}-worktrees`, and the
  drop is silent.
- **Only what the file ships is refused.** A user's list entry spelled to leave
  the root is skipped and named rather than failing the create (hooks.md), and
  its symlinked sources may lead anywhere. In either list an entry is a path
  inside the repository, mirrored into the worktree; `~` and variables are never
  expanded.
- **A list is wholly the user's or the repository's**, the repository's taken
  only where the user's is blank. A create decides it once and tells the daemon
  which (`FilePlacing::is_repository_list`).

## The question and its answer

- **The question is built from the confined value**, so it never offers to trust
  a line it could not turn on, and a file whose every path is refused asks
  nothing.
- **Trust is per version of the file, held against the sha256 of its bytes**,
  re-read when its modified time moves. The file is tracked by git, so one
  answer per project would be asked again on every branch switch.
- **The project's host reads the file and confines it**
  (`SharedSettingsReading`), as the paths name its disk. It sends the text
  whole, and the app parses and hashes the bytes itself, so a yes is to what the
  question showed. Only a regular file of at most 1 MiB is read, as a repository
  can commit a link to a device.
- **It is asked when the user turns to the project**, not as its file is first
  read, or a launch would open with a queue of questions, and not as a create
  selects its worktree. A file edited under the selected project asks at once.
  It never opens over another sheet or a create; the next turn to the project
  asks then.
- **A question whose file moved on goes**, whether edited, deleted or not JSON
  any more: a yes to it would be to bytes the disk does not have.
- **The question is a sheet, not an alert**: an alert cannot be withdrawn, and
  its text cannot scroll. It says when there is more below, as blank lines could
  hide a command past the box, and spells out characters that hide or reorder
  text. Return ignores, Escape decides later, and Trust has no key.
- **An editor's tab turns to its worktree the way a click does**, or a tab
  opened in another project's worktree would run with that file unasked about.
- **The stored answer's key is `sharedHooks`**, though it covers more than
  hooks: renaming it would drop every answer already given.

## Read again at each use

- **A create or a removal reads the file again each time it uses it**
  (`read_project_now`): before it plans the folder, before each hook, before git
  adds and before the lists. The watch's last reading can be older than the
  file, and a branch can commit a symlink without moving the file's bytes. The
  answers are those saved at that moment, so a file edited after a yes runs
  nothing, and the create goes on with the user's own settings. Cost: one read
  of the host per use.
- **A create whose folder the file no longer gives is refused**, as where its
  pre-create hook pulled a new file or a link into the checkout: the folder was
  already claimed and shown, and the add would follow the link.
- **A create or a removal stops where the file cannot be read** and last held
  settings, or was never read: going on would skip a hook that could refuse it.
  A file last found absent, or read but not parsed, gave nothing, so stops
  nothing. A watch finding it unreadable in between changes neither.

## Export

- **Export writes the settings in force back over the file**, but keeps the
  file's own words where the user wrote none, or exporting would silently drop a
  teammate's committed hook.
- **It keeps them for every setting that waits on trust, not the hooks alone.**
  An untrusted file's directory and lists read as blank, and export would write
  the file without those keys.
- **Export reads the file again first**, and leaves one that will not parse as
  it is, saying why. Built from the last read, it would write over a pull or an
  edit made since, or over a file with a merge conflict in it.
- **Export puts the fields over the file's keys and never rebuilds the file.** A
  key this build has no field for, a `$schema` line, a newer build's order and a
  wrong-typed value all survive. Cost: the wrong type stays until someone who
  can read it changes it.
- **Export carries the trust answer to the new digest.** It records a yes where
  every word the yes covers is the user's own, and nothing where no answer was
  given. Without that, trusting a file and then exporting it would revoke the
  yes.
- **Export stores its trust answer before the write**, the digest being known
  from the bytes. Stored after, a poll reading the file in between would ask the
  user to trust hooks they had just exported.
- **A project's exports run one at a time**, one asked for meanwhile running
  after. Two on a slow volume could otherwise land backwards, the older
  overwriting the newer.
