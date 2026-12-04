import Testing

@testable import MultishellAppCore

@Suite
struct HighlightLanguageTests {
  @Test func aLanguageIsPickedByExtensionThenNameThenShebang() {
    #expect(
      HighlightLanguage.language(forPath: "Sources/App/main.swift", firstLine: nil) == .swift
    )
    #expect(HighlightLanguage.language(forPath: "Package.swift", firstLine: nil) == .swift)
    #expect(
      HighlightLanguage.language(forPath: "scripts/run", firstLine: "#!/usr/bin/env swift")
        == .swift
    )
    #expect(HighlightLanguage.language(forPath: "Rakefile", firstLine: nil) == .ruby)
    for json in [".prettierrc", "web/.prettierrc", ".swift-format", "Package.resolved"] {
      #expect(HighlightLanguage.language(forPath: json, firstLine: nil) == .json, "\(json)")
    }
    #expect(HighlightLanguage.language(forPath: "lib/Gemfile", firstLine: nil) == .ruby)
    #expect(
      HighlightLanguage.language(forPath: "bin/x", firstLine: "#!/usr/bin/env ruby") == .ruby
    )
    #expect(HighlightLanguage.language(forPath: "README", firstLine: "hello") == nil)
    #expect(
      HighlightLanguage.language(forPath: ".swift", firstLine: nil) == nil,
      "a dot file, not an extension",
    )
  }

  @Test(arguments: [
    ("App.cs", HighlightLanguage.cSharp), ("main.cpp", .cpp), ("vec.hpp", .cpp), ("x.cc", .cpp),
    ("index.php", .php), ("Main.java", .java), ("App.kt", .kotlin), ("build.gradle.kts", .kotlin),
    ("Makefile", .makefile), ("GNUmakefile", .makefile), ("rules.mk", .makefile),
    ("schema.sql", .sql), ("lib.h", .c), ("App.svelte", .svelte), ("index.html", .html),
    ("page.htm", .html), ("site.css", .css), ("_theme.scss", .scss), ("logo.svg", .xml),
    ("feed.xml", .xml), ("Info.plist", .xml), ("Main.storyboard", .xml), ("View.xib", .xml),
    ("App.entitlements", .xml), (".gitmodules", .gitConfig), (".gitconfig", .gitConfig),
    ("Dockerfile", .dockerfile), ("Containerfile", .dockerfile),
    ("api/Dockerfile.dev", .dockerfile),
    ("Dockerfile.dockerignore", .gitIgnore), ("Dockerfile.go", .dockerfile),
    ("Containerfile.py", .dockerfile), ("Dockerfile.dev.dockerignore", .gitIgnore),
    (".containerignore", .gitIgnore), ("Containerfile.containerignore", .gitIgnore),
    ("dockerfile", .dockerfile), ("containerfile", .dockerfile), ("dockerfile.go", .golang),
    ("app.dockerfile", .dockerfile), ("fix.diff", .diff), ("0001-fix.patch", .diff),
    ("setup.cfg", .ini), ("tox.ini", .ini), (".editorconfig", .ini), (".npmrc", .ini),
    (".gitignore", .gitIgnore), ("web/.dockerignore", .gitIgnore),
    (".gitattributes", .gitAttributes),
    ("main.tf", .hcl), ("prod.tfvars", .hcl), ("job.hcl", .hcl), ("tsconfig.json", .json),
    ("config.fish", .fish), ("settings.jsonc", .json), ("app.code-workspace", .json),
    ("config.json5", .json5),
  ])
  func eachAddedLanguageIsPickedByItsExtensionOrName(path: String, language: HighlightLanguage) {
    #expect(HighlightLanguage.language(forPath: path, firstLine: nil) == language)
  }

  @Test(arguments: [
    (".bash_aliases", HighlightLanguage.bash), (".bash_logout", .bash), (".zshenv", .bash),
    (".zlogin", .bash), (".envrc", .bash), ("PKGBUILD", .bash), ("Berksfile", .ruby),
    ("Capfile", .ruby), ("Dangerfile", .ruby), ("Appfile", .ruby), ("Matchfile", .ruby),
    ("Puppetfile", .ruby), ("Thorfile", .ruby), (".irbrc", .ruby), (".pryrc", .ruby),
    (".babelrc", .json), (".jshintrc", .json), (".watchmanconfig", .json),
    ("composer.lock", .json), ("flake.lock", .json), ("Pipfile.lock", .json),
    (".clang-format", .yaml), (".clang-tidy", .yaml), (".clangd", .yaml), (".gemrc", .yaml),
    ("Podfile.lock", .yaml), ("poetry.lock", .toml), ("uv.lock", .toml),
    ("SConstruct", .python), ("SConscript", .python), ("BSDmakefile", .makefile),
    ("ios/fastlane/Appfile", .ruby),
  ])
  func aFileOfAKnownFormatIsPickedByItsWholeName(
    path: String,
    language: HighlightLanguage,
  ) {
    #expect(HighlightLanguage.language(forPath: path, firstLine: nil) == language)
  }

  @Test(arguments: [".env", ".env.local", "web/.env.example"])
  func anEnvFileIsReadAsBash(path: String) {
    #expect(HighlightLanguage.language(forPath: path, firstLine: nil) == .bash)
  }

  @Test(arguments: [".environment", "Dockerfiles", ".gitignored", "dockerfile.dev"])
  func aNameThatOnlyStartsLikeAKnownOneIsPlain(path: String) {
    #expect(HighlightLanguage.language(forPath: path, firstLine: nil) == nil)
  }

  @Test func aPHPScriptIsPickedByItsShebang() {
    #expect(
      HighlightLanguage.language(forPath: "bin/run", firstLine: "#!/usr/bin/env php") == .php
    )
  }

  @Test func aFishScriptIsPickedByItsShebang() {
    #expect(
      HighlightLanguage.language(forPath: "bin/run", firstLine: "#!/usr/bin/env fish") == .fish
    )
  }

  @Test(arguments: [
    ("swift", HighlightLanguage.swift), ("JavaScript", .javaScript), ("JS", .javaScript),
    ("shell", .bash), ("zsh", .bash), ("C#", .cSharp), ("jsonc", .json), ("Makefile", .makefile),
    ("python3", .python), ("node", .javaScript), ("docker", .dockerfile),
    ("Dockerfile", .dockerfile),
    ("diff", .diff), ("patch", .diff), ("ini", .ini), ("terraform", .hcl), ("hcl", .hcl),
    ("gitignore", .gitIgnore), ("gitattributes", .gitAttributes), ("gitconfig", .gitConfig),
    ("xml", .xml), ("svg", .xml), ("fish", .fish), ("json5", .json5),
  ])
  func aCodeFenceIsPickedByNameExtensionOrInterpreterInAnyCase(
    name: String,
    language: HighlightLanguage,
  ) {
    #expect(HighlightLanguage.language(forCodeFence: name) == language)
  }

  @Test func aCodeFenceNamingNoGrammarHereIsPlain() {
    #expect(HighlightLanguage.language(forCodeFence: "text") == nil)
    #expect(HighlightLanguage.language(forCodeFence: "") == nil)
  }
}
