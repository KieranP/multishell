import MultishellCore

/// A language a file tab highlights, each a grammar built into the app.
/// The list grows on request, each grammar costing build time and binary size.
public enum HighlightLanguage: Hashable, Sendable, CaseIterable {
  case bash
  case c
  case cpp
  case cSharp
  case css
  case diff
  case dockerfile
  case fish
  case gitAttributes
  case gitConfig
  case gitIgnore
  case golang
  case hcl
  case html
  case ini
  case java
  case javaScript
  case json
  case json5
  case kotlin
  case makefile
  case markdown
  case php
  case python
  case ruby
  case rust
  case scss
  case sql
  case svelte
  case swift
  case toml
  case tsx
  case typeScript
  case xml
  case yaml
  case zig

  private static let byExtension: [String: Self] = [
    "bash": .bash, "c": .c, "cjs": .javaScript, "go": .golang, "h": .c, "js": .javaScript,
    "json": .json, "jsx": .javaScript, "markdown": .markdown, "md": .markdown, "mjs": .javaScript,
    "gemspec": .ruby, "py": .python, "pyi": .python, "rake": .ruby, "rb": .ruby, "rs": .rust,
    "ru": .ruby, "sh": .bash, "swift": .swift, "toml": .toml,
    "ts": .typeScript, "mts": .typeScript, "cts": .typeScript, "tsx": .tsx, "yaml": .yaml,
    "yml": .yaml, "zig": .zig, "zon": .zig, "zsh": .bash,
    "c++": .cpp, "cc": .cpp, "cpp": .cpp, "cxx": .cpp, "h++": .cpp, "hh": .cpp, "hpp": .cpp,
    "hxx": .cpp, "cs": .cSharp, "java": .java, "kt": .kotlin, "kts": .kotlin, "mak": .makefile,
    "mk": .makefile, "php": .php, "phtml": .php, "sql": .sql, "css": .css, "htm": .html,
    "html": .html, "scss": .scss, "svelte": .svelte, "entitlements": .xml, "plist": .xml,
    "storyboard": .xml, "svg": .xml, "xib": .xml, "xml": .xml, "xsd": .xml, "xsl": .xml,
    "xslt": .xml, "diff": .diff, "patch": .diff, "dockerfile": .dockerfile,
    "containerignore": .gitIgnore, "dockerignore": .gitIgnore, "cfg": .ini,
    "ini": .ini, "hcl": .hcl, "tf": .hcl, "tfvars": .hcl,
    "fish": .fish, "jsonc": .json, "code-workspace": .json, "json5": .json5,
  ]

  /// Files whose language their name says rather than an extension.
  private static let byFileName: [String: Self] = [
    ".bash_aliases": .bash, ".bash_login": .bash, ".bash_logout": .bash, ".bash_profile": .bash,
    ".bashrc": .bash, ".envrc": .bash, ".profile": .bash, ".zlogin": .bash, ".zlogout": .bash,
    ".zprofile": .bash, ".zshenv": .bash, ".zshrc": .bash, "APKBUILD": .bash, "PKGBUILD": .bash,
    ".irbrc": .ruby, ".pryrc": .ruby, "Appfile": .ruby, "Berksfile": .ruby,
    "Brewfile": .ruby, "Capfile": .ruby, "Dangerfile": .ruby, "Deliverfile": .ruby,
    "Fastfile": .ruby, "Gemfile": .ruby, "Guardfile": .ruby, "Gymfile": .ruby, "Matchfile": .ruby,
    "Pluginfile": .ruby, "Podfile": .ruby, "Puppetfile": .ruby, "Rakefile": .ruby,
    "Scanfile": .ruby, "Snapfile": .ruby, "Steepfile": .ruby, "Thorfile": .ruby,
    "Vagrantfile": .ruby,
    ".babelrc": .json, ".bowerrc": .json, ".jscsrc": .json, ".jshintrc": .json,
    ".prettierrc": .json, ".swift-format": .json, ".watchmanconfig": .json,
    "Package.resolved": .json, "Pipfile.lock": .json, "composer.lock": .json, "deno.lock": .json,
    "flake.lock": .json,
    ".clang-format": .yaml, ".clang-tidy": .yaml, ".clangd": .yaml, ".gemrc": .yaml,
    ".yamllint": .yaml, "Podfile.lock": .yaml,
    ".gitconfig": .gitConfig, ".gitmodules": .gitConfig, ".gitattributes": .gitAttributes,
    ".containerignore": .gitIgnore, ".dockerignore": .gitIgnore, ".eslintignore": .gitIgnore,
    ".gitignore": .gitIgnore,
    ".npmignore": .gitIgnore, ".prettierignore": .gitIgnore,
    ".rgignore": .gitIgnore, ".stylelintignore": .gitIgnore,
    ".coveragerc": .ini, ".editorconfig": .ini, ".flake8": .ini, ".npmrc": .ini,
    ".pylintrc": .ini, ".pypirc": .ini,
    ".env": .bash, "Containerfile": .dockerfile, "Dockerfile": .dockerfile,
    "containerfile": .dockerfile, "dockerfile": .dockerfile,
    "Cargo.lock": .toml, "Gopkg.lock": .toml, "Pipfile": .toml, "pdm.lock": .toml,
    "poetry.lock": .toml, "uv.lock": .toml,
    "SConscript": .python, "SConstruct": .python, "wscript": .python,
    "BSDmakefile": .makefile, "GNUmakefile": .makefile, "Makefile": .makefile,
    "makefile": .makefile, "Jakefile": .javaScript,
  ]

  /// `Dockerfile.go` is a Dockerfile for Go, so these starts win over an extension but an
  /// ignore file's, `Dockerfile.dockerignore` being that Dockerfile's ignore file.
  private static let dockerfileVariantPrefixes = ["Containerfile.", "Dockerfile."]

  /// By its start, as `env` taken as an extension made `process.env` a terminal link.
  private static let envVariantPrefix = ".env."

  private static let byInterpreter: [String: Self] = [
    "bash": .bash, "node": .javaScript, "php": .php, "python": .python, "python3": .python,
    "ruby": .ruby, "sh": .bash, "swift": .swift, "zsh": .bash, "fish": .fish,
  ]

  /// Names a Markdown fence may give where no extension or interpreter says the same.
  private static let byCodeFenceName: [String: Self] = [
    "c#": .cSharp, "csharp": .cSharp, "golang": .golang, "javascript": .javaScript,
    "kotlin": .kotlin, "make": .makefile, "makefile": .makefile,
    "rust": .rust, "shell": .bash, "typescript": .typeScript, "docker": .dockerfile,
    "gitattributes": .gitAttributes, "gitconfig": .gitConfig, "gitignore": .gitIgnore,
    "terraform": .hcl,
  ]

  /// A fenced code block's language from the first word of its info string, by name,
  /// extension or interpreter in any case, as GitHub reads it.
  public static func language(forCodeFence name: String) -> Self? {
    let folded = name.lowercased()
    return byCodeFenceName[folded] ?? byExtension[folded] ?? byInterpreter[folded]
  }

  /// By extension, though a Dockerfile's start beats any but an ignore file's; then by the
  /// file's name or its start, then by a shebang; anything else is plain text.
  public static func language(forPath path: String, firstLine: String?) -> Self? {
    let name = path.lastSlashSeparatedPart
    let byItsExtension = name.lastIndex(of: ".").flatMap { dot in
      dot == name.startIndex ? nil : byExtension[name[name.index(after: dot)...].lowercased()]
    }
    if byItsExtension != .gitIgnore, dockerfileVariantPrefixes.contains(where: name.hasPrefix) {
      return .dockerfile
    }
    if let byItsExtension { return byItsExtension }
    if let found = byFileName[name] { return found }
    if name.hasPrefix(envVariantPrefix) { return .bash }
    guard let command = firstLine?.removingPrefix("#!") else { return nil }
    let words = command.split(separator: " ")
    // `#!/usr/bin/env python3` names the interpreter after `env`.
    let program = words.first.map { String($0).lastSlashSeparatedPart }
    let interpreter = program == "env" ? words.dropFirst().first.map(String.init) : program
    return interpreter.flatMap { byInterpreter[$0] }
  }
}
