# The tab strip

How a strip runs out of room, its buttons and New Tab menu, and what each tab
draws.

## Out of room

- **Tabs share the strip up to a cap and shrink together as more arrive, down to
  a floor.** Past the floor the strip scrolls and clips, and says which way
  there is more. Below it the icon, the title and the close button would run
  into each other and into the next tab.
- **The floor is never under what the active tab draws besides its title, plus
  two characters of title.** Scaled from the font size alone, it leaves the
  active tab almost no title at UI sizes 10 to 12.
- **The floor belongs to the tab, not the group.** A group's would have to grow
  with the number of tabs, and a worktree with eight could not sit beside
  another.
- **The end with tabs past it carries an arrow, in a gutter outside the
  scroller.** Over the tabs it would take the click meant for the tab under it.
  A fade there instead is too quiet to read as anything.
- **The arrow finishes the tab that end clips**, else moves on to the first
  whole tab past it. Counting only whole tabs would leave it dead over a
  half-shown one.
- **Both gutters keep their room whether an arrow is drawn or not**, so tabs do
  not shift under the pointer as one end runs out.
- **A strip with no room for both gutters and a tab has neither**, or two arrows
  and nothing to scroll would be drawn over the group beside it.
- **A wheel over the strip scrolls it sideways, by the distance turned and not
  by whole tabs**: a mouse turns one way, and whole tabs read as jumpy under a
  continuous wheel.
- **Only a tab passed in a shuffle slides, and only a scroll to a tab glides.**
  A tab put back jumps, and so does a strip that has just run out of room to its
  shown tab, having had no place to glide from. Reduce Motion stops both. A
  wheel turn ends a glide, or the strip would fight the hand on it.
- **A strip that fits forgets which tab it last showed**, so one narrowed until
  it scrolls brings that tab to the middle rather than starting at the first.
- **Costs**: a strip shows a whole tab later for its three buttons; nothing
  scrolls while a tab is dragged near an end, so a reorder reaches only the tabs
  on screen; and where tabs differ widely in width the shuffle could cross a
  boundary twice.

## The buttons

- **New Tab and the two splits sit outside the scroller**, so a full strip
  cannot push them out of reach. The splits are on the strip rather than in the
  pane, where a button over a terminal would take a click meant for the shell.
- **A narrow strip keeps New Tab alone.** The splits show only where the strip
  has room for the three buttons, both gutters and a whole tab, or they would
  leave a scrolling strip with no arrows. Cost: a narrower group offers the
  splits on its menu and keys alone.
- **That is asked of the strip's width, not of whether it scrolls**, which is
  decided from the room the splits leave: the two would chase each other.
- **The plus is a menu whose every item says what it starts.** As a plain button
  running the New Tab shortcut, it would start a shell in one project and an
  agent in the next, as the project's auto-start setting says. The shortcut and
  its File menu item are the ways to ask for that answer.
- **The items open in the group the menu sits in**, as the split buttons do, so
  a click never acts in the group the keyboard happens to be in.
- **Before the login shell has answered it offers the shell alone**, rather than
  a catalogue of agents the machine may not have, and fills in when the scan
  lands.
- **The plus draws a chevron**, small enough to read as a mark on it rather than
  a second glyph, which makes the button wider than the splits beside it.
- **Its insets are equal, as a split's are.** The lit square makes the button's
  own edges visible, and unequal ones cramp the chevron against its right side.
  Cost: the gap to the first split reads a little wider at rest.

## A tab

- **The shown tab has hairline sides and an open bottom**, with no separators
  between the other tabs. Its fill alone stands off the strip at 1.11:1 dark and
  1.07:1 light, so with two groups which tab each shows would be hard to see.
  Cost: in Light the sides are faint, and the arrows and the plus paint short of
  the hairline.
- **Every group's shown tab has its X, and any tab has one under the pointer.**
  On hover alone, another group's shown tab would need a click first; in the
  mark's place, it would take the click that clears a state. The X's room is
  kept while it is not drawn, so a title never shifts.
- **A dragged tab keeps the pointer's wash and its X**, faded with the rest of
  it, and no tab it passes lights.
- **A click on a tab gives its pane the keyboard, the tab already shown
  included**, and so does one past the last tab. A press on a divider or an
  arrow, or one that only opens a menu, leaves the keyboard where it is.
- **A file tab sits in the strip beside terminal tabs**, as the All changes tab
  does, in one order per group. files/file-tabs.md has why it never leaves its
  worktree and why the splits disable on it; both hold for the All changes tab.
- **A click into a file or All changes view in another group moves Cmd+W and the
  menus there**, as one into a terminal does.
- **A name field left for another field or pane is saved, and the keyboard stays
  where it went.** Return, Escape and the window going behind another give it to
  the tab's pane.
- **A rename from the command line leaves a name field open on another tab**, so
  a script naming one tab does not throw away what the user is typing into
  another's.

## Titles

- **A tab's title is cut in its middle**, terminal, file and All changes tabs
  alike. That keeps a file's extension and the start that names it, where a tab
  clipped at the floor with its head or tail cut shows `…anges` or `Sh…`.
- **A reported title is drawn without an agent's leading status glyph**: Claude
  Code's `✳` and its working `◐ ◑` (2.1.337), Gemini CLI's `✋ ⏲ ◇ ✦` (read in
  0.66's bundle) and braille spinner frames, each only when a space follows. The
  mark and its state dot already say it, and at the strip's shared width it
  takes two of about twelve characters. Claude leaves the glyph off once our OSC
  7501 answer reaches it, but still draws it before then and under tmux. Cost: a
  glyph an agent adds later shows until it is listed.
- **Trailing blanks go too**, as Gemini pads its title to 80. The command line
  reports the title raw.
- **A shell titled with a directory inside its worktree is drawn relative to
  it**, `src/routes`, and as a plain shell at the root: the row already sits
  under that worktree, so `…/demo/acme-worktrees/feat-auth` says nothing new.
- **That is read from the title alone**, in the three forms shells write: whole,
  from `~`, and `…/` with the last parts. The directory a shell reports names
  only a tab with no title. Cost: a `…/` title is matched against the worktree's
  own last parts, so another folder sharing them, or one inside the worktree
  named as it is, is drawn from the wrong root.
- **On a host, `~` is the host's home.** Until the host connects its home is not
  known, so `~/work/app` is read by its last parts, as a `…/` title is, and the
  tab says "Shell" from launch rather than once it connects. Cost: until then
  `~/app` is taken for a worktree at `~/work/app`.

## A worktree with no tab

- **It shows a placeholder** with a button for a shell and one for each agent
  the New Tab menu lists. It is met on every select with opening a terminal on
  select off, and after the last tab closes. An empty strip with its plus would
  need a strip with no group behind it. Cost: the buttons repeat the plus menu,
  and the area takes no dropped tab.
- **Each of its buttons has an edge**, as its fill alone stands under 1.1:1 off
  the ground in six built-in themes.

## Drawn once while nothing in it changes

GPUI draws every view around a pane that prints, the strip and the worktree's
header among them. Each keeps its last drawing instead, for as long as the
values it is drawn from compare equal. So a value the strip starts to read must
join `StripContent`, and one the header reads `HeaderContent`, or it shows late.
The theme, the sizes, the focus and Reduce Motion are not among them, as a
change of any draws the whole window. So does a change of Keyboard navigation,
which macOS does not announce: the window looks for it at each of its draws.

A strip is drawn anew each time while a tab is dragged, renamed or sliding, or
its New Tab menu is open, and the header while a menu of its is open. Both are
while a screen reader is on: GPUI leaves a kept drawing out of what it reads.

## Reviewed and left as is

- **A tab that slides under or away from a still pointer keeps its hover until
  the pointer moves**: hover is judged on the pointer's own moves, so after a
  close or a reorder the X and wash follow the next one. Unproven on screen.
- **A dragged shown tab shows the strip's bottom hairline through it**: the tab
  fades while it is dragged, its fill with it, which says it is in the air.
- **The shown tab's side beside a hovered neighbour reads only as the wash's
  edge** in Nord and Multishell Light, about 1.2:1, the side's own line matching
  the wash.
- **A shown first tab's leading side sits against whatever comes before the
  strip**, the sidebar's edge or a group's divider. On screen in both base
  themes the two read as one line.
- **The placeholder's buttons read the New Tab menu's keys**: they are its
  items, the same act in the same words, which translation.md lets one key
  carry.
- **A tab's name field starts from its shown title**, not the raw one, and a
  field abandoned by a click elsewhere stores what it holds. The field starts
  from what the tab says.
- **A directory title is matched by its exact spelling**, so a `cd` typed in
  another case, or through a symlink, keeps its full path. Folding case would
  match wrong folders on a case-sensitive volume, and resolving links means
  reading the disk for every title drawn.
- **A status title whose text starts with a combining mark loses the mark** with
  the glyph and space before it. No agent's status starts with one.
- **A terminal tab's title is cut, never hidden**, where a file or All changes
  tab's gives way below about four letters. Those carry a review count beside
  the title; a terminal tab carries nothing, so the tab's floor already keeps
  two characters of it.
