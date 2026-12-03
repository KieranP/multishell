import MultishellAppCore
import Testing

@testable import MultishellHighlight

@Suite
struct HighlightQueryCorrectionsTests {
  @Test func anSCSSMixinOrFunctionNameIsAFunction() {
    let text = "@mixin big($a) { width: $a; }\n@function twice($n) { @return $n * 2; }"

    #expect(HighlightProbe.role(of: "big", in: text, language: .scss) == .function)
    #expect(HighlightProbe.role(of: "twice", in: text, language: .scss) == .function)
  }

  @Test(arguments: [HighlightLanguage.css, .scss])
  func aCustomPropertyIsAVariableWhereDefinedAndWhereUsed(language: HighlightLanguage) {
    let defined = ":root { --main: red; }"
    let used = "p { color: var(--main); }"

    #expect(HighlightProbe.role(of: "--main", in: defined, language: language) == .plain)
    #expect(HighlightProbe.role(of: "--main", in: used, language: language) == .plain)
  }

  @Test func aSvelteElseIfIsAKeyword() {
    let text = "{#if a}x{:else if b}y{/if}"

    #expect(HighlightProbe.role(of: "else if", in: text, language: .svelte) == .keyword)
  }

  @Test func aCustomPropertyLeavesAnOrdinaryPropertyAnAttribute() {
    let text = ":root { --main: red; color: blue; }"

    #expect(HighlightProbe.role(of: "color", in: text, language: .css) == .attribute)
  }

  @Test func aDiffsAddedAndRemovedLinesTakeTheirRolesSignIncluded() {
    let text = "-old line\n+new line\n"
    let spans = HighlightProbe.spans(in: text, language: .diff)

    #expect(HighlightProbe.role(of: "-old line", in: text, spans: spans) == .removed)
    #expect(HighlightProbe.role(of: "+new line", in: text, spans: spans) == .added)
    #expect(HighlightProbe.role(of: "-", in: text, spans: spans) == .removed)
    #expect(HighlightProbe.role(of: "+", in: text, spans: spans) == .added)
  }

  @Test func aDiffsFileHeaderSignsTakeTheRemovedAndAddedRoles() {
    let text = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n"
    let spans = HighlightProbe.spans(in: text, language: .diff)

    #expect(HighlightProbe.role(of: "---", in: text, spans: spans) == .removed)
    #expect(HighlightProbe.role(of: "+++", in: text, spans: spans) == .added)
  }

  @Test func anINIValueIsAStringAndALastLineWithoutANewlineStillColours() {
    let text = "[core]\nname = x\n# note\nlast = y"
    let spans = HighlightProbe.spans(in: text, language: .ini)

    #expect(HighlightProbe.role(of: "core", in: text, spans: spans) == .type)
    #expect(HighlightProbe.role(of: "x", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "# note", in: text, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "y", in: text, spans: spans) == .string)
  }

  @Test func aJSON5KeyIsAStringQuotedOrNotAndItsCommentsAndTrailingCommaParse() {
    let text =
      "{\n  // c\n  bare: 'x',\n  \"quoted\": Infinity,\n  n: { m: null, },\n  last: 1,\n}\n"
    let spans = HighlightProbe.spans(in: text, language: .json5)

    #expect(HighlightProbe.role(of: "// c", in: text, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "bare", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "\"quoted\"", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "'x'", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "null", in: text, spans: spans) == .number)
    #expect(HighlightProbe.role(of: "last", in: text, spans: spans) == .string)
  }
}
