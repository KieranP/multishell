# Rendered tabs

Why a Markdown or SVG tab's Rendered page went the way it did. Newest at the
bottom. The Rust build is getting its page in steps (12h in TODO.md). Entries
that name cmark, WebKit or a content policy describe the Swift build until the
step that replaces them lands; what each says a user sees binds both.

- **A Markdown or SVG tab gets a Source | Rendered switch beside Unified |
  Split**, as GitHub has Code | Preview. Source is the tab as it was. One choice
  for every such tab, kept with the settings as Unified | Split is
  (files/file-tabs.md), starting on Source. Picked by extension, `.md`,
  `.markdown` and `.svg` in any case; a tab showing a notice, a hidden tab's
  let-go rows or a deleted file's removed lines has nothing to render and offers
  no switch.
- **WebKit draws the page, not TextKit** (owner's pick, 2026-12-03, over a
  native renderer with gutter marks). GitHub renders a safe subset of raw HTML
  and this repository's README is mostly `<p align>`, `<picture>` and `<table>`;
  a native renderer would have needed a hand-written HTML subset and table
  layout of its own and still drawn that README differently. Cost: WebKit in an
  app that had none, and a WebContent process per shown page
  (develop/memory.md).
- **Rendered draws the file on disk and none of its changes.** No gutter, no
  tints, the arrows and Unified | Split greyed and the counts faded, so the bar
  keeps its width. Removed text and review comments are read in Source: a
  comment picked in the Review panel scrolls to nothing on the page, and a
  switch drops that ask rather than keep it for Source.
- **The page is drawn from the text the tab read**, not from the disk, so it
  re-renders on the tab's own re-reads and paces, and a gone file's page is its
  last text. A re-read reloads the page at the scroll it had; one that only
  marks the same text afresh, staged or against another base, does not. A read
  that starts or ends a tab's page starts it over as the switch does. Building,
  laying out and painting the page counts as highlighting the rows would, so the
  next read waits ten times it as well; the wait for its images does not.
- **comrak parses it, the Rust port of the cmark-gfm GitHub uses**, with
  GitHub's extensions: tables, strikethrough, autolinks, task lists, footnotes
  and the tag filter, which escapes `<script>`, `<style>`, `<iframe>`,
  `<textarea>`, `<title>`, `<xmp>`, `<noembed>`, `<noframes>` and `<plaintext>`.
  `<link>`, `<meta>` and `<base>` are escaped too, as GitHub's sanitizer drops
  them: a `<link rel=preconnect>` opens a connection no content policy governs.
  Other raw HTML is kept.
- **The tag filter and the addresses are our own pass over comrak's HTML**, not
  its tag filter extension, which lacks the last three tags. The pass cuts the
  page at its tags by the HTML standard's rule, so it sees the tags the page's
  parser will, and a tag whose quote never closes is dropped by both.
- **A `<picture>` or `srcset` is settled on one image as the page is built**,
  Blitz drawing neither. A source applies by its type and by the theme's
  appearance; a condition on the width never applies, as no width is known yet,
  and the picture falls back to its `<img>`. An image with a written width or
  height takes the sharpest candidate. One without takes the natural size's,
  since a `2x` file would draw at twice its size: it is softer than WebKit's on
  a Retina display.
- **A fenced block is coloured by the file tabs' highlighter** in the language
  its fence names, each block parsed alone, one class per role that the page's
  style colours from the theme. A PHP block without `<?` is read after an
  `<?php` of ours, as in Source.
- **Each heading carries GitHub's id**, github-slugger's rule with `-1`, `-2` on
  repeats, so a `#heading` link written against GitHub lands here. No script
  runs, so `#user-content-` prefixes are not mapped.
- **No script of the page's own runs.** `allowsContentJavaScript` is off. The
  app's own script runs in a content world the page cannot reach; WebKit runs it
  whatever that setting says (RenderedPageViewTests).
- **The page loads nothing but images**: worktree ones, inline `data:` ones and
  `https:` ones, as GitHub draws a README's badges. A `<meta>`
  Content-Security-Policy before the body says so; raw HTML can add none, its
  `<meta>` being escaped. Opening a file is the user's own request, so its
  images are fetched; the app's rule is no telemetry or tracking (user's call,
  2026-12-03). Plain `http:` is refused (same call). An address at
  `//host/path`, a Markdown image or link or a raw HTML `src` or `href`, is read
  as `https:` when the page is built, as on GitHub; it would otherwise resolve
  against the worktree's scheme. DNS prefetch is off.
- **A remote image is fetched by the app from a public address alone** (user's
  call, 2026-12-03): an untrusted README could otherwise send a GET to this Mac
  or its network, which GitHub's image proxy never reaches. So the page names
  each `https:` image, a Markdown image or a raw HTML one, under a
  `multishell-remote:` scheme, and nothing it names over `https:` itself, a CSS
  background say, is fetched. HTML that writes that scheme itself is fetched as
  an image is. The app resolves its host, connects to the first public address
  the resolver gives (public by the Ruby ssrf_filter gem's lists,
  Rust's own `is_global` being unstable), checks TLS against the host's name,
  and asks with no cookie or referrer. A redirect is followed five times at
  most, `https:` only, each one resolved and checked again. Only a 200 with an
  `image/` type is drawn, and one past 32 MiB is refused. A `.local` host is
  never looked up: no answer could be public, and asking can raise macOS's Local
  Network prompt (round 22). Lookups run four at a time: a stalled resolver held
  a thread per image, and file reads queued behind them (round 15). Connections
  run six at a time, as a browser opens to one host: each holds its reply whole,
  and a page of forty images held forty open (round 19). Cost: one connection
  per image, and a host whose first public address is unreachable from here is
  not tried at another.
- **hyper speaks HTTP over a connection we open**, not a whole client such as
  reqwest: the address checked is then the one connected to, and a client's
  resolver hook never sees a host written as an address.
- **rustls checks a certificate against the system's trusted roots**, not the
  system's own checker, which may fetch an issuer or a revocation list from any
  address an untrusted certificate names. Cost: a revoked certificate is taken.
  Its aws-lc-rs provider is used, as rustls deprecates its ring one.
- **A worktree image comes through the app's own `multishell-file:` scheme**,
  the page's address being the file's own there, so relative paths resolve from
  its folder and `/` from the worktree's root, as GitHub resolves them. WebKit
  resolves `..` and never climbs past the root. The model then reads only an
  image or SVG inside the worktree, through the same link check as every read
  (files/file-tabs.md) and under the image tabs' 32 MiB cap. Its type is read
  from where a link led, since a `.png` link may lead to an SVG.
- **A link opens by the clicked-link rule**: a worktree file in a tab, a `http`
  or `https` page in the default browser, a fragment on the page's own address
  scrolled to by WebKit, anything else a beep. Every other navigation, a meta
  refresh, a form, a dropped file or Reload, is cancelled. A force click shows
  no preview, which would load the link outside the page's policy.
- **Nothing is kept on disk**: one in-memory website data store for every page.
- **Find searches the page's text in the model**, as for rows: the page reports
  its text nodes joined in document order once loaded, the model counts matches
  in UTF-16 units, and the app's script paints them with the CSS Custom
  Highlight API, the selected one apart. So the bar keeps its count, Return
  steps and a switch of rendering starts the search over. A selected match is
  scrolled to across the page, and sideways in a wide code block or table. The
  bar and `tabs find` count nothing until the page has reported, nor is a find
  painted, and `tabs step` is refused as the tab showing a page, which lights no
  arrow. Text a closed `<details>` hides is counted. A soft line break renders
  as a space, not GitHub's newline, so a phrase wrapped in the source is found;
  a newline inside raw HTML text still is not.
- **The scroll is kept in the model as the page's offset**, sent 100 ms after a
  scroll settles, so a hidden tab shown again and a re-read reopen where it was
  read. Runtime only: a relaunch opens at the top.
- **Blitz lays each page out and paints it on a thread of the page's own**
  (12h), which parses, lays out, decodes images and paints while the window only
  asks and waits. It paints any part of the page, as a page taller than the
  GPU's largest texture has to be shown in bands. A 42 KB README (21,000 points
  tall, 900 wide at 2x) is laid out in 57 ms in a release build and a window 800
  points tall of it painted in 3 to 5 ms. Its document takes 30 MB and the bands
  kept for a window that size about 25 MB, held again in the window's atlas.
- **A debug build optimises the painter and the page's crate**, which brings that
  window from 0.3 to 0.4 s down to 13 to 26 ms. It adds about 6 s to a clean
  build and 3 s to each build that changes the page's crate. Layout stays at
  0.3 s: stylo is left unoptimised, as no paint waits for it.
- **A tab holds the page as bands 512 device pixels tall**, those in view and one
  above and below them, as a 42 KB README is 300 MB of pixels at 2x. A band
  that leaves is dropped from the window's texture atlas too, which never lets go
  of an image by itself.
- **The last page stays up until the next is painted**, then gives way to it
  whole, so a save, a theme or a new width never shows a blank. A page opened
  over nothing is held back up to 150 ms for images that come at once, and one
  opened over the last up to a second, or each save would shift its text as they
  came. What comes later lays the page out again.
- **A tab keeps 8 MB of the remote images it fetched**, as each save opens its
  page anew and would fetch every badge again.
- **A page's worktree image is asked for by a request of its own.** The one a
  tab reads its file with answers a link with the path it holds and an SVG with
  its lines, and runs git for the committed copy.
- **A page nests 512 levels deep**, as Chrome's do. What is nested deeper is
  moved up to the last level in the order it was written: styling, layout and
  painting all recurse, and a README of ten thousand `<div>` would otherwise end
  the app. The page's thread has a stack for that depth in a debug build. Cost:
  html5ever looks back through every open tag at each new one, so such a page
  still keeps its thread busy for seconds.
- **The page's addresses take the content policy's place.** Blitz asks us for
  everything a page loads, and only a worktree image, a remote one under
  `multishell-remote:` and an inline `data:` one are answered; any other address
  is refused as it is asked for. Blitz has no script engine, its stylesheet and
  frame tags are the ones the filter escapes, and its SVG reader opens no file.
- **An image longer than 65,535 pixels on a side is not drawn**: the renderer
  panics at one.
- **An image that does not come is drawn as its alt text**, Blitz drawing
  nothing. It takes the text's size, not the one written for the image, and has
  no broken-image icon as WebKit's did.
- **Our style and a pass over the parsed page make up for what Blitz leaves
  out**: an image's `align` floats it, a centred table is centred and not its
  text, a closed `<details>` hides its bare text too, and a table's cells are
  padded a pixel less, as Blitz adds each cell's border to the one it shares.
- **A GIF shows its first frame**, where WebKit played it.
- **Inline code is padded by a no-break space before and after it**, which
  copying and Find never see, as Blitz gives an inline element no padding. Its
  background has square corners for the same reason.
- **The system's code font is registered from its files under a name of ours**:
  both say they are upright, so by its own name a page was drawn in either.
- **An SVG is drawn as an `<img>` of its own text**, from a `data:` address. An
  SVG as an image runs no script and fetches nothing it names, whatever it
  holds. Its `<?xml?>` declaration is made to name UTF-8, the text the tab
  decoded being handed over as UTF-8; WebKit trusts the declaration over a
  `charset` in the address. It fits the tab both ways and is never drawn past
  its own size; one sized only by its `viewBox` filled the width and ran off the
  bottom.
- **A PDF opens in the default app for PDFs**, Preview unless changed, from a
  click in the Files panel or a pick in the switcher. It beeped before, being
  neither text nor an image. The command line's `tabs open-file` still refuses it.
  Its type is asked before the text rule, as an empty or uncompressed PDF's
  start reads as text.

## Reviewed and left as is

- **A superseded load's `didFinish` marking the next page loaded** (round 1,
  2026-12-03): unproven. It needs WebKit to finish a load after a newer one has
  started, and no test has made it do so.
- **The own-load counter left above zero, letting a dropped file in** (round 1):
  unproven. After two reloads in a row a `data:` page loaded over it is still
  refused (RenderedPageCoordinatorTests). A `file:` load shows nothing either
  way: WebKit refuses it without read access, whatever the app answers.
- **A re-read's page shown at the top until its images load** (round 2): not
  measured. The scroll comes back, and find counts, after the load event, which
  waits for every image. Worktree ones come from disk; a remote one waits on its
  host, so a slow or unreachable host holds both until it answers or WebKit
  gives up. Restoring the scroll sooner would land it before the images'
  heights.
- **A footnote reference counted in a heading's id** (round 3): unverified.
  GitHub's Markdown API returns no heading ids to check against.
- **A page whose process dies on every load reloads each time** (round 4):
  unproven. No file has been found that kills WebKit's page process; one that
  did would be retried after each death.
- **The bar's greying read from `isRendered(_:)` in two views** (round 4): kept.
  It is an AppModel claim tested in AppCore, which the views only read.
- **The page's coordinator loads it, decides navigation, reports its text and
  paints find** (round 6): kept whole. It is the one delegate WebKit calls, and
  each of those reads the same load state; split, the parts would pass it
  between them.
- **A report begun on a page landing after a new page is asked for** (round 8):
  unproven. A test asking for a new page while the old one's text was on its way
  saw only the new page's text: the new load overtakes the old page's script
  call.
- **The code blocks' `hl-` class names** (round 8): kept. They are written once
  per highlighted run, so a full word would add bytes to every run of a large
  page; the Swift names around them say `highlight` in full.
- **Find stepped while a re-read's page builds** (round 12): kept. The bar shows
  no count, and a step moves among the old page's matches; once the new page
  reports, the selection is the new match nearest the one stepped to.
- **A worktree image redrawn only with its page** (round 13): kept. The page
  reloads when its Markdown, the theme or the font changes; nothing watches the
  images it drew, so an image changed alone shows once the page next loads. The
  app answers a worktree image `no-store`, so that load draws it as it now
  stands (RenderedPageViewTests).
- **A page's late report landing on a hidden tab** (round 15): disproven. A
  let-go tab offers no Rendered switch, so the model drops the report
  (AppModelRenderedPageTests).
- **A reply refused for a TLS close without `close_notify`** (round 17): kept.
  It happens only to one that gives no length or chunks, whose body may then be
  cut; img.shields.io, raw.githubusercontent.com, upload.wikimedia.org and
  avatars.githubusercontent.com all closed cleanly.
- **A worktree image's `stopped` id left after a late stop** (round 17):
  unproven. It needs WebKit to stop a task it has finished, which no run has
  shown.
- **Open Link from a link's context menu doing nothing** (round 17): unproven.
  It rests on WebKit sending that load as `.other`, which no run has shown.
- **A link's `ping` sending a request to this Mac** (round 19): disproven. A
  clicked `<a ping>` aimed at a loopback server sent nothing in three seconds,
  while a plain WebKit view pinged it at once.
- **Old pages kept alive by the back-forward list** (round 19): unproven. Each
  reload adds an entry WebKit's page cache may hold; the page process's
  footprint after twenty saves of an image-heavy README has not been measured.
- **A connection slot kept by a fetch cancelled as it got one** (round 20):
  disproven. A request whose task is cancelled before it connects ends at once
  and gives its slot back (tested in `remote_images`).
- **A gzip reply to a request for `identity` drawn as an image** (round 20):
  left. Refused or handed on, it draws nothing either way.
- **192.88.99.0/24 missing from the IPv4 list** (round 20): disproven.
  ssrf_filter's list as of 2026-12-03 has no such block.
