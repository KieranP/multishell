//! A command's usage text read as the forms it takes and the paragraphs that
//! explain them, so its help lists every form before the details.

use super::text_style::TextStyle;

const FORM_PREFIX: &str = "usage: ";
/// A form's continuation lines up under its words; prose sits at 4.
const CONTINUATION_INDENT: usize = 10;

/// Forms written one after another, sharing the paragraph below them. Each
/// form is its usage line, then the lines continuing it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FormGroup {
    pub(super) forms: Vec<Vec<String>>,
    pub(super) prose: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct CommandHelp {
    pub(super) form_groups: Vec<FormGroup>,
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
                match help.form_groups.last_mut() {
                    Some(group) if group.prose.is_empty() => group.forms.push(form),
                    _ => help.form_groups.push(FormGroup {
                        forms: vec![form],
                        prose: Vec::new(),
                    }),
                }
                continues_form = true;
            } else if line.trim().is_empty() {
                continues_form = false;
            } else if continues_form && indent >= CONTINUATION_INDENT {
                let (_, shifted) = line.split_at(FORM_PREFIX.len());
                if let Some(form) = help
                    .form_groups
                    .last_mut()
                    .and_then(|group| group.forms.last_mut())
                {
                    form.push(shifted.to_owned());
                }
            } else if line.starts_with(' ')
                && help.notes.is_empty()
                && let Some(group) = help.form_groups.last_mut()
            {
                group.prose.push(line.to_owned());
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
        self.forms().flat_map(|form| listed_lines(form)).collect()
    }

    /// As `synopsis`, of one subcommand's forms alone.
    pub(crate) fn synopsis_of(&self, command: &str, subcommand: &str) -> Vec<String> {
        self.forms_of(command, subcommand)
            .flat_map(|form| listed_lines(form))
            .collect()
    }

    /// The words of the subcommand's form with the most of them, saying where its
    /// options go: "PANE_ID, then its options". `None` for an unknown subcommand.
    pub(super) fn words_taken_by(&self, command: &str, subcommand: &str) -> Option<String> {
        let forms: Vec<Vec<&str>> = self
            .forms_of(command, subcommand)
            .map(|form| arguments_in(form).collect())
            .collect();
        let words = forms
            .iter()
            .map(|form| words_in(form))
            .max_by_key(Vec::len)?;
        let words = if words.is_empty() {
            "no words".to_owned()
        } else {
            words.join(" ")
        };
        let has_options = forms.iter().flatten().any(|argument| is_option(argument));
        Some(if has_options {
            words + ", then its options"
        } else {
            words
        })
    }

    /// In the order of their first forms.
    pub(super) fn subcommands(&self, command: &str) -> Vec<&str> {
        let mut subcommands = Vec::new();
        for form in self.forms() {
            let mut words = words_of_form(form).skip(1);
            if words.next() != Some(command) {
                continue;
            }
            for name in words.next().into_iter().flat_map(|names| names.split('|')) {
                if !subcommands.contains(&name) {
                    subcommands.push(name);
                }
            }
        }
        subcommands
    }

    fn forms(&self) -> impl Iterator<Item = &Vec<String>> {
        self.form_groups.iter().flat_map(|group| &group.forms)
    }

    fn forms_of(&self, command: &str, subcommand: &str) -> impl Iterator<Item = &Vec<String>> {
        self.forms().filter(move |form| {
            let mut words = words_of_form(form).skip(1);
            words.next() == Some(command)
                && words
                    .next()
                    .is_some_and(|names| names.split('|').any(|name| name == subcommand))
        })
    }

    /// One group is its own synopsis, so it goes under Usage alone.
    pub(super) fn rendered(&self, title: &str, summary: Option<&str>, style: TextStyle) -> String {
        let heading = style.bold(title) + &summary.map(|it| format!(": {it}")).unwrap_or_default();
        let mut sections = vec![heading];
        let details: Vec<String> = self
            .form_groups
            .iter()
            .map(|group| {
                let forms = group
                    .forms
                    .iter()
                    .flatten()
                    .map(|line| format!("  {}", style.bold(line)));
                let prose = group.prose.iter().map(|line| format!("  {line}"));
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

fn listed_lines(form: &[String]) -> impl Iterator<Item = String> {
    form.iter().map(|line| format!("  {line}"))
}

/// `multishell`, the command, the subcommand and what it takes.
fn words_of_form(form: &[String]) -> impl Iterator<Item = &str> {
    form.iter().flat_map(|line| line.split_whitespace())
}

fn arguments_in(form: &[String]) -> impl Iterator<Item = &str> {
    words_of_form(form).skip(3)
}

/// Up to the first option or `--`; a `[--]` only guards the word after it.
fn words_in<'a>(arguments: &[&'a str]) -> Vec<&'a str> {
    arguments
        .iter()
        .copied()
        .filter(|argument| *argument != "[--]")
        .take_while(|argument| !argument.trim_start_matches('[').starts_with("--"))
        .collect()
}

fn is_option(argument: &str) -> bool {
    argument
        .trim_start_matches('[')
        .strip_prefix("--")
        .is_some_and(|name| name.starts_with(|it: char| it.is_ascii_lowercase()))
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
        assert_eq!(help.form_groups[0].prose, ["    Return once it matches."]);
    }

    #[test]
    fn the_words_a_subcommand_takes_come_from_its_longest_form_and_say_where_options_go() {
        let help = CommandHelp::new(
            "usage: multishell panes type PANE_ID TEXT [--enter]\n\
             usage: multishell panes type PANE_ID [--enter] -- TEXT\n\
             \u{20}   Type it.\n\
             usage: multishell panes paste PANE_ID -- TEXT\n\
             usage: multishell panes open|shut\n\
             usage: multishell panes rename PANE_ID [--] [TITLE]\n\
             usage: multishell panes turn PANE_ID --next | --previous\n",
        );
        let taken = |subcommand| help.words_taken_by("panes", subcommand);

        assert_eq!(
            taken("type").as_deref(),
            Some("PANE_ID TEXT, then its options")
        );
        assert_eq!(taken("paste").as_deref(), Some("PANE_ID"));
        assert_eq!(taken("shut").as_deref(), Some("no words"));
        assert_eq!(taken("rename").as_deref(), Some("PANE_ID [TITLE]"));
        assert_eq!(taken("turn").as_deref(), Some("PANE_ID, then its options"));
        assert_eq!(taken("open|shut"), None);
        assert_eq!(help.words_taken_by("tabs", "type"), None);
        assert_eq!(help.synopsis_of("panes", "type").len(), 2);
    }

    #[test]
    fn a_commands_subcommands_are_each_named_once_in_the_order_of_their_forms() {
        let help = CommandHelp::new(
            "usage: multishell panes type PANE_ID TEXT\n\
             usage: multishell panes open|shut\n\
             usage: multishell panes type PANE_ID -- TEXT\n\
             usage: multishell tabs list\n",
        );

        assert_eq!(help.subcommands("panes"), ["type", "open", "shut"]);
        assert!(help.subcommands("files").is_empty());
    }
}
