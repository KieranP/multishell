# The settings window

Its sidebar and pages, a project's override table, and what each control does.

## The window

- **One settings window holds All Projects and each project**, in a sidebar of
  pages. A close returns it to All Projects, so Multishell > Settings never
  opens on a project. Removing the project it shows returns it there too, to the
  first page with the search cleared. Cost: two projects cannot be open side by
  side.
- **It is 860 by 640, neither resized nor minimised**, with a transparent title
  bar, the sidebar and page drawn in one row. Cmd+W (Ctrl+Shift+W off macOS)
  closes it; Up and Down step the sidebar.
- **A page taller than its window is split, not scrolled.** A form's scroll bar
  is an overlay, so nothing says there is more below the fold. A project's Hooks
  are Create, Delete and Environment; All Projects' Agents and Worktrees are two
  parts each; Shortcuts splits by menu (shortcuts.md).
- **The parts are sidebar rows under their page, listed only while that page is
  open.** The arrow keys step through the rows listed, a closed page's row
  opening its first part as a click does.
- **Search matches a page's title and row labels from a list kept beside the
  page** (`settings::labels::search_terms`). Cost: a row added to a page and not
  to that list cannot be found.
- **The pages are drawn in the window's own colours, light or dark as the system
  is, not as the theme is.** `MULTISHELL_SETTINGS_APPEARANCE` forces one for a
  screenshot (docs/develop/helper.md).
- **Controls are the window's own, on 12 pt text with a 15 pt line**, as
  AppKit's are; GPUI's taller default line makes every row 3 pt over its 36 pt
  minimum.
- **Every page is worded alike.** Group titles and row labels are in sentence
  case, a menu item's title keeping its own only in the menu. No colon follows a
  row label, as in macOS's System Settings. An empty value is "None" wherever it
  is shown, a field's prompt included.
- **A caption wraps a path only after a slash**, a hyphen joined to what follows
  it, or a path would break inside a folder's name.

## A project's table

- **A project's page is a table: the setting, the Global column, the Override
  column.** The global value reads beside the override, where a caption under a
  greyed control would take three rows.
- **A button, not a blank field, starts an override**, so the four fields where
  blank is "none" keep that meaning: an override cleared to blank is none, and
  only the ↩ returns to following.
- **Default branch's "Detected" is what the scan finds with the override set
  aside**, or the Global column would echo the override back. An override starts
  as the branch in force, or as `main` before one is found.
- **A project's table names its section in its first heading cell**, in All
  Projects' words: Terminal is two tables, New tabs and Open a terminal, rather
  than one table with shortened labels.
- **A project page's captions come from the layered values**: where the folder
  resolves, what a typed branch is named and where it goes (through the New
  Worktree sheet's `planned_worktree`), and the branch merges are measured
  against. Where a scan found none, or the folder is gone and is never scanned,
  it says no branch, not that it is still looking.
- **Grey in a hook editor means inherited, nothing else.**

## Rows and controls

- **Help goes behind an (i).** As captions it would double every form's height
  to be read once. A caption is left only for a value computed live.
- **The (i) shows its help as a tooltip where the pointer rests and in a popover
  on a click**, a tooltip alone being easy to miss. A press on the (i) again, or
  anywhere outside the popover, closes it. Escape does not, as the popover never
  takes the keyboard.
- **An (i) holds at most 200 characters once filled in**, leaving what another
  row's (i) says to it. The Actions page's is the one exception, at 252: it
  names every variable a command is given.
- **A field writes the store as it is typed in**, but a number or an action's
  name on Return, on leaving the field, its page or the window, or at a quit. It
  then shows what was saved: 70000 as a port start becomes 65535, and text that
  is no whole number goes back.
- **A value changed elsewhere shows at once**, as by `config global set`, but
  never over text not yet saved.
- **A file's action shows two lines of its command and the rest in a tooltip**:
  the page's Trust button covers the part cut off.
- **A label fits one line at the window's width.** The label column keeps what
  the Global and Override columns leave, the Override column holding a path
  field, so a long label is shortened on both pages alike.
- **A card's pop-ups share one width and one right edge**: a pop-up fills its
  row's control column, and a row without Refresh keeps an empty slot of its
  size. Number fields keep a slot for their unit the same way.
- **Every ↻ in the window rescans or rereads; none resets**, which is ↩.
- **A greyed switch's caption says where to pick an agent in one sentence**, its
  place chosen by the page: above, on the picker's own page.

## What the host has

- **The editor and agent pop-ups list what their host has**, in the catalogue's
  order, and the chosen one marked where it is missing, so the title never draws
  blank. An agent is not called missing before its host has answered, which one
  not connected never does.
- **macOS finds an application by its bundle id through Launch Services, else by
  its command on the login shell's PATH.** Linux has no bundle ids and goes by
  command alone, so Xcode and Zed Preview, which have none, never show there.
- **What a page says of tools is asked as it opens.** The shells are those of
  the project's host. `gh` and `circleci` are this machine's for every project,
  as only it runs them, so Integrations says the same of them wherever the
  project is and while its host is away. Their version and login cost a network
  call each and so are never polled.
- **Refresh runs that host's login shell again** and looks for agents, shells
  and editors on the PATH it gives, whichever page it is on, so a PATH changed
  in an rc file needs no relaunch. The last answer serves meanwhile, and goes on
  serving where the shell now fails, which the Agents page says. Shells are
  listed by name and then path, a host's `/etc/shells` being in no order.
- **Which fonts are fixed-pitch is read from the font files**, as GPUI does not
  say, once a run and on Refresh.
- **A chosen shell since uninstalled gives way to the login shell**, or every
  saved tab that ran it would close at the next launch.
- **On another host only a project's own Default shell applies**: the global one
  names a file on this machine. A tab's agent still runs through the login
  shell, the chosen one taking over when it quits.

## Notifications

- **Which states raise a banner is three toggles, not one picker**, as a picker
  would need all eight combinations to let someone say "only when something
  failed". One caption at the card's foot says which tabs post and what holds
  for every toggle.
- **Permission is asked as the toggle goes on**, not at the first report, so the
  dialog arrives while the user is looking at the thing it is about and a
  refusal can be answered where it is read. A toggle a hand edit turned on asks
  at its first banner instead.
- **The permission answer is never saved.** It is read as the page opens and as
  the app returns to the front, the way back from the system settings the
  caption points at.

## Trust and agent hooks

- **The trust card names only what its page takes from the file**: hooks and
  file lists on Create, hooks on Delete and Environment, actions on Actions.
- **Its button answers for the bytes drawn with it.** A press redraws the page,
  so an edit heard just before could be trusted by the release. The button is
  named by the file's digest, and a release over another file's is no click.
- **Agent hooks' row buttons are symbols in fixed slots**, so the status and
  buttons line up whatever a row offers. A row is listed for an agent on the
  login shell's PATH and for one whose hooks are still in its file, so leftovers
  can be taken out.
- **The page reads each agent's file from this machine's daemon as it opens**,
  in the login shell's environment, and each Add, Update or Remove answers with
  every file as it left them.
- **A refusal raises an alert naming the file and pointing at the row's Show
  button**, whose popover holds the file as that host would write it, with Copy.
  The host makes that text, as it names the host's helper link.
- **Install CLI… links `/usr/local/bin/multishell` to this build's helper
  link**, which the daemon repoints as it starts, so the tool survives the app
  moving. It is offered over nothing or a dangling link only. The helper link is
  per build (`bin.debug-<name>` for a debug build), so a link to another's is
  that build's own, and counts as installed wherever that build keeps its state.
- **Anything else at that path is a conflict**, such as another program of the
  same name. The row says so in the warning colour with no Install button, and
  its (i) says to move or delete the file, as it may be one the user needs. A
  link straight to a build's helper, as a Linux install makes, is installed too.

## Reviewed and left as is

- **Section and command-line page words convert by two matches, not raw values**
  (`settings::location`): each is exhaustive, so a new case fails the build
  until both name it, where a raw value would fail only at run time.
- **The Global column builds the shell or agent menu's options to word the value
  as the menu does**: a catalogue's dozen entries, which the menu beside it
  builds anyway.
- **Up and Down step the sidebar only while it has the keyboard**, which it
  takes as the window opens; the search field keeps them for its caret.
- **The Window menu does not list Project Settings**: the sidebar's project menu
  and the scope menu reach a project.
- **`ui show settings` turns an open window to All Projects, while Cmd+, brings
  it forward as it is**: the command line's word names the scope.
- **Search does not find an agent's name**: its hook rows exist only for agents
  installed, and the terms are fixed per page.
- **Hooks has no whole-page `--page` word**, its three parts each having one.
- **A raw socket request naming a project with `inProject` false opens All
  Projects**; the bundled command line never builds that shape.
- **An unknown `--page` word is answered with every word**: the helper does not
  know which pages each scope has, and the app's refusal names them exactly.
- **With no agent chosen the auto-start switches grey alone**, drawn as stored,
  their (i) still opening, and count as off in every project, one with its own
  agent included: that project turns one on by its own override.
- **A path is written with home as `~` everywhere**, the New Worktree sheet
  included, and cut at its head with an ellipsis where it is too wide.
