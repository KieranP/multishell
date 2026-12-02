import Testing

@testable import MultishellAppCore

struct RenderedFileKindTests {
  @Test func markdownAndSVGAreKnownByExtensionInAnyCase() {
    #expect(RenderedFileKind(path: "README.md") == .markdown)
    #expect(RenderedFileKind(path: "docs/Guide.MARKDOWN") == .markdown)
    #expect(RenderedFileKind(path: "art/logo.Svg") == .svg)
    #expect(RenderedFileKind(path: "notes.txt") == nil)
    #expect(RenderedFileKind(path: "docs/.md") == nil, "a dot file has no extension")
    #expect(RenderedFileKind(path: "md") == nil)
  }
}
