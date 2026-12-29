# Window chrome and controls

## The windows

- **The window chrome is drawn by hand**, GPUI having no split view, sidebar or
  tab bar of its own. Cost: keyboard navigation has to be built, and each
  hand-drawn row needs an accessibility label reading its glyphs in order.
- **No header is lower than the band a hidden title bar keeps**, as each stands
  in for the title bar.
- **Nothing collapses the sidebar**, the traffic lights needing something under
  them.
- **One workspace window.** Settings is a second one beside it, project settings
  included (settings/window-and-pages.md).
- **The settings window asks about removing a project itself, and shows an error
  raised while it is key**, or the dialog would be behind it. One left when it
  closes goes to the workspace window, or nothing would show it.
- **The window reopens where it was left**, on the screen it was left on, from a
  file per machine, as the panel widths are. A window hanging off a side stays
  there while 100 pt of its header shows, enough to drag it by, else it is
  brought back whole, as is one whose screen is unplugged.
- **Full screen is not kept**: the frame saved is the one the window goes back
  to. A run given `MULTISHELL_WINDOW_SIZE` saves none, so a screenshot never
  moves the user's window.
- **A double click on a header band does what the desktop's setting gives a
  title bar's.** On Linux a GNOME choice the app cannot carry out (lower, shade,
  window menu) does nothing, and a desktop without the setting maximizes.

## The keyboard, the ring and the fade

- **Tab reaches every control while the Mac's keyboard navigation is on**, and
  text fields alone while it is off, as in any Mac app. AppKit tells of no
  change, so it is asked at each draw. Costs: a long list gives only the rows it
  has drawn, each segment is a stop where AppKit has one for them all, and Linux
  stops at fields.
- **Return in a sheet presses its default button, whichever control has the
  ring**, as AppKit's does, and nothing while that button is greyed. Outside a
  sheet there is no default button, so Return presses the one with the ring,
  where AppKit's does nothing.
- **Tab stays in a sheet while it is up.** With the setting off, Tab from a
  sheet's last field still finds a field of the window behind it.
- **In the main window Tab stops only at what a press sets off.** Sidebar rows
  and tabs, which a press selects, are passed by. A pane is passed by too, since
  Tab in it is its program's and would never lead out; its shortcuts and a click
  reach it.
- **After a control that its own press took away, Tab goes on from where it
  was**, though GPUI forgets a control that is no longer drawn.
- **Controls take the Mac's accent colour.** Linux keeps AppKit's blue, the
  settings portal's accent not being read.
- **A sheet's buttons, segments and focused field are drawn as AppKit's**, to
  sizes measured off its own, as a sheet takes only light or dark from a theme.
  The accent leaves them while another window has the keyboard, as it leaves
  AppKit's.
- **A sheet's window cannot be closed from under it**: a close does nothing
  until the sheet has gone.
- **A popover the window's edge pushed over its control has no arrow**, having
  nothing to point at.
- **The focus ring and the fade are theme keys.** With tab groups side by side,
  a hairline in the selection colour does not say at a glance which pane has the
  keyboard. The built-ins ring in a colour of their own, never the selection
  colour, which is mixed to sit under text and reads as a smudge.
- **An unparsable ring falls back to the base theme's** rather than reading as
  off: a typo should cost the colour, not remove what the key sets. The fade
  clamps before a pane looks broken rather than unfocused.
- **The fade is a scrim in the terminal's background.** It takes no click, so
  one still reaches the terminal and undims it. Cost: a light theme fades
  towards white, a wash rather than a dimming, and a theme turning both off has
  nothing left to say where the keyboard is.

## The find bar

- **The find bar floats, drawn as Ghostty draws its own.**
- **Multishell Light lifts its find bar less**, towards black, or the sidebar's
  own lift reads as a grey slab over a white terminal. Its well carries a
  `field_border`, being too near white to tell apart.
- **No shadow.** The lift is the hairline's to give.
- **The bar is drawn over the pane's fade and focus ring.** It can be up in a
  pane that has not got the focus, and is read there as anywhere.
- **Not a strip across the pane.** A strip takes a row from every pane it is up
  in; a bar floating over the corner costs the terminal nothing.

## Board cards

- **A board card has two fixed lines, read top down as the sidebar is.**
- **A card does not name its agent.** The tab title almost always repeats it,
  and the mark says what is at the prompt however the tab is named.
- **The tab title is one line, truncated, and the badge shares the branch
  line.** Under a title of two lines, what a card says about itself would move,
  and the eye could not find it twice in the same place.
- **The message block below stays one to three lines and optional**, so cards
  are not all one height. It is the occupant's words and the one thing on the
  card worth the room. Cost: a long command is cut off.

## Project icons

- **A project icon is tinted from a slot of the theme's `ui.project_icons`, not
  a hex**, so a theme change recolours it. The slots are named as the ANSI ones,
  being saved as their number, but do not follow the terminal's.
- **The icon comes from a grouped picker read by shape**, not a menu of names
  read line by line: a menu holds a few dozen where the picker carries hundreds.
- **An icon is never an emoji**, which looked out of place. A glyph is a symbol
  name or nothing, one rule read the same way everywhere, so an emoji in a saved
  file neither masks the icon a repository's file names nor is written back into
  it. Cost: a project saved with one draws the folder.
- **A saved icon is an SF Symbol's name, drawn by Phosphor Icons** (MIT), as
  Apple's licence keeps its symbols to its own platforms. Where Phosphor has no
  such thing the nearest stands in: a shrimp for the tortoise, a butterfly for
  the lizard, an ear for the AirPods, a baby for the teddy bear.
- **The picker slides up over its own field** where Settings' fixed height
  leaves no room under it.
- **An untinted icon in project settings is the system's grey**, not the
  theme's: that window follows the system appearance, and a dark theme's grey
  vanished on a light page.
- **Picking the folder or no tint over a repository's icon is stored**, as
  `folder` and as slot -1: stored as nothing, the file's glyph or tint showed
  through, and the pick did nothing.
- **A missing project's badge is ringed in what the icon sits on**, as a pane's
  state dot is. One fill for both drew a patch of sidebar on the header.

## State dots

- **Each state's dot has a shape of its own as well as a colour.** The base
  themes' waiting is their selection blue, and the dots were told apart by
  colour alone, the Agents counts included.
- **Every moving glyph of one kind moves in step.**
  [moving-glyphs.md](moving-glyphs.md) says what draws them.
- **The working arc was picked over a half fill, a hollow ring, a sweep, a
  breathing dot, a triangle and an orbiting dot** (mockups, 2026-11-05). The
  half fill read as a level, and the breathing dot pulsed too like waiting.
- **Work that is no terminal's state shows the system's spinner**, such as a
  fetch or a create. GPUI draws no AppKit view, so it is an svg with the eight
  spokes' own opacities and period, read from AppKit on macOS 27. The spokes
  turn, where AppKit's stay put and fade in turn: GPUI's own clock has no
  stepped easing, and drawing each step from the app would cost it a frame. A
  row's stays 10 pt at every UI font, as AppKit's comes in fixed sizes.
- **Failed's square was picked over a diamond, a cross, a warning triangle, a
  stop octagon and a struck ring**, and idle's empty ring over a filled, small,
  dashed, dotted or missing dot (mockups, 2026-11-05). A filled grey idle shared
  done's shape, and the triangle is the row's mark for a failed stage.

## Rows and buttons

- **Row heights are asked of one place**, by the row and by the sidebar counting
  a project's block. The two disagreeing puts the drop indicator in the wrong
  half.
- **The sidebar is always drawn again while a screen reader is on**, which
  cannot read a view GPUI left undrawn.
- **A selected sidebar row is a wash with no outline.** The pane in front rings
  itself in the same blue, and two rings answered where the keyboard was twice;
  the sidebar never holds the keyboard, so an outline following it would never
  show. So the base themes' wash is 20% (18% light), enough to carry the
  selection alone, and the quick switcher's is the same.
- **Every built-in theme's wash reads at 1.25:1 or more on its sidebar**, the
  faintest the 18% light wash gives. GitHub Light's source wash, 20%, gave
  1.12:1 with no outline beside it, so it is 40% there, sidebar and switcher,
  departing from the published theme for that one key.
- **The Files panel's row for the file in front takes the sidebar's blue wash**,
  as the panel's 6% fill would be the faintest selection in the app. Cost: two
  blue washes, which worktree and which file, at either edge of the window.
  Picked over a stronger grey and a 12% blue.
- **A chrome glyph button lights under the pointer as the find bar's do**: the
  area's full text over its `fill`, in a rounded square. Rows stay still, a
  click answering with the selection wash. Picked over a brightening alone and
  over the square with a wash on rows (mockups, 2026-11-05).
- **A button goes out as it raises an alert or opens the folder picker.** Those
  are the system's own windows, and GPUI keeps the pointer where it last heard
  of it, so the window is told that the pointer left.
- **A head-cut path draws whole, a tail of about a dozen characters, or
  nothing**: the header's path and a file tab's folder. Squeezed further, the
  header's would draw one stray mark and hold room the project and branch names
  are cut short for, and the folder would draw a lone ellipsis. Cost: in a
  narrow header the path is only in the actions menu's Copy Path.
- **A renamed worktree's branch in the header gives way after the path and
  before the names.** Giving way first, it was cut to a few points while the
  header had room. Held as firmly as the names, a long branch cut the project's
  name.
- **The project's name and the worktree's share what is left once the path and
  the branch are gone**, the shorter up to half and the longer the rest, so
  neither goes. Held whole, the project's name would leave the worktree's no
  room where the tabs are narrowest.

## Scrolling

- **Every scrolled view draws a scroll bar of our own**, GPUI having none. It
  lies over the rows and takes no width, so beside the thumb a click goes to the
  row under it. The New Worktree sheet's task has none, as a Mac's own text
  field draws none.
- **A list that measures rows as it draws them counts the rest as one row
  tall**, or the thumb would be that of the few drawn. A new width forgets every
  height, so each step of a live resize costs one more draw.
- **A file's box in All changes has no sideways bar.** The file's rows are the
  list's own, with no view of the box to lay one over.

## Fonts

On macOS, branches, paths and code are drawn in San Francisco Mono, asked for by
its private family name, `.AppleSystemUIFontMonospaced`, as it is not in the
list of installed fonts. Linux has no such face and takes the bundled JetBrains
Mono, which is what a terminal uses on both.

On Linux GPUI's name for the system font gives IBM Plex Sans, which few systems
have, so the app picks an installed one itself: Inter first, as the nearest to
San Francisco, then the desktops' own.

GPUI's own cut in the middle of a line gives the front two thirds of the room.
Ours gives both ends the same, as the Mac does, so a file's name keeps its
extension.

GPUI spaces no letters apart in small capital headings such as "LATEST RUN", and
may leave one short word on a paragraph's last line.

GPUI draws an icon at exactly the size it is given, where SF Symbols draws past
its point size and may keep clear space beside it. A size or margin that differs
from the text's beside it was measured against SF Symbols on screen.

- **The terminal font is picked, not typed**, some programming fonts not being
  marked fixed-pitch.
- **The UI font's family is a setting of its own beside its size**, so the
  chrome can match the terminal or editor font someone reads all day.

## Reviewed and left as is

- **A state dot works out its own line widths** (round 2, 2026-11-05) rather
  than in `metrics.rs`: the dot is their only user, and the CI glyph's stroke is
  another design's, not a shared measurement.
- **A corner badge's ring is painted in its ground's colour, passed down**
  (round 14), with a hovered tab's and a selected switcher row's wash: a ring
  cut out of the glyph would change every badge in the app, the sidebar's and
  the board's included.
