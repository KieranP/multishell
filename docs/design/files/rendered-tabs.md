# Rendered tabs

Why a Markdown or SVG tab's Rendered page went the way it did. The app draws the
page in the window on macOS and opens it in the browser on Linux, where there is
no find.

- **A Markdown or SVG tab gets a Source | Rendered switch beside Unified |
  Split**, as GitHub has Code | Preview. Source is the file tab. One choice for
  every such tab, kept with the settings as Unified | Split is
  (files/file-tabs.md), starting on Source. Picked by extension, `.md`,
  `.markdown` and `.svg` in any case; a tab showing a notice, a hidden tab's
  let-go rows or a deleted file's removed lines has nothing to render and offers
  no switch.
- **A web engine draws the page, not a renderer of ours** (owner's pick,
  2026-12-03, over a native one with gutter marks). GitHub renders a safe subset
  of raw HTML and this repository's README is mostly `<p align>`, `<picture>`
  and `<table>`; a native renderer would have needed a hand-written HTML subset
  and table layout of its own and still drawn that README differently. Cost: a
  WebContent process per shown page.
- **Rendered draws the file on disk and none of its changes.** No gutter, no
  tints, the arrows and Unified | Split greyed and the counts faded, so the bar
  keeps its width. Removed text and review comments are read in Source: a
  comment picked in the Review panel scrolls to nothing on the page, and a
  switch drops that ask rather than keep it for Source.
- **The page is drawn from the text the tab read**, not from the disk, so it
  re-renders on the tab's own re-reads and paces, and a gone file's page is its
  last text. A re-read reloads the page at the scroll it had; one that only
  marks the same text afresh, staged or against another base, does not. A read
  that starts or ends a tab's page starts it over as the switch does. Building
  the page counts as highlighting the rows would, so the next read waits ten
  times it as well (round 21); WebKit's own load, in its own process, is not
  counted.
- **comrak parses it, the Rust port of the cmark-gfm GitHub uses**, with
  GitHub's extensions: tables, strikethrough, autolinks, task lists, footnotes,
  alerts and the tag filter, which escapes `<script>`, `<style>`, `<iframe>`,
  `<textarea>`, `<title>`, `<xmp>`, `<noembed>`, `<noframes>` and `<plaintext>`.
  `<link>`, `<meta>` and `<base>` are escaped too, as GitHub's sanitizer drops
  them: a `<link rel=preconnect>` opens a connection no content policy governs.
  Other raw HTML is kept.
- **The tag filter and the addresses are our own pass over comrak's HTML**, not
  its tag filter extension, which lacks the last three tags. The pass cuts the
  page at its tags by the HTML standard's rule, so it sees the tags the page's
  parser will, and a tag whose quote never closes is dropped by both.
- **A fenced block is coloured by the file tabs' highlighter** in the language
  its fence names, each block parsed alone, and the page's style colours each
  role from the theme. A PHP block without `<?` is read after an `<?php` of
  ours, as in Source.
- **A quote opening with `[!NOTE]` or one of GitHub's four other markers is an
  alert**, in the theme's link colour whatever its kind, as a theme names no
  five colours for them. With words beside the marker on its line the whole is a
  quote, as on GitHub.
- **Front matter is a YAML code block.** Agent skills and commands open with it,
  and CommonMark alone reads it as a rule and a heading of every key. GitHub
  draws a table of the keys, which would need a YAML parser. A blank line under
  the opening `---` makes it a rule, as Pandoc has it.
- **Each heading carries GitHub's id**, github-slugger's rule with `-1`, `-2` on
  repeats, so a `#heading` link written against GitHub lands here. No script
  runs, so `#user-content-` prefixes are not mapped.
- **No script of the page's own runs.** `allowsContentJavaScript` is off. The
  app's own script runs in a content world the page cannot reach; WebKit runs it
  whatever that setting says.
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
  or its network, which GitHub's image proxy never reaches. The app resolves the
  image's host, connects to the first public address the resolver gives (public
  by the Ruby ssrf_filter gem's lists, Rust's own `is_global` being unstable),
  checks TLS against the host's name, and asks with no cookie or referrer. A
  redirect is followed five times at most, `https:` only, each one resolved and
  checked again. Only a 200 with an `image/` type is drawn, and one past 32 MiB
  is refused. Cost: one connection per image, and a host whose first public
  address is unreachable from here is not tried at another.
- **The page names each `https:` image under a `multishell-remote:` scheme**, a
  Markdown image and a raw HTML one alike, which is how the app comes to fetch
  it. Anything else the page names over `https:`, a CSS background say, is not
  fetched. HTML that writes that scheme itself is fetched as an image is.
- **Lookups run four at a time and connections six**, as a browser opens to one
  host. A stalled resolver holds a thread, which file reads would queue behind
  (round 15). Each connection holds its reply whole, and a page of forty images
  would hold forty open (round 19). A `.local` host is never looked up: no
  answer could be public, and asking can raise macOS's Local Network prompt
  (round 22).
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
  from its bytes, since a `.png` link may lead to an SVG.
- **A page shows AVIF, HEIC and JPEG XL on either system**, which a `WKWebView`
  on macOS 27.3 drew. It drew no JPEG 2000, PSD, TGA, EXR or ICNS, which a tab
  on a Mac does, so those are not sent. Cost: a browser on Linux shows the alt
  text for those it cannot decode.
- **An image WebKit has stopped asking for is never answered**: that raises, and
  ends the app. Every task is in one list on the main thread, WebKit's stop
  takes it out, and an answer goes only to one still there. Its read stops too.
- **A link opens by the clicked-link rule**: a worktree file in a tab, a `http`
  or `https` page in the default browser, a fragment on the page's own address
  scrolled to by WebKit, anything else, `mailto:` among it, a beep. A link for a
  new window leaves the page even for a fragment of it. Every other navigation,
  a meta refresh, a form, a dropped file or Reload, is cancelled. A force click
  shows no preview, which would load the link outside the page's policy.
- **Nothing is kept on disk**: one in-memory website data store for every page.
- **The app searches the page's text**, as it does rows: the page reports its
  text nodes joined in document order once loaded, the app finds the matches and
  hands them over in UTF-16 units, and its script paints them with the CSS
  Custom Highlight API, the selected one apart. So the bar keeps its count,
  Return steps and a switch of rendering starts the search over. A selected
  match is scrolled to across the page, and sideways in a wide code block or
  table.
- **Find waits for the page to report its text.** The bar and `tabs find` count
  nothing until the page has reported, nor is a find painted, and `tabs step` is
  refused as the tab showing a page, which lights no arrow.
- **What the page's find counts**: text a closed `<details>` hides is counted. A
  soft line break renders as a space, not GitHub's newline, so a phrase wrapped
  in the source is found; a newline inside raw HTML text still is not.
- **The scroll is kept on the tab as the page's offset**, sent 100 ms after a
  scroll settles, so a hidden tab shown again and a re-read reopen where it was
  read. Runtime only: a relaunch opens at the top.
- **The system draws the page** (owner's pick, 2026-12-17): WKWebView on macOS,
  and the default browser on Linux, where no system view fits in the window.
  GPUI has no child view there, and WebKitGTK sits inside another toolkit's
  window under X11 alone, not Wayland. Blitz, a Rust HTML engine, was built as
  far as a drawn page and dropped: it lays out and paints only, so links,
  `<details>`, find, selection, zoom and screen reader text were ours to write
  and keep, and every style it gets wrong would be our bug.
- **The Mac's page is made as it is shown and dropped as it is hidden**, in a
  view under what GPUI draws, so menus and dialogs lie over it. The theme's
  background covers it until WebKit has drawn, as a new `WKWebView` is white.
  Cost: zoom starts over at each load.
- **A screenshot draws WebKit's picture of the page under GPUI's frame**, whose
  own capture is clear where the page is. The picture is of the page as it
  stands and needs no window on screen. One not there in two seconds leaves the
  place clear, so a stuck page process cannot hold up `debug screenshot`.
- **A tab dragged over a page lands on a clear sheet over it**, since the page
  keeps the pointer from the group behind it. A click into it makes its group
  the focused one by the keyboard going there, for the same reason.
- **On Linux the Rendered side is a notice with an Open in Browser button**, and
  only a press opens a page: the side is kept for every such tab, so one opened
  by itself would come at each tab switch. The browser gets the text the tab
  last read. A later save is in the page at the next press, not before.
- **A page for the browser is one file that loads nothing.** No scheme there is
  ours to answer, so it has a policy of its own: images and fonts from `data:`
  alone, no script, no form. The daemon reads the worktree's images, so a remote
  host's come too, and the app's own client fetches the `https:` ones. Let the
  browser fetch those and a README could send it to this machine's network.
- **An image not there in 10 seconds shows its alt text**, as one that failed
  does, and so does each past 48 MB of them, counted as written and in the
  page's order. A README's screenshots come to a few megabytes; a browser reads
  the file whole before it draws. The worktree's are read first, so a web host
  that stalls holds none back.
- **A link in the browser is an ordinary one** to a web page or a part of the
  page. A worktree file's is a `file:` link where the worktree is on this
  machine and plain text where it is on another, as any refused link is. Cost:
  the browser opens such a file by its own rules and not in a tab.
- **An SVG opens on a page, as an image**, not as its file: a browser runs the
  scripts of an SVG opened by itself.
- **The bundled code font goes in the page where it is the file font**, as
  neither a browser nor WebKit's own process has it. It adds 1.5 MB.
- **The page is written in `.multishell-pages` in the Downloads folder**, 0700
  and the file 0600. Ubuntu's browsers are snaps, which may read a home folder
  but none of its top-level hidden ones, so not `~/.cache` or the state folder,
  and have a `/tmp` of their own (snapd's `home` interface, read 2026-12-17). A
  hidden folder inside a visible one is allowed, and stays out of the file
  manager. With no Downloads folder it is the cache folder, where a snap fails.
- **The file goes as its tab closes, and the folder as the app quits**; one a
  crash left goes at the next launch. Never sooner: a browser reads it after the
  press has returned, and again on a reload.
- **The browser is the desktop entry set for `https:`**, not the one for
  `.html`, which may be an editor. GPUI's own opener says nothing of a failure,
  which is an alert here.
- **A page's worktree image is asked for by a request of its own.** The one a
  tab reads its file with answers a link with the path it holds and an SVG with
  its lines, and runs git for the committed copy.
- **An SVG is drawn as an `<img>` of its own text**, from a `data:` address. An
  SVG as an image runs no script and fetches nothing it names, whatever it
  holds. Its `<?xml?>` declaration is made to name UTF-8, the text the tab
  decoded being handed over as UTF-8; WebKit trusts the declaration over a
  `charset` in the address. It fits the tab both ways and is never drawn past
  its own size; one sized only by its `viewBox` would otherwise fill the width
  and run off the bottom.
- **A PDF opens in the default app for PDFs**, Preview unless changed, from a
  click in the Files panel or a pick in the switcher. The command line's
  `tabs open-file` still refuses it. Its type is asked before the text rule, as
  an empty or uncompressed PDF's start reads as text.

## Reviewed and left as is

- **A superseded load's `didFinish` marking the next page loaded** (round 1,
  2026-12-03): unproven. It needs WebKit to finish a load after a newer one has
  started, and no test has made it do so.
- **The count of loads awaited left above zero, letting a dropped file in**
  (round 1): unproven. It would take WebKit asking about fewer loads than the
  app began, and no test has made it. A `file:` load shows nothing either way:
  WebKit refuses it without read access, whatever the app answers.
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
- **A report begun on a page landing after a new page is asked for** (round 8):
  unproven. A test asking for a new page while the old one's text was on its way
  saw only the new page's text: the new load overtakes the old page's script
  call.
- **The code blocks' `hl-` class names** (round 8): kept. They are written once
  per highlighted run, so a full word would add bytes to every run of a large
  page.
- **Find stepped while a re-read's page builds** (round 12): kept. The bar shows
  no count, and a step moves among the old page's matches; once the new page
  reports, the selection is the new match nearest the one stepped to.
- **A worktree image redrawn only with its page** (round 13): kept. The page
  reloads when its Markdown, the theme or the font changes; nothing watches the
  images it drew, so an image changed alone shows once the page next loads. The
  app answers a worktree image `no-store`, so that load asks for it again.
- **A page's late report landing on a hidden tab** (round 15): disproven. A
  hidden tab lets its page go, and a page let go of tells nothing more.
- **A reply refused for a TLS close without `close_notify`** (round 17): kept.
  It happens only to one that gives no length or chunks, whose body may then be
  cut; img.shields.io, raw.githubusercontent.com, upload.wikimedia.org and
  avatars.githubusercontent.com all closed cleanly.
- **Open Link from a link's context menu doing nothing** (round 17): unproven.
  It rests on WebKit sending that load as `WKNavigationTypeOther`, which no run
  has shown.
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
