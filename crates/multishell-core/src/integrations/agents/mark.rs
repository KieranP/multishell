/// The glyph drawn where an agent is at a prompt: art for the projects the
/// app has it for, letters for the rest. See docs/design/agents/board-and-pane-rows.md.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AgentMark {
    Claude,
    Codex,
    Copilot,
    Gemini,
    OpenCode,
    Monogram(String),
}

impl AgentMark {
    /// One letter from each of the first two words, or the first two of one
    /// word. Non-letters are passed over, so `claude-3` reads as `Cl`.
    pub fn monogram_of(name: &str) -> Self {
        Self::Monogram(letters(name))
    }
}

fn letters(name: &str) -> String {
    let mut words = name
        .split(|it: char| !it.is_alphabetic())
        .filter(|it| !it.is_empty());
    let Some(first) = words.next() else {
        return "?".to_owned();
    };
    let mut first_letters = first.chars();
    let initial = first_letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase);
    let second = match words.next() {
        Some(second) => second.chars().next(),
        None => first_letters.next(),
    };
    initial
        .chain(second.into_iter().flat_map(char::to_lowercase))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_take_one_from_each_of_the_first_two_words() {
        let letters = |name| match AgentMark::monogram_of(name) {
            AgentMark::Monogram(letters) => letters,
            other => panic!("{other:?}"),
        };
        assert_eq!(letters("Claude Code"), "Cc");
        assert_eq!(letters("opencode"), "Op");
        assert_eq!(letters("some-agent"), "Sa");
        assert_eq!(letters("claude-3"), "Cl");
        assert_eq!(letters("x"), "X");
        assert_eq!(letters("42"), "?");
        assert_eq!(letters(""), "?");
    }
}
