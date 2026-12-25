//! Each language's grammar and query files. TypeScript's extend JavaScript's, C++'s C's and
//! Svelte's HTML's: both are read in that order, the later winning.

use tree_sitter_language::LanguageFn;

use crate::Language;

/// A language's grammar, its highlights queries in the order read, and the locals queries
/// whose definitions answer its highlights' `#is-not? local`.
pub(super) struct Source {
    pub(super) grammar: tree_sitter::Language,
    pub(super) highlights: &'static [&'static str],
    pub(super) locals: &'static [&'static str],
}

/// The query files, copied from each grammar's pinned release or commit but where marked ours.
mod queries {
    macro_rules! query {
        ($path:literal) => {
            include_str!(concat!("../../queries/", $path))
        };
    }

    pub(super) const BASH: &str = query!("bash/highlights.scm");
    pub(super) const C: &str = query!("c/highlights.scm");
    pub(super) const CPP: &str = query!("cpp/highlights.scm");
    pub(super) const C_SHARP: &str = query!("c-sharp/highlights.scm");
    pub(super) const CSS: &str = query!("css/highlights.scm");
    pub(super) const DIFF: &str = query!("diff/highlights.scm");
    pub(super) const DOCKERFILE: &str = query!("dockerfile/highlights.scm");
    pub(super) const FISH: &str = query!("fish/highlights.scm");
    pub(super) const GIT_ATTRIBUTES: &str = query!("gitattributes/highlights.scm");
    pub(super) const GO: &str = query!("go/highlights.scm");
    /// Ours, the repository shipping none; read for Terraform too, whose dialect grammar differs
    /// only in a heredoc's template.
    pub(super) const HCL: &str = query!("hcl/highlights.scm");
    pub(super) const HTML: &str = query!("html/highlights.scm");
    pub(super) const INI: &str = query!("ini/highlights.scm");
    pub(super) const JAVA: &str = query!("java/highlights.scm");
    pub(super) const JAVASCRIPT: &str = query!("javascript/highlights.scm");
    pub(super) const JSX: &str = query!("javascript/highlights-jsx.scm");
    pub(super) const JAVASCRIPT_LOCALS: &str = query!("javascript/locals.scm");
    pub(super) const JSON: &str = query!("json/highlights.scm");
    pub(super) const JSON5: &str = query!("json5/highlights.scm");
    pub(super) const KOTLIN: &str = query!("kotlin/highlights.scm");
    pub(super) const MAKE: &str = query!("make/highlights.scm");
    pub(super) const MARKDOWN: &str = query!("markdown/highlights.scm");
    pub(super) const PHP: &str = query!("php/highlights.scm");
    pub(super) const PYTHON: &str = query!("python/highlights.scm");
    pub(super) const RUBY: &str = query!("ruby/highlights.scm");
    pub(super) const RUBY_LOCALS: &str = query!("ruby/locals.scm");
    pub(super) const RUST: &str = query!("rust/highlights.scm");
    pub(super) const SCSS: &str = query!("scss/highlights.scm");
    pub(super) const SQL: &str = query!("sql/highlights.scm");
    pub(super) const SVELTE: &str = query!("svelte/highlights.scm");
    pub(super) const SWIFT: &str = query!("swift/highlights.scm");
    pub(super) const TOML: &str = query!("toml/highlights.scm");
    /// Read for TSX as well, whose package bundles the same folder.
    pub(super) const TYPESCRIPT: &str = query!("typescript/highlights.scm");
    pub(super) const XML: &str = query!("xml/highlights.scm");
    pub(super) const YAML: &str = query!("yaml/highlights.scm");
    pub(super) const ZIG: &str = query!("zig/highlights.scm");
}

fn grammar(constructor: LanguageFn) -> tree_sitter::Language {
    tree_sitter::Language::new(constructor)
}

pub(super) fn of(language: Language) -> Source {
    use Language::*;
    let (grammar, highlights, locals): (_, &'static [&'static str], &'static [&'static str]) =
        match language {
            Bash => (grammar(tree_sitter_bash::LANGUAGE), &[queries::BASH], &[]),
            C => (grammar(tree_sitter_c::LANGUAGE), &[queries::C], &[]),
            Cpp => (
                grammar(tree_sitter_cpp::LANGUAGE),
                &[queries::C, queries::CPP],
                &[],
            ),
            CSharp => (
                grammar(tree_sitter_c_sharp::LANGUAGE),
                &[queries::C_SHARP],
                &[],
            ),
            Css => (
                grammar(tree_sitter_css_orchard::LANGUAGE),
                &[queries::CSS],
                &[],
            ),
            Diff => (grammar(tree_sitter_diff::LANGUAGE), &[queries::DIFF], &[]),
            Dockerfile => (
                grammar(tree_sitter_containerfile::LANGUAGE),
                &[queries::DOCKERFILE],
                &[],
            ),
            Fish => (tree_sitter_fish::language(), &[queries::FISH], &[]),
            GitAttributes => (
                grammar(tree_sitter_gitattributes::LANGUAGE),
                &[queries::GIT_ATTRIBUTES],
                &[],
            ),
            Go => (grammar(tree_sitter_go::LANGUAGE), &[queries::GO], &[]),
            Hcl => (grammar(tree_sitter_hcl::LANGUAGE), &[queries::HCL], &[]),
            Html => (grammar(tree_sitter_html::LANGUAGE), &[queries::HTML], &[]),
            Ini => (grammar(tree_sitter_ini::LANGUAGE), &[queries::INI], &[]),
            Java => (
                grammar(tree_sitter_java_orchard::LANGUAGE),
                &[queries::JAVA],
                &[],
            ),
            JavaScript => (
                grammar(tree_sitter_javascript::LANGUAGE),
                &[queries::JAVASCRIPT, queries::JSX],
                &[queries::JAVASCRIPT_LOCALS],
            ),
            Json => (grammar(tree_sitter_json::LANGUAGE), &[queries::JSON], &[]),
            Json5 => (
                grammar(tree_sitter_json5_orchard::LANGUAGE),
                &[queries::JSON5],
                &[],
            ),
            Kotlin => (
                grammar(tree_sitter_kotlin::LANGUAGE),
                &[queries::KOTLIN],
                &[],
            ),
            Makefile => (grammar(tree_sitter_make::LANGUAGE), &[queries::MAKE], &[]),
            Markdown => (grammar(tree_sitter_md::LANGUAGE), &[queries::MARKDOWN], &[]),
            Php => (grammar(tree_sitter_php::LANGUAGE_PHP), &[queries::PHP], &[]),
            Python => (
                grammar(tree_sitter_python_orchard::LANGUAGE),
                &[queries::PYTHON],
                &[],
            ),
            Ruby => (
                grammar(tree_sitter_ruby::LANGUAGE),
                &[queries::RUBY],
                &[queries::RUBY_LOCALS],
            ),
            Rust => (
                grammar(tree_sitter_rust_orchard::LANGUAGE),
                &[queries::RUST],
                &[],
            ),
            Scss => (
                grammar(tree_sitter_scss_modern::LANGUAGE),
                &[queries::SCSS],
                &[],
            ),
            Sql => (grammar(tree_sitter_sequel::LANGUAGE), &[queries::SQL], &[]),
            Svelte => (
                grammar(tree_sitter_svelte_ng::LANGUAGE),
                &[queries::HTML, queries::SVELTE],
                &[],
            ),
            Swift => (grammar(tree_sitter_swift::LANGUAGE), &[queries::SWIFT], &[]),
            Toml => (
                grammar(tree_sitter_toml_ng::LANGUAGE),
                &[queries::TOML],
                &[],
            ),
            Tsx => (
                grammar(tree_sitter_typescript::LANGUAGE_TSX),
                &[queries::JAVASCRIPT, queries::JSX, queries::TYPESCRIPT],
                &[queries::JAVASCRIPT_LOCALS],
            ),
            TypeScript => (
                grammar(tree_sitter_typescript::LANGUAGE_TYPESCRIPT),
                &[queries::JAVASCRIPT, queries::TYPESCRIPT],
                &[queries::JAVASCRIPT_LOCALS],
            ),
            Xml => (grammar(tree_sitter_xml::LANGUAGE_XML), &[queries::XML], &[]),
            Yaml => (grammar(tree_sitter_yaml::LANGUAGE), &[queries::YAML], &[]),
            Zig => (grammar(tree_sitter_zig::LANGUAGE), &[queries::ZIG], &[]),
        };
    Source {
        grammar,
        highlights,
        locals,
    }
}
