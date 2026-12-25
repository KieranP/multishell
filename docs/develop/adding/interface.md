# Interface

What each addition to the interface needs beyond the code itself: themes, views,
shortcuts, dialogs, icons and row orders. Paths are from
`crates/multishell/src/`.

## Themes and colours

- **A theme of the user's own** is a `.json` in the themes folder. The examples
  beside it list every key, and what a theme leaves out is its base theme's.
- **A built-in theme** is a complete file in `multishell-ui/resources/themes`,
  named in `multishell-ui/src/theme/builtins.rs`, whose test holds it to every
  key. A port of someone's palette also takes a row in `THIRD-PARTY-NOTICES.md`
  and its licence in `licenses/Themes/`.
- **A new colour** is a key in its section's enum in
  `multishell-ui/src/theme/keys.rs` and a value in every built-in theme. A
  user's theme without it falls back to its base, so a key is never renamed.
- **A new `ui` area** is an `InterfaceSection` case with its keys, and every
  view in the area reads that section. A view that borrows a neighbour's colour
  changes when the neighbour does.

## The window

- **A measurement two features share goes in `multishell-ui/src/metrics.rs`**,
  scaled from the UI font size. One feature's own goes in that feature, as
  `tabs/strip_metrics.rs` and `sidebar/row_metrics.rs` do. The strip's tests run
  over every size the setting allows: check there that a fixed part still fits,
  as a tab's close button and title do.
- **A tab strip measurement decides where tabs stop shrinking** and when the
  split buttons give way.
  `a_tab_strips_measures_hold_what_they_draw_at_every_size` holds the floor to
  what a tab always draws.
- **A fact on a sidebar row** also goes in `sidebar/helper_requests.rs`, read
  from what the row draws, or `sidebar list` never says it. A row that can be
  wider for it is measured in `sidebar/fitted_width.rs`, which a double click on
  the sidebar's edge reads.
- **What only a hover shows needs a word for a screen reader too.** A picture, a
  dot or a glyph says nothing by itself: give it a label, as `spoken.rs` does.

## The Agents Dashboard

- **A column** is a `BoardLane` case, in `ALL` in the order drawn. `SIDEBAR` is
  a list of its own, which nothing forces. Four columns already ask for more
  width than the smallest window has.
- **A fact on a card** is a `BoardCard` field, filled in `agents/cards.rs`. It
  is drawn and spoken in `agents/board_view.rs`, and goes in
  `window_requests/board_requests.rs` for `board list`, which nothing forces.
- **A fact off a report** travels in the daemon's session summary with the state
  it came with, and goes when that state does, or a card keeps a message its
  pane has moved on from.
- **An item on a card's menu** goes in the board's own part if it acts on the
  pane, and in `sidebar/worktree_menu.rs` if it acts on the worktree, which puts
  it on the sidebar row and the header too.

## Debug Info

- **A tile** is a `DebugMetric` case in importance order. A reading no sample
  takes yet is a `DebugSample` field filled in `debug_tools/sampler.rs`, and
  needs a rule in `debug_info/timeline_slot.rs` for a slot of several seconds: a
  rate is averaged, a peak is not (design/debug-tools.md).
- **A new reading also goes in `sample_record`**, in
  `window_requests/debug_requests.rs`, for `debug samples`, and in
  `debug_requests/summary.rs` for `--summary`. Nothing forces either.
- **A table column** is a case of that table's column enum, with its heading,
  its cell and its figure in the stacked row's caption. Raise the table's
  `columns_width_in_ems` by hand: nothing adds the columns up, so one left short
  crowds them before the rows stack.

## Shortcuts and menus

- **A shortcut** is a `ShortcutCommand` case in
  `multishell-core/src/model/settings/shortcuts/command.rs`, with its keys on
  each system, its word for `config global`, its title and group in
  `settings/shortcuts.rs`, and what it does in `menus/`. The menus and the
  Shortcuts page both draw those groups, so one list orders them.
- **Pick the Linux keys apart.** A plain Ctrl+letter belongs to the program in
  the pane, so Linux adds Shift or Alt (design/shortcuts.md).
- **Say when it can act**, in `menus/facts.rs`. The same answer greys the menu
  item, refuses `ui menu` and leaves it out of the quick switcher.
- **A key the system owns goes in `ReservedShortcut`**: macOS takes it before
  the app sees it, so the Shortcuts page must refuse it.
- **A command that acts on whatever holds the keyboard**, as Copy does, is one
  `is_for_keyboard_holder` says so of. It is then not bound for the window, or
  it would take the key from a pane, and each view that can do it binds it
  itself.

## Dialogs

- **Never call GPUI's `prompt` yourself.** A question is a `Confirmation` case
  in `questions.rs`, where a second one beeps, and a piece of news goes through
  `alerts.rs`, where it waits its turn. Two native alerts at once leave one
  behind the other.
- **Say when a question is moot**, such as its worktree having gone while it was
  up. It is then taken down, not answered.
- **One that removes something is `is_destructive`**, which reddens its button
  and keeps Return on it (design/smaller-decisions.md).
- **A form over the window is a sheet**, with a `PresentationKind`. A kind must
  be in `Workspace::presentations` and `dismiss_presentation`, and nothing
  forces that. Left out, `multishell info` does not list it and `ui dismiss`
  cannot clear it, so a script stalls behind a dialog nobody sees.

## Project icons and row orders

- **A project icon** is a line in one of the groups of `multishell-ui`'s
  `picker_glyphs.rs`, a name and its Phosphor file, with the SVG copied from
  Phosphor's regular or fill weight into its `resources/icons/picker/`. State
  files save the name, so it never changes. The drawing may, if no other has it.
- **The picker has no search**, so put it in the group someone would look in.
- **A way of ordering worktrees** is a `WorktreeSortOrder` case, its name in
  `sidebar/sort_menu.rs` and its comparison in `worktrees/sort.rs`. A
  repository's shared file can carry it, so renaming its raw value turns a
  committed order into the default.
- **What an order compares is put on the `SortKey` first**, as the last commit
  is. No order lifts a row above the main worktree or the trunk.
