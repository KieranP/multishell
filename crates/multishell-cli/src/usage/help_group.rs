//! A heading and the entries under it, their summaries lined up in a column
//! as wide as the longest name with a summary needs.

use super::text_style::TextStyle;

/// One line of a help list: a command, and what it is for.
pub(crate) struct HelpEntry {
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
}

pub(crate) struct HelpGroup {
    pub(crate) title: &'static str,
    pub(crate) entries: &'static [HelpEntry],
}

impl HelpGroup {
    pub(crate) fn rendered(&self, style: TextStyle) -> String {
        let column = self
            .entries
            .iter()
            .filter(|entry| !entry.summary.is_empty())
            .map(|entry| entry.name.chars().count())
            .max()
            .unwrap_or(0)
            + 2;
        let mut lines = vec![style.bold(self.title)];
        for entry in self.entries {
            let name = style.bold(entry.name);
            if entry.summary.is_empty() {
                lines.push(format!("  {name}"));
            } else {
                let padding = " ".repeat(column - entry.name.chars().count());
                lines.push(format!("  {name}{padding}{}", entry.summary));
            }
        }
        lines.join("\n")
    }
}
