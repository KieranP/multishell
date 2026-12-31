# Clicked links and the pointer

What a link clicked in a pane opens.

- **Cmd shows the hand and Cmd+click opens a link even where a program holds the
  mouse**, as in a plain shell. A mouse report carries no Cmd, so the program
  never hears of the press, its drag or its release; Cmd over plain text is
  still the program's. Over such a program a word with a `/` and a letter is a
  link too, and so is a bare file name with its `:12`. Cost: those two are a
  guess, `and/or` reading as a path and `console.log` as a file. `.url` is left
  out, as `request.url` is in more prose than an internet shortcut is.
- **Over such a program a path ends at its own word**, or `/etc/hosts` in a line
  of an agent's prose took the words after it along and opened nothing. Cost: a
  path with a space in it opens only from a plain shell, or with an OSC 8 link.
- **A press the program heard is its click to the end**: it hears the release
  whatever is held by then, and Cmd pressed meanwhile opens no link.
- **Over such a program only the pointer says so**: no underline is drawn over
  its text, and a pointer it named itself stays.
- **A pane without the keyboard is handed Cmd's changes** by the window's root
  view, GPUI telling only the focused view and those around it. Past the pane's
  edge no link is shown, nor beneath a sheet, nor in a window not in front,
  which never hears Cmd let go.
- **A link clicked in a pane opens only for the web, mail, a text file in the
  editor, or a folder, image, PDF, audio, video, archive or Office file in its
  default app**, refused with a beep otherwise. A program can print any target,
  `file:///System/Applications/Calculator.app` among them.
- **The pane's host judges it, and the app acts on the answer**: the file is the
  host's, and its stats can hang on a share that stopped answering. A late
  answer, after a later click or its pane's close, opens nothing and does not
  beep, so a slow one neither holds back nor overtakes the next. A link clicked
  again while still judged is not asked again, each ask parking one of the
  host's threads. Cost: a click on such a share does nothing.
- **A folder or a default app's file on another host beeps**, as no app here can
  read it.
- **An OSC 8 hyperlink opens only a file on the pane's host**, and beeps for a
  web or mail target. Its target is not the text the pane shows, and nothing
  here shows it before the click, as Ghostty's app does in a banner on hover; a
  local file cannot be someone else's site. Agents, `ls --hyperlink` and gcc
  print their paths this way. Over a program that holds the mouse, a target that
  may not open gives way to the link its text reads as, since agents print web
  addresses this way too; the target itself is still never opened.
- **A `file:` URL opens only for the pane's host**: no host, `localhost` or the
  machine's own name, which `ls --hyperlink` and `rg` write.
- **What a default app may open is a list of kinds, not a list of refusals**:
  the refusals missed a Finder alias and a `.fileloc`, whose target Launch
  Services opens, Calculator for one pointing at it, a `.shortcut` Shortcuts
  imports, a `.dmg` it mounts and a `.prefPane` System Settings installs. The
  list is every extension macOS 27.3 types as an image, audio, video,
  presentation or spreadsheet, on a Linux host too, beside a few archives and
  documents. Not a kind macOS counts as runnable, a `.jar` or a macro-enabled
  `.docm`. Cost: those, an `.xcodeproj` and an unnamed kind beep.
- **A Finder alias is refused whatever its name**, as one to an app can be named
  `notes.pdf`. It is told by Finder's own mark on the file or by how it starts.
- **A relative path is looked for in the pane's directory, then under the
  repository root**, there without a leading `a/` or `b/` too, the sides
  `git diff` names files by. A shell that reports no directory, sh or nu, leaves
  where the pane started.
- **A compiler's `src/a.rs:12:5` opens the file at its line** when no file has
  the whole name, the pattern taking `:` as part of a path. `rg`'s
  `main.rs:12:fn` gives the line alone, and so does a match with a `/` in it,
  `src/a.rs:12://`. A bare `a.rs:12:5` is no link in a plain shell, the pattern
  wanting a `/`.
- **`$HOME/…` and `$PWD/…` expand**, the pattern taking any `$VAR/` path; the
  host knows only these two as the pane's shell has them. `~name/…` is in that
  account's home, but only over a program that holds the mouse: in a plain shell
  Ghostty's pattern takes it without its `~`, or not at all.
- **A file is text if its type says so or its first 8 KB are UTF-8 with no zero
  byte**, by the rule of a clicked file in the Files panel. So a location file
  written as XML opens as text, never through Launch Services.
- **A text file opens in the editor Open in Editor uses**, never the file's own
  type's handler, which can run it, Python Launcher for a `.py`. Refused
  outright, every `.py`, `.js` or `.sh` a developer clicked beeped; Ghostty's
  app refuses them. With no editor chosen it goes to the app plain text opens
  in. Cost: a custom command is trusted as an editor, so `open {path}` hands a
  script on to whatever runs it.
- **The editor is handed the name the pane printed**, which keeps it inside a
  workspace opened through a symlink; a default app gets the resolved target,
  since Launch Services could judge a symlink by its own name. A path with `..`
  goes resolved to both: after a symlink it names another file than on disk.
- **The setting, not `$EDITOR`**: one choice of editor across the app, and
  `$EDITOR` is often a waiting line such as `code -w`, which would hold a tab
  open until the file closed.
- **Cost: another app's scheme, `vscode://` or `slack://`, opens nothing.**
  Ghostty's app asks before handing a scheme on.
- **The link under the pointer is read again at each repaint**, not kept from
  the last move, so text printed or scrolled under a still pointer is judged as
  it appears. Only 4,096 cells either side of the pointer are read: in a release
  build a line of 100,000 characters took 1.9 ms whole and one of a million 24
  ms, more than a frame. A link that may go on past what was read is not shown,
  as its target would be cut.
- **Paths are found by Ghostty's own pattern, written out by hand**, as its
  look-behinds are beyond the regex crate. It agreed with the pattern on 300,000
  random lines. In a plain shell it takes the words after an undotted path too,
  so `/etc/hosts for details` finds no file, as in Ghostty.
- **A text file on another host opens in a file tab** of the innermost worktree
  holding it, which comes to the front, as no editor here can read it. One in no
  worktree beeps.
- **Cells of one OSC 8 target are underlined together**, even two links beside
  each other, where Ghostty tells them apart by an id the bindings do not give.
- **The web and mail are judged in place**, with no file to read, and the
  browser gets the parsed URL rather than the text, so what was judged is what
  opens.
- **A web or mail link nothing opened is alerted on macOS alone.** On Linux GPUI
  logs the portal's refusal and tells the app nothing.
