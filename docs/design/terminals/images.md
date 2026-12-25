# Images in a pane

What a program shows by the Kitty graphics protocol. libghostty parses it and
says where each image goes; this app draws them.

- **Both terminals keep the images.** The daemon's answers the program, so it
  has to know which ones arrived. The app's has the pixels to draw. The bytes
  reach the app in the output it is sent anyway, over ssh too.
- **An image named by a file or shared memory is read by the daemon**, which
  passes it on in the output as if the program had sent the contents. The app
  could not read it later: a temporary file and shared memory are gone once
  read. Only a pane of this machine may name one. A remote pane's program is
  told it cannot, and sends the pixels instead, as it would under ssh in any
  terminal.
- **A named path may be anything a program likes to write**, so only a regular
  file is opened, never a device, a FIFO or anything under `/proc`, `/sys` or
  `/dev`. One longer than `image-storage-limit` is not read. One that takes over
  five seconds is given up.
- **A temporary file is deleted once read, but only in a temporary folder and
  with `tty-graphics-protocol` in its path**, which is Kitty's rule. Symbolic
  links are followed first, so a link there deletes nothing elsewhere.
- **Shared memory on a Mac is read by a libghostty terminal made for it.**
  Darwin only lets it be mapped, which no safe call does. A PNG in it reaches
  the app as decoded pixels. On Linux it is a file and is read as one.
- **A reattach shows the newest images at once**, and the rest when the program
  sends them again (reattaching.md).
- **A PNG's size is read from its header first.** libghostty checks its limit of
  10,000 pixels a side only after decoding, so a small file claiming a huge size
  would get the memory before it was refused. One at the limit still takes 400
  MB while it is decoded, as in Ghostty. The decoder is set for the whole
  process before any terminal exists, as libghostty takes none later.
- **`image-storage-limit` counts decoded pixels, for each of a terminal's two
  screens**, 320 MB unless the user's file says otherwise. 0 turns images off.
  Over the limit the oldest go first, starting with those shown nowhere. The app
  sends it to the daemon at launch and again when the file changes.
- **An image goes under the backgrounds, under the text or over it** by its
  depth, as in Ghostty. The cursor is over the first two and under the last. One
  that runs past the grid is drawn over the padding and cut at the pane's edge.
- **A placeholder character draws nothing itself**, only its piece of the image.
- **Each image is drawn from a copy with its edge pixels repeated once around
  it.** GPUI keeps small images side by side in one texture, so an enlarged one
  blended with its neighbour along the edges.
- **Clear Screen away from a prompt takes every image in the screen**, on the
  cursor's row and below too, as in Ghostty, though the text there stays.
- **An image over 8192 pixels a side is drawn from a smaller copy**, as a larger
  texture fails on some graphics cards.
- **An animation plays only while its pane is drawn**, at 120 frames a second at
  most.

## What images cost

A pane with no images compares one number each time it is drawn.

An image on screen is held four times: in the daemon, in the app's terminal, in
the copy GPUI draws from and on the graphics card. Each takes 4 bytes a pixel,
or 3 in the two terminals where the program sent raw pixels with no
transparency. A 3840 by 2160 PNG is 33 MB in each, 133 MB in all. The last two
go once the pane is drawn without it, so a hidden tab keeps those it last
showed. At the default limit a pane full of images costs up to 1.28 GB, 320 MB
in each of the four, and half that once they scroll away. Raw pixels with no
transparency cost a third more in the last two.

Decoding holds up the app's window and every session on that daemon, since each
parses on one thread. A 3840 by 2160 PNG of 6.8 MB takes each of the two 53 ms,
in a release build on one Mac.
