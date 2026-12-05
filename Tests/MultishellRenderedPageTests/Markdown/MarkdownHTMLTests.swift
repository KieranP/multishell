import Testing

@testable import MultishellRenderedPage

struct MarkdownHTMLTests {
  private func body(_ text: String) -> String {
    MarkdownHTML.body(of: text)
  }

  @Test func tablesTaskListsAndStrikethroughRenderAsGitHubRendersThem() {
    let html = body(
      """
      | Header | Meaning |
      | --- | --- |
      | `Retry-After` | Seconds |

      - [x] done
      - [ ] open

      ~~gone~~ and https://example.com
      """
    )

    #expect(html.contains("<table>"))
    #expect(html.contains("<th>Header</th>"))
    #expect(html.contains("<code>Retry-After</code>"))
    #expect(html.contains("type=\"checkbox\" checked=\"\" disabled=\"\""))
    #expect(html.contains("<del>gone</del>"))
    #expect(html.contains("<a href=\"https://example.com\">https://example.com</a>"))
  }

  @Test func rawHTMLIsKeptButTheTagsGitHubFiltersAreEscaped() {
    let html = body(
      """
      <p align="center"><img src="logo.png" alt="Logo"></p>

      <script>alert(1)</script>
      """
    )

    #expect(html.contains("<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>"))
    #expect(!html.contains("<script>"))
    #expect(html.contains("&lt;script>"))
  }

  @Test func linkMetaAndBaseTagsAreEscapedAsGitHubsSanitizerDropsThem() {
    let html = body(
      """
      <link rel="preconnect" href="https://tracker.example">

      Text <meta http-equiv="refresh" content="0; url=https://x.example"> and <BASE href="/">
      """
    )

    #expect(html.utf8.firstRange(of: "<link".utf8) == nil)
    #expect(!html.contains("<meta"))
    #expect(!html.contains("<BASE"))
    #expect(html.contains("&lt;link rel=\"preconnect\""))
  }

  @Test func eachHeadingGetsGitHubsIdRepeatsNumbered() {
    let html = body("# Rate limits\n\n## Rate limits\n\n## `config` & more!")

    #expect(html.contains("<h1><a id=\"rate-limits\""))
    #expect(html.contains("<h2><a id=\"rate-limits-1\""))
    #expect(html.contains("<a id=\"config--more\""))
  }

  @Test func aHeadingsIdLeavesOutItsImagesAltTextAsGitHubsDoes() {
    #expect(body("# ![logo](logo.png) Multishell").contains("<h1><a id=\"-multishell\""))
  }

  @Test func aFencedBlockIsColouredInTheLanguageItsFenceNames() {
    let html = body("```swift\nlet answer = 42\n```\n")

    #expect(html.contains("<pre class=\"code\"><code>"))
    #expect(html.contains("<span class=\"hl-keyword\">let</span>"))
    #expect(html.contains("<span class=\"hl-number\">42</span>"))
    #expect(!html.contains("42\n</code>"), "the closing fence's newline is not drawn as a line")
  }

  @Test func aBlockInALanguageWithNoGrammarIsEscapedPlainText() {
    let html = body("```nothing\n<b>&</b>\n```\n\n    indented <i>")

    #expect(html.contains("<pre class=\"code\"><code>&lt;b&gt;&amp;&lt;/b&gt;</code></pre>"))
    #expect(html.contains("<code>indented &lt;i&gt;</code>"))
  }

  @Test func aTagJoinedToAPrependCharacterInABlockIsStillEscaped() {
    let html = body(
      "```\n\u{600}<link rel=preconnect href=https://10.0.0.1/ x=\n\u{110BD}&amp;\n```"
    )

    #expect(html.utf8.firstRange(of: "<link".utf8) == nil)
    #expect(html.contains("\u{600}&lt;link"))
    #expect(html.contains("\u{110BD}&amp;amp;"))
  }

  @Test func aRemoteImageIsAskedOfTheAppAndALocalOneOfTheWorktree() {
    let html = body(
      """
      [![Build status](https://ci.example.com/badge.svg)](https://ci.example.com) ![Diagram](docs/flow.png)

      <picture><source srcset="https://a.example/dark.png 1x, https://a.example/dark@2x.png 2x">
      <img src='https://a.example/light.png'></picture>
      """
    )

    #expect(
      html.contains(
        "<a href=\"https://ci.example.com\"><img src=\"multishell-remote://ci.example.com/badge.svg\" alt=\"Build status\" /></a>"
      )
    )
    #expect(html.contains("<img src=\"docs/flow.png\" alt=\"Diagram\" />"))
    #expect(
      html.contains(
        "srcset=\"multishell-remote://a.example/dark.png 1x, multishell-remote://a.example/dark@2x.png 2x\""
      )
    )
    #expect(html.contains("<img src='multishell-remote://a.example/light.png'>"))
  }

  @Test func anAddressWithoutASchemeButAHostIsReadOverHTTPSAsOnGitHub() {
    let html = body(
      """
      ![Logo](//cdn.example.com/logo.png) [docs](//example.com/docs)
      <img src="//cdn.example.com/badge.svg"> <a HREF='//example.com/b'>b</a>

      <p align="center"><img width="80" src = //cdn.example.com/c.png></p>
      """
    )

    #expect(
      html.contains("<img src=\"multishell-remote://cdn.example.com/logo.png\" alt=\"Logo\" />")
    )
    #expect(html.contains("<a href=\"https://example.com/docs\">docs</a>"))
    #expect(html.contains("<img src=\"multishell-remote://cdn.example.com/badge.svg\">"))
    #expect(html.contains("<a HREF='https://example.com/b'>b</a>"))
    #expect(html.contains("<img width=\"80\" src = multishell-remote://cdn.example.com/c.png>"))
    #expect(!html.contains("\"//"))
  }
}
