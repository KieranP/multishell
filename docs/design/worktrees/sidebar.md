# Sidebar

Projects, naming, ordering, the filter, a worktree's dot, hidden rows and
cramped names.

## Names

- **A worktree's name is the user's, kept beside the worktrees.** Every refresh
  replaces a project's whole list, so a name written onto the worktree would be
  gone at the next one.
- **A named row still shows the branch below the name**: every git command in
  that directory acts on it. The removal dialog names the branch in its body,
  where what cannot be undone belongs.
- **A repository hidden inside a folder takes that folder's name.** Cost: the
  default sibling worktree directory then lands inside it.
- **One actions menu serves the detail header, the sidebar and a board card.**
  On a card it is under a heading naming the worktree, since the card has a
  Clear Status of its own and two unlabelled ones would read alike. Its Rename
  opens the field on the sidebar's row, expanding the project or section hiding
  it.

## Order

- **The main worktree holds the top, then the trunk's row, whatever the sort
  says.** Every other row is read against the trunk, and a bare clone's trunk is
  a linked worktree.
- **The trunk is the default branch the badges use**, or `main` or `master`
  until the first scan resolves one. Cost: a project on another trunk can settle
  its rows once, seconds after launch.
- **A worktree's creation date is its directory's**, as git records none. It is
  saved, and kept where the directory does not answer, so a volume that blinks
  out does not cost a row its place.
- **The last commit's date is not saved**, so a commit does not rewrite the
  workspace. It comes with the branch scan the badges already run. The two
  orders are named for the commit, which is what they measure.
- **A worktree with no date sorts last in both directions**: "oldest first" is
  not a claim that an undated worktree is the oldest. Name breaks ties and is
  the default order, as the only one that reads the same everywhere.
- **"Show active at the top" is off by default**: a worktree is active while it
  has a terminal or a reported state, so rows would move as agents report in.
- **The order and that switch are a menu beside the sidebar's Projects
  caption**, as an order is changed while looking at the rows it moves.
- **A project's override stays in its settings**, the only place with room for
  the (i) text. Cost: the help saying the main and trunk rows hold the top is
  only there.
- **The sort glyph is lit as a button only under the pointer**
  (appearance/window-chrome.md).

## Folders that are gone

- **Selecting a worktree whose directory is missing is refused**, as a shell
  started there silently lands in the home directory.
- **That check waits a second at most**, or a click on a dead mount would freeze
  the window until the mount timed out. While one check is stuck another click
  is refused as not answering. Cost: a volume that takes longer to wake is
  refused once.
- **A remote worktree's click costs a round trip** for that check. A host that
  is away is not asked, as the project row and the panes say so. Nor is a
  worktree showing a stage, as a removal its hook refused is dismissed there,
  its folder gone or not.
- **A project whose directory is gone stays, dimmed**, as an unmounted drive is
  no reason to delete someone's setup.
- **A project git cannot read is dimmed too**, its `.git` gone or damaged under
  a folder that stays. One alert gives git's words, and a Refresh the user asks
  for gives them again. A repair raises no event, so it is listed again each
  minute.
- **The project's own host says whether it is gone**, so a remote project is
  judged where it lives.
- **A project removed while its git call was failing is not dimmed or alerted
  about**, as it is no longer listed.

## What a project is

- **A bare repository is a project.**
- **A linked worktree picked as a project adds its main worktree instead**, as
  both list the same worktrees and two rows would select together and share
  tabs. Cost: the sidebar shows the repository's name, not the folder picked.
- **A list that names none of the project's own path is a failure**, dimming the
  project like any other. With its `.git` gone, git walks up to an enclosing
  repository, such as a dotfiles one in the home directory, and taking that list
  would drop every worktree with its shells, tabs, names and ports. The paths
  compare resolved, and case folded on a case-blind disk. Any listed path will
  do, as a project may itself be a linked worktree.
- **A main entry that is the project's git directory is the project's
  checkout.** git 2.56 lists a submodule's checkout, or one made with
  `--separate-git-dir`, by its git directory, and the project's `.git` file
  naming that directory says so.
- **Adding such a checkout asks git for its top level**, or the git directory
  would become the project: terminals would open inside it, and new worktrees
  would go into the superproject's `.git`, which removing the submodule deletes.
  Cost: a linked worktree of such a repository added on its own becomes the
  project, as git records no main checkout to find.
- **A dragged project shows its whole row**, at its own width, so what is in the
  air reads as what was picked up.
- **A project or tab held near the list's head or foot scrolls it**, faster the
  nearer the edge, with the pointer still. The line and the drop follow the rows
  as they pass under it.

## The filter

- **The filter is behind a magnifying glass in the header**, as a standing field
  would cost a row of height in every session for something few of them use.
- **Closing it clears the text**, so rows are never missing with nothing on
  screen saying why. Escape closes rather than empties.
- **Closing hands the keyboard to the active pane**, or typing would reach
  nothing. Cost: the filter is a click or Filter Projects (⌥⌘P, Ctrl+Alt+P on
  Linux) away.
- **While the filter has text, every project it shows is open**, and a chevron
  click collapses one for that text alone, as Xcode's navigator does. The
  collapse is about the rows that text found, so it lasts until the text
  changes.
- **Only closing takes the field down**, not emptying it, which would take the
  field away with the keyboard in it.

## The dot

- **A worktree's dot is the most urgent state among its tabs**, a project's
  among its worktrees. Failed ranks above Waiting, as a question answered still
  leaves the failure. Done needs one finished tab, not all of them.

## Hidden worktrees

- **A hidden worktree moves to a Hidden row under its project's others**,
  collapsed until clicked, rather than leaving the sidebar behind a global
  toggle. The rows stay one click from where they were, and the row's count says
  how many there are.
- **The main worktree cannot be hidden**, so every project keeps a row.
- **Which rows are hidden is saved; whether a section is expanded is not.** Each
  launch starts with hidden rows out of sight.
- **The filter narrows the Hidden section and leaves it collapsed**; its count
  says what the text found inside. A match in a hidden row alone still lists the
  project.

## Cramped names

- **A cramped name gives up the part before its last `/` first**, drawn fainter,
  then shows `…/` and the leaf, then cuts the leaf's middle. Cutting the middle
  of the whole name would make `feat/dashboard` `feat…oard`, keeping the prefix
  half the branches share and losing what tells them apart. The leaf keeps both
  its ends, so `fix-login-v2` and `-v3` still differ.
- **A crowded row keeps three characters of its name and drops badges whole**,
  least telling first. A running or failed glyph always stays. This is for the
  18 pt UI size at the narrowest sidebar, where the badges alone would fill the
  row.
- **A branch is cut by that rule wherever it is drawn**: a board card, the
  detail header and a quick switcher row, or one branch would read three ways.
  The switcher's row is one text, so it is drawn whole, then with `…/leaf`, then
  with the leaf alone, and last with the leaf's middle cut.
- **A custom name is cut at its tail on a card and in the header**, as in the
  sidebar: a `/` in "API / auth rework" is not a branch prefix.
- **Wrapping text that names a branch keeps it whole**, by a word joiner after
  each slash and hyphen, in the All changes tab's empty state and the no-tabs
  placeholder. A branch wider than a line breaks at its slashes and hyphens.
- **The Files panel's pages and feet say "this worktree" or "this branch"**, as
  the header above them names it.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **A renamed row's branch tooltip sits inside its name's**: the outer one
  covers the custom name, the inner one the branch line, so neither repeats the
  other's area.
