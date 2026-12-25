use std::path::Path;

/// What a file's name says its Rendered side is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Markdown,
    Svg,
}

impl PageKind {
    pub fn of(path: &str) -> Option<Self> {
        let extension = Path::new(path).extension()?.to_str()?;
        match extension.to_ascii_lowercase().as_str() {
            "markdown" | "md" => Some(Self::Markdown),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    /// Its body's, which the stylesheet lays the page out by.
    pub(crate) fn class(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Svg => "svg",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PageKind::{self, Markdown, Svg};

    #[test]
    fn markdown_and_svg_files_are_drawn_whatever_the_case_of_their_names() {
        for (path, kind) in [
            ("README.md", Some(Markdown)),
            ("docs/Guide.MARKDOWN", Some(Markdown)),
            ("art/logo.SVG", Some(Svg)),
            ("src/main.rs", None),
            ("docs.md/notes.txt", None),
            ("md", None),
            (".md", None),
            ("docs/.markdown", None),
            ("art/.svg", None),
            (".notes.md", Some(Markdown)),
        ] {
            assert_eq!(PageKind::of(path), kind, "{path}");
        }
    }
}
