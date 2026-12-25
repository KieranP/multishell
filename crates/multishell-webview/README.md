# multishell-webview

The Rendered side of a file tab: a Markdown or SVG file made into an HTML page,
the fetching of its remote images, and the web view that draws it on macOS. On
Linux the page opens in the browser.

## What it leaves out

It links the highlighter, for code blocks, and no other crate of ours. It is the
only crate that may fetch from the network itself, so there is one place to read
for what does. It fetches images over HTTPS from public addresses alone, so a
page cannot send a request to this machine or its network. A page runs no script
of its own.

## Main modules

- `page`: a file's whole page, for the window or for a browser.
- `markdown` and `html`: Markdown to HTML, and the tags and attributes a page
  may keep.
- `style`: the page's stylesheet, in the theme's colours and the tab's font.
- `page_image`: an image a page names, and its bytes once read. `inline_image`
  carries one in the page; `remote_images` fetches those from the web.
- `page_link` and `page_address`: what a click on a link may do, and where the
  page says it is.
- `web_view`: the page in a `WKWebView`, on macOS alone.

## Read more

- [rendered-tabs.md](../../docs/design/files/rendered-tabs.md): why a web view,
  and what a page may load.
- [unsafe-code.md](../../docs/develop/unsafe-code.md): why `web_view` needs
  `unsafe`.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
