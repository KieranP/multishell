//! A command's usage text read as the forms it takes and the paragraphs that
//! explain them, so its help lists every form before the details.

use super::text_style::TextStyle;

const FORM_PREFIX: &str = "usage: ";
/// A form's continuation lines up under its words; prose sits at 4.
const CONTINUATION_INDENT: usize = 10;

/// Forms written one after another, sharing the paragraph below them. Each
/// form is its usage line, then the lines continuing it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) forms: Vec<Vec<String>>,
    pub(crate) prose: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct CommandHelp {
    pub(crate) blocks: Vec<Block>,
    /// Lines at the margin after the forms, which no one form owns.
    notes: Vec<String>,
}

impl CommandHelp {
    pub(crate) fn new(text: &str) -> CommandHelp {
        let mut help = CommandHelp::default();
        let mut continues_form = false;
        for line in text.split('\n') {
            let indent = line.len() - line.trim_start_matches(' ').len();
            if let Some(form) = line.strip_prefix(FORM_PREFIX) {
                let form = vec![form.to_owned()];
                match help.blocks.last_mut() {
                    Some(block) if block.prose.is_empty() => block.forms.push(form),
                    _ => help.blocks.push(Block {
                        forms: vec![form],
                        prose: Vec::new(),
                    }),
                }
                continues_form = true;
            } else if line.trim().is_empty() {
                continues_form = false;
            } else if continues_form && indent >= CONTINUATION_INDENT {
                let shifted = line[FORM_PREFIX.len()..].to_owned();
                if let Some(form) = help
                    .blocks
                    .last_mut()
                    .and_then(|block| block.forms.last_mut())
                {
                    form.push(shifted);
                }
            } else if line.starts_with(' ')
                && help.notes.is_empty()
                && let Some(block) = help.blocks.last_mut()
            {
                block.prose.push(line.to_owned());
                continues_form = false;
            } else {
                help.notes.push(line.to_owned());
                continues_form = false;
            }
        }
        help
    }

    /// Every form, each line indented as a list's.
    pub(crate) fn synopsis(&self) -> Vec<String> {
        self.blocks
            .iter()
            .flat_map(|block| &block.forms)
            .flatten()
            .map(|line| format!("  {line}"))
            .collect()
    }

    /// One block is its own synopsis, so it goes under Usage alone.
    pub(crate) fn rendered(&self, title: &str, summary: Option<&str>, style: TextStyle) -> String {
        let heading = style.bold(title) + &summary.map(|it| format!(": {it}")).unwrap_or_default();
        let mut sections = vec![heading];
        let details: Vec<String> = self
            .blocks
            .iter()
            .map(|block| {
                let forms = block
                    .forms
                    .iter()
                    .flatten()
                    .map(|line| format!("  {}", style.bold(line)));
                let prose = block.prose.iter().map(|line| format!("  {line}"));
                forms.chain(prose).collect::<Vec<_>>().join("\n")
            })
            .collect();
        match details.as_slice() {
            [] => {}
            [only] => sections.push(format!("{}\n{only}", style.bold("Usage"))),
            _ => {
                let mut usage = vec![style.bold("Usage")];
                usage.extend(self.synopsis());
                sections.push(usage.join("\n"));
                sections.push(format!(
                    "{}\n{}",
                    style.bold("Details"),
                    details.join("\n\n")
                ));
            }
        }
        if !self.notes.is_empty() {
            sections.push(self.notes.join("\n"));
        }
        sections.join("\n\n") + "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forms_continuation_keeps_its_place_under_the_forms_words_in_the_synopsis() {
        let under_pane_id = " ".repeat("usage: multishell panes wait ".len());
        let help = CommandHelp::new(&format!(
            "usage: multishell panes wait PANE_ID\n{under_pane_id}[--timeout SECONDS]\n    Return once it matches.\n"
        ));

        assert_eq!(
            help.synopsis(),
            [
                "  multishell panes wait PANE_ID".to_owned(),
                " ".repeat("  multishell panes wait ".len()) + "[--timeout SECONDS]",
            ]
        );
        assert_eq!(help.blocks[0].prose, ["    Return once it matches."]);
    }
}
