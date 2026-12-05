import Foundation
import MultishellAppCore
import Synchronization
import Testing

@testable import MultishellHighlight

@Suite
struct SyntaxHighlighterTests {
  private final class CompileAttempts: Sendable {
    let byLanguage = Mutex<[HighlightLanguage: Int]>([:])
  }
  private static let source = """
    // Says hello.
    func greet(name: String) -> String {
      let count = 42
      return "hi \\(name)"
    }
    """

  @Test func swiftKeywordsTypesStringsNumbersAndCommentsTakeTheirRoles() {
    let spans = HighlightProbe.spans(in: Self.source, language: .swift)

    #expect(HighlightProbe.role(of: "func", in: Self.source, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "String", in: Self.source, spans: spans) == .type)
    #expect(HighlightProbe.role(of: "42", in: Self.source, spans: spans) == .number)
    #expect(HighlightProbe.role(of: "// Says hello.", in: Self.source, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "hi", in: Self.source, spans: spans) == .string)
  }

  /// `(simple_identifier) @variable` comes first in the query and the
  /// function's own name pattern later, which must win.
  @Test func aLaterPatternWinsOverAnEarlierOneOnTheSameRange() {
    let spans = HighlightProbe.spans(in: Self.source, language: .swift)

    #expect(HighlightProbe.role(of: "greet", in: Self.source, spans: spans) == .function)
  }

  @Test func aGrammarThatFailsToCompileIsTriedOnceAHighlight() {
    let attempts = CompileAttempts()
    let highlighter = SyntaxHighlighter { language in
      attempts.byLanguage.withLock { $0[language, default: 0] += 1 }
      guard language != .javaScript else { throw MissingGrammar(language: language) }
      return try HighlightGrammars.compile(language)
    }

    _ = HighlightProbe.spans(in: "{a}{b}{c}", language: .svelte, highlighter: highlighter)

    #expect(attempts.byLanguage.withLock { $0[.javaScript] } == 1)
  }

  @Test func aGrammarThatFailedToCompileIsTriedAgainOnTheNextHighlight() {
    let attempts = CompileAttempts()
    let highlighter = SyntaxHighlighter { language in
      let attempt = attempts.byLanguage.withLock { byLanguage in
        byLanguage[language, default: 0] += 1
        return byLanguage[language, default: 0]
      }
      guard attempt > 1 else { throw MissingGrammar(language: language) }
      return try HighlightGrammars.compile(language)
    }

    _ = HighlightProbe.spans(in: Self.source, language: .swift, highlighter: highlighter)
    let spans = HighlightProbe.spans(in: Self.source, language: .swift, highlighter: highlighter)

    #expect(HighlightProbe.role(of: "func", in: Self.source, spans: spans) == .keyword)
  }

  @Test func anInjectionWhoseGrammarFailsKeepsTheHostsColour() {
    let highlighter = SyntaxHighlighter { language in
      guard language != .javaScript else { throw MissingGrammar(language: language) }
      return try HighlightGrammars.compile(language)
    }
    let text = "<p onclick=\"go()\">x</p>"
    let spans = HighlightProbe.spans(in: text, language: .html, highlighter: highlighter)

    #expect(HighlightProbe.role(of: "go", in: text, spans: spans) == .string)
  }

  @Test func anInjectionWhoseParserRefusesItsGrammarKeepsTheHostsColour() {
    let highlighter = SyntaxHighlighter { language in
      let compiled = try HighlightGrammars.compile(language)
      guard language == .javaScript else { return compiled }
      return CompiledGrammar(
        language: RejectedLanguage.language,
        query: compiled.query,
        injectionQuery: compiled.injectionQuery,
        rolesFor: language,
      )
    }
    let text = "<p onclick=\"go()\">x</p>"
    let spans = HighlightProbe.spans(in: text, language: .html, highlighter: highlighter)

    #expect(HighlightProbe.role(of: "go", in: text, spans: spans) == .string)
  }

  @Test func aKeptRangeOnlyInTheMarkdownBetweenHTMLBlocksParsesNoHTML() {
    let attempts = CompileAttempts()
    let highlighter = SyntaxHighlighter { language in
      attempts.byLanguage.withLock { $0[language, default: 0] += 1 }
      return try HighlightGrammars.compile(language)
    }
    let text = "<p>\n</p>\n\nProse row\n\n<div>\n</div>\n"
    let prose = (text as NSString).range(of: "Prose row").integerRange
    var cache = HighlightPassCache()

    _ = highlighter.spans(in: text, language: .markdown, cache: &cache, within: [prose])

    #expect(attempts.byLanguage.withLock { $0[.html] } == nil)
  }

  @Test func anInjectionReachingNoRangeAskedForIsNotParsed() {
    let text = "<script>var a</script>\n<script>let b</script>"
    let reached = (text as NSString).range(of: "b<").integerRange
    var cache = HighlightPassCache()

    let spans = SyntaxHighlighter.shared.spans(
      in: text,
      language: .html,
      cache: &cache,
      within: [reached],
    )

    #expect(HighlightProbe.role(of: "var", in: text, spans: spans) != .keyword)
    #expect(HighlightProbe.role(of: "let", in: text, spans: spans) == .keyword)
  }

  @Test func anAttributeAboveARangeAskedForInTheSameTagIsNotParsed() {
    let text = "<p onclick=\"go()\"\n  style=\"color: red\">x</p>"
    let reached = (text as NSString).range(of: "  style=\"color: red\">x</p>").integerRange
    var cache = HighlightPassCache()

    let spans = SyntaxHighlighter.shared.spans(
      in: text,
      language: .html,
      cache: &cache,
      within: [reached],
    )

    #expect(HighlightProbe.role(of: "go", in: text, spans: spans) != .function)
    #expect(HighlightProbe.role(of: "color", in: text, spans: spans) == .attribute)
  }

  @Test func aHostCaptureReachingNoRangeAskedForIsNotQueried() {
    let text = "let a = 1\nvar b = 2"
    let reached = (text as NSString).range(of: "var b").integerRange
    var cache = HighlightPassCache()

    let spans = SyntaxHighlighter.shared.spans(
      in: text,
      language: .swift,
      cache: &cache,
      within: [reached],
    )

    #expect(HighlightProbe.role(of: "let", in: text, spans: spans) == nil)
    #expect(HighlightProbe.role(of: "var", in: text, spans: spans) == .keyword)
  }

  @Test func aHostCaptureOpenedAboveARangeAskedForStillColoursIt() {
    let text = "/* a\nb */\nlet c"
    let reached = (text as NSString).range(of: "b */").integerRange
    var cache = HighlightPassCache()

    let spans = SyntaxHighlighter.shared.spans(
      in: text,
      language: .swift,
      cache: &cache,
      within: [reached],
    )

    #expect(HighlightProbe.role(of: "b", in: text, spans: spans) == .comment)
  }

  @Test(arguments: ["Under \"P > A\", set", "Tom & Jerry", "Tom &1 Jerry", "Tom &# Jerry"])
  func aGreaterThanOrBareAmpersandInSvelteTextLeavesTheMarkupAndStyleAfterItHighlighted(
    words: String
  ) {
    let prose = String(repeating: "and many more words follow on this line, ", count: 8)
    let text = """
      <div>
        <p>
          Start a <a
            href="https://example.com"
            target="_blank">token</a
          >. \(words) the
          \(prose)
        </p>
      </div>
      <section></section>

      <style>
        p { margin: 0; }
      </style>
      """
    let spans = HighlightProbe.spans(in: text, language: .svelte)

    #expect(HighlightProbe.role(of: "section", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "margin", in: text, spans: spans) == .attribute)
  }

  @Test func markdownEndingInACRLFIsGivenToItsGrammarUnchanged() {
    #expect(SyntaxHighlighter.grammarInput(from: "a\r\n", language: .markdown) == "a\r\n")
  }

  @Test func aRangeCountsInUTF16SoAnEmojiBeforeItShiftsNothing() {
    let text = "let 🙂 = 1\nfunc f() {}"
    let spans = HighlightProbe.spans(in: text, language: .swift)
    let funcRange = (text as NSString).range(of: "func")

    #expect(
      spans.contains { span in
        span.role == .keyword && span.range == funcRange.integerRange
      }
    )
  }

  /// One word each grammar's query must colour, so a grammar whose query
  /// compiles but captures nothing fails here.
  @Test(arguments: [
    (HighlightLanguage.bash, "if true; then echo hi; fi", "if"),
    (.c, "int main(void) { return 0; }", "return"),
    (.cpp, "class A { public: int b; };", "class"),
    (.cSharp, "public class A { }", "class"),
    (.css, "p { width: 10px; }", "10"),
    (.golang, "package main\nfunc main() {}", "func"),
    (.html, "<div class=\"a\"></div>", "div"),
    (.java, "public class A { }", "class"),
    (.javaScript, "const a = () => <b>{1}</b>;", "const"),
    (.json, "{\"a\": true}", "true"),
    (.kotlin, "fun main() { val a = 1 }", "fun"),
    (.makefile, "all:\n\techo hi\n", "all"),
    (.markdown, "# Title\n\ntext", "Title"),
    (.php, "<?php function f() { return 1; }", "function"),
    (.python, "def f():\n    return 1", "def"),
    (.ruby, "def greet\n  puts 1\nend", "def"),
    (.rust, "fn main() { let x = 1; }", "fn"),
    (.scss, "@mixin m { width: 10px; }", "@mixin"),
    (.sql, "SELECT a FROM b;", "SELECT"),
    (.svelte, "{#each items as item}<li/>{/each}", "each"),
    (.toml, "[a]\nb = true", "true"),
    (.tsx, "const a: number = <b/>;", "const"),
    (.typeScript, "interface A { b: string }", "interface"),
    (.yaml, "a: true", "true"),
    (.zig, "const a = 1;", "const"),
    (.xml, "<svg width=\"1\"/>", "svg"),
    (.gitConfig, "[submodule \"a\"]\n\tpath = a\n", "submodule"),
    (.dockerfile, "FROM alpine\nRUN echo hi\n", "FROM"),
    (.diff, "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n", "new"),
    (.ini, "[core]\nname = x\n", "core"),
    (.gitIgnore, "# build output\n/build\n", "output"),
    (.gitAttributes, "*.png binary\n", "binary"),
    (.hcl, "resource \"aws_s3_bucket\" \"b\" {\n  count = 1\n}\n", "resource"),
    (.fish, "function greet\n  echo hi\nend\n", "function"),
    (.json5, "{a: 1}", "1"),
  ])
  func eachGrammarColoursAWordOfItsLanguage(
    language: HighlightLanguage,
    text: String,
    word: String,
  ) {
    let spans = HighlightProbe.spans(in: text, language: language)
    let range = (text as NSString).range(of: word)

    #expect(
      spans.contains { $0.role != .plain && $0.range.contains(range.location) },
      "\(language) left \(word) plain",
    )
  }

  @Test func aZigNameInLowerCaseIsNoConstant() {
    let text = "const value = compute(other);\nconst MAX_SIZE = 1;"
    let spans = HighlightProbe.spans(in: text, language: .zig)

    #expect(HighlightProbe.role(of: "other", in: text, spans: spans) != .number)
    #expect(HighlightProbe.role(of: "MAX_SIZE", in: text, spans: spans) == .number)
  }

  @Test func aRubyLocalVariableIsNoFunction() {
    let text = "def go\n  total = 1\n  puts total\nend\n"
    let spans = HighlightProbe.spans(in: text, language: .ruby)

    #expect(HighlightProbe.role(of: "total", in: text, spans: spans) != .function)
  }

  @Test func aBareRubyNameNoAssignmentDeclaresIsAMethodCall() {
    let text = "def go\n  helper\nend\n"
    let spans = HighlightProbe.spans(in: text, language: .ruby)

    #expect(HighlightProbe.role(of: "helper", in: text, spans: spans) == .function)
  }

  @Test func aJavaScriptLocalNamedForABuiltInIsNoBuiltIn() {
    let declared = "const console = make();\nconsole.log(1);\n"
    let global = "console.log(1);\n"

    #expect(
      HighlightProbe.role(
        of: "console",
        in: declared,
        spans: HighlightProbe.spans(in: declared, language: .javaScript),
        searching: .backwards,
      ) != .keyword
    )
    #expect(HighlightProbe.role(of: "console", in: global, language: .javaScript) == .keyword)
  }

  @Test func codeInsideAStringInterpolationKeepsItsColours() {
    let script = "let s = `a ${f(1)} b`;"
    let python = "s = f\"{len(x) + 1}\""
    let scriptSpans = HighlightProbe.spans(in: script, language: .javaScript)
    let pythonSpans = HighlightProbe.spans(in: python, language: .python)

    #expect(HighlightProbe.role(of: "f", in: script, spans: scriptSpans) == .function)
    #expect(HighlightProbe.role(of: "1", in: script, spans: scriptSpans) == .number)
    #expect(HighlightProbe.role(of: "len", in: python, spans: pythonSpans) == .function)
  }

  @Test func aKotlinCallKeepsItsColourWhereTheQueryMarksItForAPredicateOnly() {
    let text = "val r = Regex(\"a\")\nval l = \"a\".toRegex()\n"
    let spans = HighlightProbe.spans(in: text, language: .kotlin)

    #expect(HighlightProbe.role(of: "Regex", in: text, spans: spans) == .function)
    #expect(HighlightProbe.role(of: "toRegex", in: text, spans: spans) == .function)
  }

  @Test func aGitmodulesSectionNameIsAKeywordAndItsSubsectionAndURLAreStrings() {
    let text = "[submodule \"vendor/lib\"]\n\tpath = vendor/lib\n\turl = https://x.test/lib.git\n"
    let spans = HighlightProbe.spans(in: text, language: .gitConfig)

    #expect(HighlightProbe.role(of: "submodule", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "vendor/lib", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "https://x.test/lib.git", in: text, spans: spans) == .string)
  }

  @Test func anSVGElementIsATagItsAttributeNameAnAttributeAndItsValueAString() {
    let text = "<?xml version=\"1.0\"?>\n<svg viewBox=\"0 0 8 8\"><path d=\"M0 0\"/></svg>\n"
    let spans = HighlightProbe.spans(in: text, language: .xml)

    #expect(HighlightProbe.role(of: "path", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "viewBox", in: text, spans: spans) == .attribute)
    #expect(HighlightProbe.role(of: "0 0 8 8", in: text, spans: spans) == .string)
  }

  @Test func aTSConfigsCommentsAreCommentsAndATrailingCommaLeavesTheRestColoured() {
    let text = """
      {
        // strict mode
        "compilerOptions": { "strict": true, /* on */ "lib": ["dom",], },
        "include": ["src"],
      }
      """
    let spans = HighlightProbe.spans(in: text, language: .json)

    #expect(HighlightProbe.role(of: "// strict mode", in: text, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "/* on */", in: text, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "true", in: text, spans: spans) == .number)
    #expect(HighlightProbe.role(of: "\"include\"", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "\"src\"", in: text, spans: spans) == .string)
  }

  @Test func anHCLBlockTypeIsATypeACallAFunctionAndAnInterpolationKeepsItsColours() {
    let text = "resource \"a\" \"b\" {\n  name = \"${var.prefix}-x\"\n  size = max(1, 2)\n}\n"
    let spans = HighlightProbe.spans(in: text, language: .hcl)

    #expect(HighlightProbe.role(of: "resource", in: text, spans: spans) == .type)
    #expect(HighlightProbe.role(of: "var", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "-x", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "max", in: text, spans: spans) == .function)
    #expect(HighlightProbe.role(of: "1", in: text, spans: spans) == .number)
  }

  @Test func anUnquotedHCLBlockLabelIsNoType() {
    let text = "service web {\n  port = 80\n}\n"
    let spans = HighlightProbe.spans(in: text, language: .hcl)

    #expect(HighlightProbe.role(of: "service", in: text, spans: spans) == .type)
    #expect(HighlightProbe.role(of: "web", in: text, spans: spans) != .type)
  }

  @Test func anHCLObjectKeyNamedLikeABuiltinIsNoKeywordWhereItsAttributeAccessIs() {
    let text = "tags = { path = \"x\", data = 1 }\nroot = path.module\n"
    let spans = HighlightProbe.spans(in: text, language: .hcl)

    #expect(HighlightProbe.role(of: "path", in: text, spans: spans) != .keyword)
    #expect(HighlightProbe.role(of: "data", in: text, spans: spans) != .keyword)
    #expect(
      HighlightProbe.role(of: "path", in: text, spans: spans, searching: .backwards) == .keyword
    )
  }

  @Test func anHCLBuiltinInsideAnOperationIsAKeyword() {
    let text = "a = var.env == \"prod\" && !local.off\nb = count.index + 1\n"
    let spans = HighlightProbe.spans(in: text, language: .hcl)

    for builtin in ["var", "local", "count"] {
      #expect(HighlightProbe.role(of: builtin, in: text, spans: spans) == .keyword, "\(builtin)")
    }
  }

  @Test func aGitignoreNegationAndWildcardAreKeywordsAndItsPathAString() {
    let text = "# logs\n*.log\n!keep.log\n"
    let spans = HighlightProbe.spans(in: text, language: .gitIgnore)

    #expect(HighlightProbe.role(of: "# logs", in: text, spans: spans) == .comment)
    #expect(HighlightProbe.role(of: "*", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "!", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "keep", in: text, spans: spans) == .string)
  }

  @Test func aFishCommandIsAFunctionAndItsKeywordsAndStringsTakeTheirRoles() {
    let text = "if test -n \"$name\"\n  set -l greeting 'hi'\nend\n"
    let spans = HighlightProbe.spans(in: text, language: .fish)

    #expect(HighlightProbe.role(of: "if", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "set", in: text, spans: spans) == .function)
    #expect(HighlightProbe.role(of: "'hi'", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "end", in: text, spans: spans) == .keyword)
  }

  @Test func anXMLSyntaxErrorLeavesTheTagsAndAttributesAroundItColoured() {
    let text = "<root>\n  <a x=\"1\">one</a>\n  <b y=\"2\">two\n</root>\n"
    let spans = HighlightProbe.spans(in: text, language: .xml)

    #expect(HighlightProbe.role(of: "root", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "x", in: text, spans: spans) == .attribute)
    #expect(HighlightProbe.role(of: "\"1\"", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "y", in: text, spans: spans) == .attribute)
    #expect(HighlightProbe.role(of: "\"2\"", in: text, spans: spans) == .string)
  }

  @Test func aTerraformDirectivesLiteralTextStaysAString() {
    let text =
      "a = <<EOT\n%{ for ip in ips ~}\nserver ${ip}\n%{ endfor ~}\nEOT\nb = \"%{ if on }yes%{ endif }\"\n"
    let spans = HighlightProbe.spans(in: text, language: .hcl)

    #expect(HighlightProbe.role(of: "server", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "yes", in: text, spans: spans) == .string)
    #expect(HighlightProbe.role(of: "for", in: text, spans: spans) == .keyword)
    #expect(HighlightProbe.role(of: "endfor", in: text, spans: spans) == .keyword)
  }

  @Test(arguments: [
    (HighlightLanguage.bash, "echo \"hi $name\"\n", "name"), (.bash, "echo $name\n", "name"),
    (.fish, "echo \"hi $name\"\n", "$name"), (.fish, "echo $name\n", "$name"),
    (.dockerfile, "FROM a\nWORKDIR $APP_HOME\n", "APP_HOME"),
    (.dockerfile, "FROM a\nENV PATH=\"$APP_HOME/bin\"\n", "APP_HOME"),
  ])
  func aShellVariableIsPlainInsideAStringOrOut(
    language: HighlightLanguage,
    text: String,
    variable: String,
  ) {
    let spans = HighlightProbe.spans(in: text, language: language)

    #expect(HighlightProbe.role(of: variable, in: text, spans: spans) == .plain, "\(language)")
  }

  @Test func aContextDiffsChangedLineTakesTheChangedColour() {
    let text = "*** a\n--- b\n***************\n*** 1 ****\n! old\n--- 1 ----\n! new\n"
    let spans = HighlightProbe.spans(in: text, language: .diff)

    #expect(HighlightProbe.role(of: "! old", in: text, spans: spans) == .changed)
    #expect(HighlightProbe.role(of: "! new", in: text, spans: spans) == .changed)
    #expect(HighlightProbe.role(of: "!", in: text, spans: spans) == .changed)
  }

  @Test func aFormatPatchsMessageIsNoRemovedLineWhereItsHunksAre() {
    let text = """
      From 0123456789abcdef0123456789abcdef01234567 Mon Sep 17 00:00:00 2001
      Subject: [PATCH] Fix

      - Fix the parser
      ---
       a.txt | 2 +-

      diff --git a/a.txt b/a.txt
      index 1111111..2222222 100644
      --- a/a.txt
      +++ b/a.txt
      @@ -1 +1 @@
      -old line
      +new line

      """
    let spans = HighlightProbe.spans(in: text, language: .diff)

    #expect(HighlightProbe.role(of: "- Fix the parser", in: text, spans: spans) != .removed)
    #expect(HighlightProbe.role(of: "-old line", in: text, spans: spans) == .removed)
    #expect(HighlightProbe.role(of: "+new line", in: text, spans: spans) == .added)
  }

  @Test func aQuiltPatchsDescriptionIsNoRemovedLineWhereItsHunksAre() {
    let text = """
      Fix the parser

      - handle CRLF
      --- a/a.txt
      +++ b/a.txt
      @@ -1 +1 @@
      -old line
      +new line

      """
    let spans = HighlightProbe.spans(in: text, language: .diff)

    #expect(HighlightProbe.role(of: "- handle CRLF", in: text, spans: spans) != .removed)
    #expect(HighlightProbe.role(of: "-old line", in: text, spans: spans) == .removed)
    #expect(HighlightProbe.role(of: "+new line", in: text, spans: spans) == .added)
  }

  @Test func aPlistDoctypesURLIsAStringAsItsPublicIDIs() {
    let text = """
      <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
      <plist version="1.0"/>

      """
    let spans = HighlightProbe.spans(in: text, language: .xml)

    #expect(
      HighlightProbe.role(of: "-//Apple//DTD PLIST 1.0//EN", in: text, spans: spans) == .string
    )
    #expect(HighlightProbe.role(of: "http://www.apple.com", in: text, spans: spans) == .string)
  }

  @Test func aSvelteFileOfTwoThousandNestedTemplatesHighlightsWithoutOverflowingTheStack() {
    let nested = String(repeating: "`${", count: 2_000) + String(repeating: "}`", count: 2_000)
    let text = "<p>{\(nested)}</p>"

    #expect(!HighlightProbe.spans(in: text, language: .svelte).isEmpty)
  }
}
