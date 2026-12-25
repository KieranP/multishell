# Groups and dragging

Where a tab lives and how it moves: split panes, groups of tabs side by side,
the drag and its drops.

## Split panes

- **A same-axis split adds a sibling and halves the focused pane**, as tmux and
  iTerm do; one on the other axis nests.
- **Weights are relative**, so when a pane goes the rest come back in proportion
  with nothing to renormalise.
- **A divider moves by what the pointer does since the press**, not to the
  pointer: taken by its edge, it would jump to centre itself under it.
- **A divider drag belongs to the split it began on.** A pane closing or a
  worktree switch can hand that split's view to another with as many children,
  and a split collapsing onto the other axis takes the divider with it, so its
  drag never ends. The split now shown draws its own weights, and its next drag
  measures from them.
- **Weights set from outside replace what a held divider shows** until it moves
  again, which still measures from where the drag began. A release without a
  move keeps the ones set.
- **A double click on a divider gives every pane of its split an equal share**,
  as VS Code's sash does, not just the two beside it: two dividers in a row
  would otherwise take two double clicks. Panes or groups already even write
  nothing.
- **A pane's saved id is its daemon session's**, so a relaunch reattaches to a
  remote shell the daemon still runs, and opens a fresh one where the program
  has ended. A local pane's shell ends with the app.

## Groups

- **A worktree's tabs sit in groups, a group only ever beside another.** Two
  agents in one worktree can be watched at once without either becoming a pane
  of the other.
- **Never one above another**: a pane below is what a split already is, and a
  tree of groups holding trees of panes would be two layouts doing one job.
- **A group is a record of its own**, not a field on the tab, because it
  outlives the tabs passing through it: its width and which tab it shows survive
  a tab moving out. git lists worktrees again on every refresh, but nothing
  could rediscover a group.
- **A group never stands empty.** Its last tab leaving takes it with it and
  hands focus to the group that slid into its place, as a strip does when the
  tab it shows closes.
- **The active tab is the focused group's**, which is what a keystroke, a split
  and a rename act on. The shown tabs are every group's, which is what "the user
  can see this" means, a notification not raised for one included. A Done clears
  only once its own pane is focused (terminals/sessions.md).
- **One pane in the window asks for the keyboard**, not one per group: a pane
  given focus reports it back, so two panes asking would leave the groups
  trading focus between renders.
- **Tabs saved without a group are gathered into one**, and a hand edit that
  loses a group is repaired the same way rather than by dropping tabs.

## Dragging along a strip

- **A dragged tab is a value of its own type**, `DraggedTab`, because projects
  drag to reorder too, and one type for both would offer each drag the other's
  targets.
- **A dragged tab is its own preview.** The tab moves in its strip and fades
  where it lifted, so the drag draws an empty preview rather than a second tab.
- **Along its own strip the tab moves as the pointer passes each neighbour**, as
  a tab strip does everywhere. The sum deciding that has to agree with the
  store's exactly, or the tab moves on every mouse event and never settles.
- **The tab that just slid under the pointer is not one to move past again**,
  which keeps the two from oscillating.
- **Live reordering is within one group only.** A tab crossing into another
  waits for the drop, because a group emptied by the move closes, and closing
  one under the pointer takes the layout out from under a drag still going on.
- **A reorder is saved as the pointer passes**, so a drag some target takes
  keeps it. Saves wait for a pause, so a drag that stops between neighbours
  writes once per stop.
- **A drag nothing takes, Escape included, puts the tab back**, as does a drop
  refusing it. The shuffle has moved it by then, so the drag keeps the
  neighbours it started between.
- **Released on its own strip clear of the tabs, it stays** where the shuffle
  left it, the pointer having passed the last tab to get there.
- **The tab area, not the tab, holds a drag.** GPUI runs no drop for a drag
  released over nothing, so the area settles it on the first render that finds
  no drag going on. A drop that landed has already taken the drag by then. A
  button rebuilt mid-drag, as when the strip starts or stops scrolling, loses
  nothing, and a dragged tab closed mid-drag leaves nothing to put back.
- **Nothing follows the cursor outside a strip**, a departure from the Mac
  convention. GPUI can draw a preview from any view, so one is a small change if
  users ask for it.
- **No drag leaves the app**, as a GPUI drag stays in its window, so Finder
  cannot make a file of a tab or a project.

## Dropping in another group

- **Only a band down each edge of a group's area is a target**, and a drop there
  makes a group on that side. The area between takes a drop but lights nothing.
  It has to be there, as a release that reaches no target leaves a highlight
  with no drag behind it, and lighting every terminal would be a second way to
  do what the strip does.
- **No band is drawn where halving the group would put either half under the
  pane minimum**, rather than make two groups nobody can read.
- **A tab dropped in another group takes the keyboard with it.** The drop
  activates it there, so focus has to follow or the keyboard stays with a pane
  nobody can see.
- **The drop withdraws the banner of the tab newly shown in the group the tab
  left.** Its Done dot stays until that pane is focused.
- **`tabs move` places a tab beside another of its worktree, in any group**, as
  a drop on that tab does. With no drag going on, a group it empties closes at
  once.

## Dropping on a worktree

- **A terminal tab dragged to a worktree moves, it does not re-open.** Its
  shells keep running, in the directory they were in, and the tab is turned to
  as it lands.
- **New panes of a moved tab take their folder and shell from the destination**,
  or the next launch would open one project's shell in another's checkout.
- **Costs of the move**: the shell stays in its old directory until the user
  changes it, so a dropped file writes against the tab's new worktree, and a
  worktree left with no tabs loses what was on screen.
- **A worktree row that would take the tab has the selected row's wash inside a
  dashed border.** The wash alone reads as a selection.
- **A row that would refuse the drop does not light or offer a move.** That is
  the tab's own worktree's row; any row while a create or removal runs, or has
  failed, on either worktree; and every row for a file or All changes tab, which
  never leaves its worktree.
- **A tab never moves to a worktree on another host**, by drag or by
  `tabs move`: its shell runs on the host it started on. That host's rows do not
  light under the drag.
- **A drop with no tab in the air is refused**, so one that the shell's end beat
  to the tab reports that nothing moved.

## Reviewed and left as is

- **A tab may keep its hover after it is dragged.** Unproven: a drag holds the
  pointer, so the face hears no exit, and the next move over it corrects it.
- **The least a split gives a pane is `split_math::MINIMUM_PANE_LENGTH`**, one
  constant the divider drag, the drop bands and a helper's shares all check,
  beside the arithmetic that takes it.
