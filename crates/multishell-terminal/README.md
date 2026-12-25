# multishell-terminal

The window's terminal: the screen a session's output is parsed into, the user's
Ghostty settings, keys, links and fonts, and the painting of it all.

## What it leaves out

It knows no session, tab, host or alert. The app's `terminal` module ties a pane
to those and hands over the output, colours and font. Only its tests link the
daemon, for the snapshots a screen is reattached from. Everything that runs for
each cell of a frame stays here, so the compiler can inline it.

## Main modules

- `screen`: the pane's libghostty terminal, fed a snapshot and then a stream.
- `frame`: what a pane shows, copied out so that painting never touches the
  terminal.
- `pane_painter`: backgrounds, images, text and the cursor.
- `cell_sprites`: the characters drawn by the app and not by a font.
- `config` and `loaded_settings`: the user's Ghostty files, read by Ghostty's
  rules.
- `input` and `active_keybinds`: keys, and the sequence a pane is partway
  through.
- `links` and `path_links`: addresses and file paths in a pane's text.
- `terminal_font` and `symbols`: the pane's fonts, and icons fitted to cells.

## Read more

- [engine-and-config.md](../../docs/design/terminals/engine-and-config.md): what
  is taken from the user's Ghostty config.
- [drawing.md](../../docs/design/terminals/drawing.md): what is drawn, and what
  it costs.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
