# multishell-ui

The controls the window is made of, such as buttons, menus, text fields, sheets
and the icon picker, and what they are drawn with: the theme, the sizes and the
icons.

## What it leaves out

It knows no feature of the app and never the daemon. A feature hands it plain
values, so a control cannot come to depend on what one feature means by them. It
has no words of its own either: the app, which has the catalogue, gives them
with the control or once at launch in `ControlWords`.

## Main modules

- `components`: the controls. `components::settings_style` holds the Settings
  window's, in the system's colours rather than the theme's.
- `theme`: a theme file's colours, and the built-in themes.
- `appearance`: the theme, sizes and UI font in force, read by each view.
- `fonts`: the font families of the interface and of code, and the bundled font.
- `metrics`: the sizes more than one feature draws at, scaled from the user's UI
  font size.
- `icons` and `picker_glyphs`: the glyphs, and those a project's icon is picked
  from.
- `installed_families` and `installed_faces`: the fonts on this machine, by name
  and by file.
- `motion`: a row or tab sliding to its new place.
- `key_binding` and `keyboard_layout`: keys bound to actions.
- `control_words`: the words a control says whatever it is for.
- `nodes_for_test`: what a screen reader is given, behind `test-support`.

## Read more

- [themes.md](../../docs/design/appearance/themes.md): what a theme decides.
- [window-chrome.md](../../docs/design/appearance/window-chrome.md): how the
  window is drawn.
- [interface.md](../../docs/develop/adding/interface.md): adding a theme, a
  colour or an icon.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
