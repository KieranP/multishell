# Image tabs

Why an image's file tab went the way it did. Newest at the bottom.

- **Text wins where a name types a file as both**, so an SVG opens as text, and
  a `.png` holding text reads as text. A PDF is no image here; a click opens it
  in its default app on this machine (files/rendered-tabs.md). The images a tab
  draws are BMP, GIF, ICO, JPEG, PNG, TIFF and WebP, what GPUI's decoder reads;
  Swift's ImageIO also drew HEIC and ICNS. The format comes from the bytes, a
  JPEG saved as `.png` being common.
- **The committed copy is drawn beside the file where their bytes differ**,
  captioned Before and After, the committed copy being the one rows count from,
  with a hairline between. Where the bytes match, or one side is missing, one
  copy shows uncaptioned by side. No pixel diff, no Unified or Split, no arrows
  or find.
- **Each copy is drawn a point to a pixel at most, its caption under it**,
  `160 × 100 pixels, 17 KB`, the file's own size whatever is held.
- **An image is capped at 32 MiB a copy, against text's 1 MiB**: a picture's
  cost is its pixels, not its file. A copy is held at most 3,072 pixels on its
  longest side, 36 MB, and never scaled up. Cost: GPUI decodes the whole picture
  before it is scaled, so the peak while decoding grows with the file, where
  ImageIO scaled as it decoded.
- **Copies are decoded off the main thread as a read lands**, so the first frame
  drawn after it has them; handed to GPUI as bytes, a copy was decoded on first
  draw and the tab showed empty boxes until a later frame.
- **A hidden tab lets its copies go** as it does rows, and reads them again when
  shown.
- **A deleted image's tab keeps the copy it last read on disk**, as a deleted
  text file keeps its last text.
- **A committed copy git could not read keeps the one last drawn** beside the
  file as it now is; with none drawn before, the tab says git could not say.
  Taken as no copy, one failed git run dropped Before from the tab.
- **A file that does not decode shows the binary notice**, or the too large one
  past 1 MiB, both with Open in Editor: it drew an empty tab.
- **Costs**: a committed copy past the cap or not an image is left out, so the
  tab draws one copy while its dot says modified; a GIF draws its first frame;
  there is no checkerboard behind transparency; and a Git LFS file's committed
  copy is its pointer, read raw as `git diff` reads it, so it draws one copy.
- **An image tab takes no find bar**, having nothing to target, where a notice
  keeps its bar for rows a later read may bring.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again. The Swift
build's entries on ImageIO, object ids and its debug readout went with it.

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
