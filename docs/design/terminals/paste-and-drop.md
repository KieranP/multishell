# Pasted and dropped files

What can be dropped or pasted on a shell.

- **Files dropped on a terminal are pasted, never run.** An agent whose prompt
  reads mentions gets mentions, relative to the directory its hooks report.
- **One quoting for every shell**, a backslash and a `!` going outside the
  quotes: tcsh at a prompt expands a `!` even inside them, and fish reads `\\`
  and `\'` inside single quotes as escapes, so a name ending in a backslash
  carried the next name out of its quotes. The pane's shell is not known at the
  drop anyway, a fish typed at a zsh prompt being fish. Cost: nu, whose single
  quotes have no escape at all, still breaks on a name holding one.
- **A name a mention cannot spell is pasted as its quoted path**: Claude Code's
  mention ends at any Unicode space and escapes only an ASCII one, so a
  screenshot's narrow no-break space before `AM`, or a backslash, cut it short.
- **A drop asks which agent a pane holds as its mark does**
  (agents/board-and-pane-rows.md). Cost: a tab opened as an agent keeps its id,
  so a drop after the agent quits still gets mentions.
- **Bracketed, trailing space, never a newline**, so the user reads what landed
  and presses Return themselves.
- **A name with a control character is left out altogether**, no quoting
  stopping a newline from pressing Return itself. Cost: such a name must be
  typed.
- **The pane takes the keyboard once the files are pasted**, and not where they
  were all left out. It is bordered while files are over it, and offers no drop
  until its shell has started.
- **Promised files are not taken.** GPUI 0.3.0 registers its window for file
  names alone, so a drag holding only promises never reaches the app. Taking
  them would mean replacing the drag methods of GPUI's own window class while it
  runs, which its next release could turn into a crash. Asked for in
  <https://github.com/zed-industries/gpui/discussions/727>. Cost: where macOS
  makes a copy for the drop, as for a screenshot's thumbnail, its path is pasted
  though the pane's shell may not be let read it.
- **Copied files paste as a drop words them**, less the space after. A program's
  clipboard read, a paste key `panes key` presses and the Paste that `ui menu`
  or `ui switcher` chooses get the quoted paths whatever the pane holds, a
  mention being for the user's prompt.
- **Cost: on Linux copied files paste as the text beside them**, GPUI 0.3.0
  reading no file list from its clipboards.
- **Files all left out paste nothing.** Finder puts a copied file's name beside
  it as text, so falling back to the text pasted the very name left out.
- **A paste libghostty judges unsafe is asked about in a sheet showing the
  text**, as in Ghostty's app. That is a multi-line paste into a program without
  bracketed paste, macOS's bash 3.2 or a REPL; refused unasked, it typed nothing
  and said nothing. The sheet goes if its pane ends, and a paste under another
  sheet is refused.
- **A program's clipboard read or write Ghostty would ask about is refused
  unasked**, OSC 52 and kitty's protocol alike. A write lands by default, and a
  read needs the user's `clipboard-read = allow`. Cost: without that line a
  program that reads the clipboard gets nothing here.
- **An OSC 52 read of the selection on a Mac gets the clipboard**, as in
  Ghostty, a Mac having no selection clipboard. A write to it is still dropped.
  Cost: a kitty program that reads the selection for text alone cannot be told
  from it, and gets the clipboard too where reads are allowed.
- **A write of nothing clears the clipboard**, OSC 52's and kitty's alike. One
  that holds something but no text leaves it as it was.
- **`clipboard-write-limit-bytes` counts kitty's writes and not OSC 52's**, as
  Ghostty documents it. The session's host refuses one too big, so the program
  hears why with no app attached.
- **`clipboard-codepoint-map` changes what a copy of the selection takes**, by
  the key, on select or by the right button, and not what a find, a link's copy
  or `write_selection_file` gets. libghostty's formatter takes no such map, so
  the app maps the text it gives. Costs: a line naming the space also changes
  the blank cells between words, which Ghostty leaves, and
  `copy_to_clipboard:vt` is not mapped, as Ghostty's comments say and its code
  does not.
- **A program may always list what the clipboard holds**, as in kitty, which is
  text or nothing.
- **A program that hears of pastes (mode 5522) is told of the user's paste and
  reads it itself**, with no leave needed for that one read and no question
  about unsafe text, as nothing is typed. A drop and `panes paste` still type.
- **One app answers a program**, the one whose pane has the keyboard before any
  other attached to the session. With none attached the host refuses, so no
  program is left waiting.
- **A read with nothing to hand back succeeds with nothing**, as Ghostty's app
  answers. Refused instead, an empty clipboard read as a denial to a
  kitty-protocol program.
- **A copied image pastes as a file saved to the drops directory**, since a pane
  takes only text and an agent reads an image from a file.
- **Text beats an image**, as Office and Keynote put a picture of a copied
  selection beside its text, but empty or blank text does not hide the image.
  Cost: an app that puts an address as text beside a copied image pastes the
  address.
- **The app reads a Mac's copied images itself**, GPUI 0.3.0 giving one at most
  and none where there is any text.
- **Cost: Linux pastes what GPUI gives.** That is one image of a copy. On
  Wayland blank text hides it, and on X11 the image beats the text beside it, so
  cells copied from an office suite can paste as a picture.
- **Saved once per copy**, so the same image pasted again types the same path.
  Each paste of the user's dates its directory today, the sweep going by that
  date, so the last path they typed resolves for a week; a paste key `panes key`
  presses writes no date. Linux knows a copy only by its image, so the same
  picture copied twice is one file there.
- **Only the user's own paste saves an image.** A paste key `panes key` presses,
  in every pane an `all:` keybind reaches, or a Paste that `ui menu` or
  `ui switcher` chooses, types the path their paste saved, else nothing, so no
  script fills the disk. A program's read hands back that path the same way.
- **A PNG, JPEG, GIF or WebP is written as it came**, 3 ms for a 6 MB PNG;
  re-encoding a 12 MP JPEG as PNG took 877 ms and tripled it, and a GIF lost its
  animation. Each is written as it is read, so one image at a time is held.
- **An image offered only as TIFF is saved as a PNG**, agents reading no TIFF.
  Any other format, such as BMP or SVG, pastes nothing.
- **Cost: an image that cannot be saved pastes nothing, and says so only in the
  log**, a full disk reading the same as a clipboard with no image.
- **Cost: images are read, converted and written on the main thread**, so what
  is typed next lands after their paths. One Universal Clipboard has yet to
  bring from a phone holds the app until it arrives.
- **The sweep follows no link.** It removes one in the drops directory as
  itself, and sweeps nothing where the directory is itself a link.
- **A mention is relative to the directory the agent's hooks report**, compared
  resolved where the spellings differ, an agent's getcwd naming a symlink's
  target. The daemon keeps it with the agent, so it goes as the agent does.
  Cost: after a worktree moves, the mention is absolute, which still resolves.
- **Cost: the path is this Mac's**, so a pane running ssh or a container is
  typed a path that does not exist there, as a dropped file is. On another
  host's pane a mention is always absolute, as a folder there holding the same
  path would name that host's file.
- **A review, a pull request's failing checks and threads, or a CI run's failed
  jobs, is handed over as a file in the drops directory and a mention of it**,
  pasted as a drop is. An agent with mentions gets the absolute path, the
  directory being outside every worktree; one without gets a sentence around the
  quoted path, a bare path saying nothing (files/review-comments.md,
  services/send-feedback.md). An agent on another host is named a file there.

## Reviewed and left as is

- **A word holding a newline is quoted as sh reads it, which tcsh refuses**
  (2026-11-12): tcsh wants a backslash before a newline inside single quotes,
  which every other shell keeps as text. A dropped name holding one is left out
  before quoting. Open in Editor hands such a path to an application's own
  command in a variable, which no shell has to quote; a terminal editor's tab
  quotes it, and fails under tcsh.
