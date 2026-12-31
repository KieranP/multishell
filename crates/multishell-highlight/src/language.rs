use std::ffi::OsStr;
use std::path::Path;

use strum::VariantArray;

/// A language a file tab highlights, each a grammar built into the app. The list grows on
/// request, each grammar costing build time and binary size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub enum Language {
    Bash,
    C,
    Cpp,
    CSharp,
    Css,
    Diff,
    Dockerfile,
    Fish,
    GitAttributes,
    Go,
    Hcl,
    Html,
    Ini,
    Java,
    JavaScript,
    Json,
    Json5,
    Kotlin,
    Makefile,
    Markdown,
    Php,
    Python,
    Ruby,
    Rust,
    Scss,
    Sql,
    Svelte,
    Swift,
    Toml,
    Tsx,
    TypeScript,
    Xml,
    Yaml,
    Zig,
}

/// `Dockerfile.go` is a Dockerfile for Go, so these starts win over an extension but an ignore
/// file's, `Dockerfile.dockerignore` being that Dockerfile's ignore file.
const DOCKERFILE_VARIANT_PREFIXES: [&str; 2] = ["Containerfile.", "Dockerfile."];

const IGNORE_FILE_EXTENSIONS: [&str; 2] = ["containerignore", "dockerignore"];

/// Matched by its start, as `env` taken as an extension made `process.env` a terminal link.
const ENV_VARIANT_PREFIX: &str = ".env.";

impl Language {
    pub(crate) const ALL: &[Self] = Self::VARIANTS;

    /// By extension, though a Dockerfile's start beats any but an ignore file's; then by the
    /// file's name or its start, then by a shebang; anything else is plain text.
    pub fn for_path(path: &str, first_line: Option<&str>) -> Option<Self> {
        let path = Path::new(path);
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
        let extension = path
            .extension()
            .and_then(OsStr::to_str)
            .map(str::to_lowercase);
        let is_ignore_file = extension
            .as_deref()
            .is_some_and(|extension| IGNORE_FILE_EXTENSIONS.contains(&extension));
        let by_extension = extension.as_deref().and_then(by_extension);
        if !is_ignore_file
            && DOCKERFILE_VARIANT_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            return Some(Self::Dockerfile);
        }
        by_extension
            .or_else(|| by_file_name(name))
            .or_else(|| name.starts_with(ENV_VARIANT_PREFIX).then_some(Self::Bash))
            .or_else(|| first_line.and_then(by_shebang))
    }

    /// A fenced code block's language from the first word of its info string, by name,
    /// extension or interpreter in any case, as GitHub reads it.
    pub(crate) fn for_code_fence(name: &str) -> Option<Self> {
        let folded = name.to_lowercase();
        by_code_fence_name(&folded)
            .or_else(|| by_extension(&folded))
            .or_else(|| by_interpreter(&folded))
    }
}

/// `#!/usr/bin/env -S python3 -u` names the interpreter after `env`, its options and variables.
fn by_shebang(first_line: &str) -> Option<Language> {
    let command = first_line.strip_prefix("#!")?;
    let mut words = command.split(' ').filter(|word| !word.is_empty());
    let program = Path::new(words.next()?).file_name()?.to_str()?;
    let interpreter = if program == "env" {
        words.find(|word| !word.starts_with('-') && !word.contains('='))?
    } else {
        program
    };
    by_interpreter(interpreter)
}

fn by_extension(extension: &str) -> Option<Language> {
    use Language::*;
    Some(match extension {
        "bash" | "sh" | "zsh" => Bash,
        "c" | "h" => C,
        "c++" | "cc" | "cpp" | "cxx" | "h++" | "hh" | "hpp" | "hxx" => Cpp,
        "cs" => CSharp,
        "css" => Css,
        "diff" | "patch" => Diff,
        "dockerfile" => Dockerfile,
        "fish" => Fish,
        "go" => Go,
        "hcl" | "tf" | "tfvars" => Hcl,
        "htm" | "html" => Html,
        "cfg" | "ini" => Ini,
        "java" => Java,
        "cjs" | "js" | "jsx" | "mjs" => JavaScript,
        "json" | "jsonc" | "code-workspace" => Json,
        "json5" => Json5,
        "kt" | "kts" => Kotlin,
        "mak" | "mk" => Makefile,
        "markdown" | "md" => Markdown,
        "php" | "phtml" => Php,
        "py" | "pyi" => Python,
        "gemspec" | "rake" | "rb" | "ru" => Ruby,
        "rs" => Rust,
        "scss" => Scss,
        "sql" => Sql,
        "svelte" => Svelte,
        "swift" => Swift,
        "toml" => Toml,
        "tsx" => Tsx,
        "ts" | "mts" | "cts" => TypeScript,
        "entitlements" | "plist" | "storyboard" | "svg" | "xib" | "xml" | "xsd" | "xsl"
        | "xslt" => Xml,
        "yaml" | "yml" => Yaml,
        "zig" | "zon" => Zig,
        _ => return None,
    })
}

/// Files whose language their name says rather than an extension, in the name's own case.
fn by_file_name(name: &str) -> Option<Language> {
    use Language::*;
    Some(match name {
        ".bash_aliases" | ".bash_login" | ".bash_logout" | ".bash_profile" | ".bashrc"
        | ".envrc" | ".profile" | ".zlogin" | ".zlogout" | ".zprofile" | ".zshenv" | ".zshrc"
        | "APKBUILD" | "PKGBUILD" | ".env" => Bash,
        ".irbrc" | ".pryrc" | "Appfile" | "Berksfile" | "Brewfile" | "Capfile" | "Dangerfile"
        | "Deliverfile" | "Fastfile" | "Gemfile" | "Guardfile" | "Gymfile" | "Matchfile"
        | "Pluginfile" | "Podfile" | "Puppetfile" | "Rakefile" | "Scanfile" | "Snapfile"
        | "Steepfile" | "Thorfile" | "Vagrantfile" => Ruby,
        ".babelrc" | ".bowerrc" | ".jscsrc" | ".jshintrc" | ".prettierrc" | ".swift-format"
        | ".watchmanconfig" | "Package.resolved" | "Pipfile.lock" | "composer.lock"
        | "deno.lock" | "flake.lock" => Json,
        ".clang-format" | ".clang-tidy" | ".clangd" | ".gemrc" | ".yamllint" | "Podfile.lock" => {
            Yaml
        }
        ".gitattributes" => GitAttributes,
        ".coveragerc" | ".editorconfig" | ".flake8" | ".npmrc" | ".pylintrc" | ".pypirc" => Ini,
        "Containerfile" | "Dockerfile" | "containerfile" | "dockerfile" => Dockerfile,
        "Cargo.lock" | "Gopkg.lock" | "Pipfile" | "pdm.lock" | "poetry.lock" | "uv.lock" => Toml,
        "SConscript" | "SConstruct" | "wscript" => Python,
        "BSDmakefile" | "GNUmakefile" | "Makefile" | "makefile" => Makefile,
        "Jakefile" => JavaScript,
        _ => return None,
    })
}

fn by_interpreter(interpreter: &str) -> Option<Language> {
    use Language::*;
    Some(match interpreter {
        "bash" | "sh" | "zsh" => Bash,
        "node" => JavaScript,
        "php" => Php,
        "ruby" => Ruby,
        "swift" => Swift,
        "fish" => Fish,
        _ if is_python(interpreter) => Python,
        _ => return None,
    })
}

/// With or without its version, as in `python3.12`.
fn is_python(interpreter: &str) -> bool {
    interpreter.strip_prefix("python").is_some_and(|version| {
        version
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
    })
}

/// Names a Markdown fence may give where no extension or interpreter says the same; folded, so
/// `makefile` here does not make `.bashrc` or `brewfile` fence names by accident.
fn by_code_fence_name(name: &str) -> Option<Language> {
    use Language::*;
    Some(match name {
        "c#" | "csharp" => CSharp,
        "golang" => Go,
        "javascript" => JavaScript,
        "kotlin" => Kotlin,
        "make" | "makefile" => Makefile,
        "rust" => Rust,
        "shell" => Bash,
        "typescript" => TypeScript,
        "docker" => Dockerfile,
        "gitattributes" => GitAttributes,
        "terraform" => Hcl,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::Language::{self, *};

    fn picked(path: &str) -> Option<Language> {
        Language::for_path(path, None)
    }

    #[test]
    fn a_language_is_picked_by_extension_then_name_then_shebang() {
        assert_eq!(picked("Sources/App/main.swift"), Some(Swift));
        assert_eq!(picked("Package.swift"), Some(Swift));
        assert_eq!(
            Language::for_path("scripts/run", Some("#!/usr/bin/env swift")),
            Some(Swift)
        );
        assert_eq!(picked("Rakefile"), Some(Ruby));
        for json in [
            ".prettierrc",
            "web/.prettierrc",
            ".swift-format",
            "Package.resolved",
        ] {
            assert_eq!(picked(json), Some(Json), "{json}");
        }
        assert_eq!(picked("lib/Gemfile"), Some(Ruby));
        assert_eq!(
            Language::for_path("bin/x", Some("#!/usr/bin/env ruby")),
            Some(Ruby)
        );
        assert_eq!(
            Language::for_path("cli.ts", Some("#!/usr/bin/env node")),
            Some(TypeScript)
        );
        assert_eq!(
            Language::for_path("Rakefile", Some("#!/bin/sh")),
            Some(Ruby)
        );
        assert_eq!(Language::for_path("README", Some("hello")), None);
        assert_eq!(picked(".swift"), None);
    }

    #[test]
    fn a_file_is_picked_by_its_extension_or_name() {
        let cases = [
            ("App.cs", CSharp),
            ("main.cpp", Cpp),
            ("vec.hpp", Cpp),
            ("x.cc", Cpp),
            ("index.php", Php),
            ("Main.java", Java),
            ("App.kt", Kotlin),
            ("build.gradle.kts", Kotlin),
            ("Makefile", Makefile),
            ("GNUmakefile", Makefile),
            ("rules.mk", Makefile),
            ("schema.sql", Sql),
            ("lib.h", C),
            ("App.svelte", Svelte),
            ("index.html", Html),
            ("page.htm", Html),
            ("site.css", Css),
            ("_theme.scss", Scss),
            ("logo.svg", Xml),
            ("feed.xml", Xml),
            ("Info.plist", Xml),
            ("Main.storyboard", Xml),
            ("View.xib", Xml),
            ("App.entitlements", Xml),
            ("Dockerfile", Dockerfile),
            ("Containerfile", Dockerfile),
            ("api/Dockerfile.dev", Dockerfile),
            ("Dockerfile.go", Dockerfile),
            ("Containerfile.py", Dockerfile),
            ("dockerfile", Dockerfile),
            ("containerfile", Dockerfile),
            ("dockerfile.go", Go),
            ("app.dockerfile", Dockerfile),
            ("fix.diff", Diff),
            ("0001-fix.patch", Diff),
            ("setup.cfg", Ini),
            ("tox.ini", Ini),
            (".editorconfig", Ini),
            (".npmrc", Ini),
            (".gitattributes", GitAttributes),
            ("main.tf", Hcl),
            ("prod.tfvars", Hcl),
            ("job.hcl", Hcl),
            ("tsconfig.json", Json),
            ("config.fish", Fish),
            ("settings.jsonc", Json),
            ("app.code-workspace", Json),
            ("config.json5", Json5),
        ];
        for (path, language) in cases {
            assert_eq!(picked(path), Some(language), "{path}");
        }
    }

    #[test]
    fn a_file_of_a_known_format_is_picked_by_its_whole_name() {
        let cases = [
            (".bash_aliases", Bash),
            (".bash_logout", Bash),
            (".zshenv", Bash),
            (".zlogin", Bash),
            (".envrc", Bash),
            ("PKGBUILD", Bash),
            ("Berksfile", Ruby),
            ("Capfile", Ruby),
            ("Dangerfile", Ruby),
            ("Appfile", Ruby),
            ("Matchfile", Ruby),
            ("Puppetfile", Ruby),
            ("Thorfile", Ruby),
            (".irbrc", Ruby),
            (".pryrc", Ruby),
            (".babelrc", Json),
            (".jshintrc", Json),
            (".watchmanconfig", Json),
            ("composer.lock", Json),
            ("flake.lock", Json),
            ("Pipfile.lock", Json),
            (".clang-format", Yaml),
            (".clang-tidy", Yaml),
            (".clangd", Yaml),
            (".gemrc", Yaml),
            ("Podfile.lock", Yaml),
            ("poetry.lock", Toml),
            ("uv.lock", Toml),
            ("SConstruct", Python),
            ("SConscript", Python),
            ("BSDmakefile", Makefile),
            ("ios/fastlane/Appfile", Ruby),
        ];
        for (path, language) in cases {
            assert_eq!(picked(path), Some(language), "{path}");
        }
    }

    #[test]
    fn an_env_file_is_read_as_bash() {
        for path in [".env", ".env.local", "web/.env.example"] {
            assert_eq!(picked(path), Some(Bash), "{path}");
        }
    }

    #[test]
    fn a_name_that_only_starts_like_a_known_one_is_plain() {
        for path in [
            ".environment",
            "Dockerfiles",
            ".gitignored",
            "dockerfile.dev",
        ] {
            assert_eq!(picked(path), None, "{path}");
        }
    }

    #[test]
    fn an_ignore_file_named_for_a_dockerfile_is_plain_not_a_dockerfile() {
        for path in [
            "Dockerfile.dockerignore",
            "Dockerfile.dev.dockerignore",
            "Containerfile.containerignore",
        ] {
            assert_eq!(picked(path), None, "{path}");
        }
    }

    #[test]
    fn a_git_config_or_ignore_file_is_plain_having_no_grammar_here() {
        for path in [
            ".gitconfig",
            ".gitmodules",
            ".gitignore",
            "web/.dockerignore",
        ] {
            assert_eq!(picked(path), None, "{path}");
        }
        assert_eq!(Language::for_code_fence("gitconfig"), None);
        assert_eq!(Language::for_code_fence("gitignore"), None);
    }

    #[test]
    fn a_php_script_is_picked_by_its_shebang() {
        assert_eq!(
            Language::for_path("bin/run", Some("#!/usr/bin/env php")),
            Some(Php)
        );
    }

    #[test]
    fn a_fish_script_is_picked_by_its_shebang() {
        assert_eq!(
            Language::for_path("bin/run", Some("#!/usr/bin/env fish")),
            Some(Fish)
        );
    }

    #[test]
    fn a_shebangs_interpreter_is_found_past_envs_options_and_variables() {
        for (first_line, language) in [
            ("#!/usr/bin/env -S bash -e", Bash),
            ("#!/usr/bin/env -i NODE_ENV=test node", JavaScript),
        ] {
            assert_eq!(
                Language::for_path("bin/run", Some(first_line)),
                Some(language),
                "{first_line}"
            );
        }
        assert_eq!(
            Language::for_path("bin/run", Some("#!/usr/bin/env -S")),
            None
        );
    }

    #[test]
    fn a_shebang_may_name_a_version_of_python() {
        for interpreter in ["python", "python2", "python3.12"] {
            let first_line = format!("#!/usr/bin/env {interpreter}");
            assert_eq!(
                Language::for_path("bin/run", Some(&first_line)),
                Some(Python),
                "{interpreter}"
            );
        }
        assert_eq!(
            Language::for_path("bin/run", Some("#!/usr/bin/pythonista")),
            None
        );
    }

    #[test]
    fn a_code_fence_is_picked_by_name_extension_or_interpreter_in_any_case() {
        let cases = [
            ("swift", Swift),
            ("JavaScript", JavaScript),
            ("JS", JavaScript),
            ("shell", Bash),
            ("zsh", Bash),
            ("C#", CSharp),
            ("jsonc", Json),
            ("Makefile", Makefile),
            ("python3", Python),
            ("node", JavaScript),
            ("docker", Dockerfile),
            ("Dockerfile", Dockerfile),
            ("diff", Diff),
            ("patch", Diff),
            ("ini", Ini),
            ("terraform", Hcl),
            ("hcl", Hcl),
            ("gitattributes", GitAttributes),
            ("xml", Xml),
            ("svg", Xml),
            ("fish", Fish),
            ("json5", Json5),
        ];
        for (name, language) in cases {
            assert_eq!(Language::for_code_fence(name), Some(language), "{name}");
        }
    }

    #[test]
    fn a_code_fence_naming_no_grammar_here_is_plain() {
        assert_eq!(Language::for_code_fence("text"), None);
        assert_eq!(Language::for_code_fence(""), None);
    }
}
