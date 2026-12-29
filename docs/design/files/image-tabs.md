# Image tabs

Why an image's file tab went the way it did.

- **Text wins where a name types a file as both**, so an SVG opens as text, and
  a `.png` holding text reads as text, one from before UTF-8 too. A PDF is no
  image here; a click opens it in its default app on this machine
  (files/rendered-tabs.md). The format comes from the bytes, a JPEG saved as
  `.png` being common.
- **On a Mac a tab draws what macOS decodes**: HEIC, AVIF, JPEG XL, ICNS, PSD,
  TGA, EXR and camera raws among 70 extensions. On Linux it draws BMP, GIF, ICO,
  JPEG, PNG, TIFF and WebP, what GPUI's decoder reads. The names are a table, as
  the text ones are (files/file-tabs.md), and a request says which system's app
  asks, so a Mac opens a HEIC on a Linux host too, decoding the bytes itself.
  Cost: a kind a later macOS learns to decode waits for a new table.
- **ImageIO decodes every format on a Mac, PNG and JPEG too.** It turns a photo
  upright, reads the first picture alone and takes a colour profile into
  account: what is held is sRGB at 8 bits a channel, the space GPUI draws in.
  GPUI's decoder passes a Display P3 picture's numbers on as sRGB, which draws
  it duller. Cost: colours past sRGB are drawn at its edge, on a wide display
  too, and on Linux no profile is read.
- **The committed copy is drawn beside the file where their bytes differ**,
  captioned Before and After, the committed copy being the one rows count from.
  No pixel diff, no Unified or Split, no arrows or find.
- **The caption gives the file's own size** in pixels and bytes, whatever is
  held.
- **An image is capped at 32 MiB a copy, against text's 1 MiB**: a picture's
  cost is its pixels, not its file. A copy is held at most 3,072 pixels on its
  longest side, 36 MB, and never scaled up. ImageIO scales as it decodes: a
  48-megapixel JPEG peaked at 183 MB and took 0.13 s, against 594 MB and 0.23 s
  in GPUI's decoder, and a PNG of it at 237 MB against 474. One picture is
  decoded at a time on a Mac, or two tabs would add their peaks. Cost: on Linux
  the whole picture is decoded before it is scaled, so its peak grows with the
  file.
- **Copies are decoded off the main thread as a read lands**, so the first frame
  drawn after it has them; handed to GPUI as bytes, a copy is decoded on its
  first draw and the tab shows empty boxes until a later frame.
- **A read decodes only a copy whose bytes changed**, known by their digest: a
  git change or a save beside it reads the file again, and two photographs took
  over a tenth of a second each time.
- **A committed copy the tab holds is not read or sent again.** A read names it
  by git's id for it, and the daemon looks up the id the path now has before
  anything else. Every git change in the worktree reads the tab again, and for
  25 MB the lookup took 6 ms against 28 ms to read it and write it as base64,
  with 1.7 s of zlib on top for a remote host. The file on disk is still read
  whole.
- **A deleted image's tab keeps the copy it last read on disk**, as a deleted
  text file keeps its last text.
- **A committed copy git could not read keeps the one last drawn** beside the
  file as it now is; with none drawn before, the tab says git could not say.
  Taken as no copy, one failed git run would drop Before from the tab.
- **A file that does not decode shows the binary notice**, or the too large one
  past 1 MiB, both with Open in Editor, rather than an empty tab.
- **Costs**: a committed copy past the cap or not an image is left out, so the
  tab draws one copy while its dot says modified; a GIF draws its first frame;
  there is no checkerboard behind transparency; and a Git LFS file's committed
  copy is its pointer, read raw as `git diff` reads it, so it draws one copy.
- **An image tab takes no find bar**, having nothing to target, where a notice
  keeps its find, with no bar drawn, for rows a later read may bring.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **An image read loads the file whole though it has not changed** (2026-11-06
  review), a git change or a scope switch reading every tab again: the reads are
  paced at ten times their cost, as text tabs are, and a signature check would
  be a second way to tell a file unchanged beside the one the watch keeps.
- **Images share the daemon's file read with text up to the committed side**
  (2026-11-06 review): both resolve the side, the merge base and the gone file
  the same way, and a reader of their own would repeat those.
- **Under Branch, a git read that fails right after a scope switch keeps the
  last copies drawn** (2026-11-06 review), which may be `HEAD`'s captioned
  Before: rows keep the other scope's text the same way, under Costs left under
  Branch in files/modified-and-branch.md, and the next read puts it right.
