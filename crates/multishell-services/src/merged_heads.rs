//! What git said of each merged pull request whose head is no longer its
//! branch's tip, so a scan asks only where one moved.

use std::collections::{HashMap, HashSet};

use multishell_git::ChangesPastHead;

#[derive(Default)]
pub(super) struct MergedHeads {
    answers: HashMap<ChangesPastHead, bool>,
    /// Failed with no answer before, as for a head a fetch has yet to bring.
    unanswerable: HashSet<ChangesPastHead>,
    asking: HashSet<ChangesPastHead>,
}

impl MergedHeads {
    pub(super) fn is_outgrown(&self, asked: &ChangesPastHead) -> bool {
        self.answers.get(asked) == Some(&true)
    }

    /// Which of `shown` to ask git about now, dropping what is known of any
    /// other; `asks_again` takes the answered too, as remote branches move.
    pub(super) fn take_questions(
        &mut self,
        shown: &HashSet<ChangesPastHead>,
        asks_again: bool,
    ) -> Vec<ChangesPastHead> {
        self.answers.retain(|it, _| shown.contains(it));
        self.unanswerable.retain(|it| shown.contains(it));
        let is_settled =
            |it: &ChangesPastHead| self.answers.contains_key(it) || self.unanswerable.contains(it);
        let questions: Vec<ChangesPastHead> = shown
            .iter()
            .filter(|it| !self.asking.contains(*it) && (asks_again || !is_settled(it)))
            .cloned()
            .collect();
        self.asking.extend(questions.iter().cloned());
        questions
    }

    /// Whether it changed anything; a failed second ask keeps the first's answer.
    pub(super) fn take_answer(&mut self, asked: ChangesPastHead, answer: Option<bool>) -> bool {
        self.asking.remove(&asked);
        let Some(answer) = answer else {
            if !self.answers.contains_key(&asked) {
                self.unanswerable.insert(asked);
            }
            return false;
        };
        self.unanswerable.remove(&asked);
        self.answers.insert(asked, answer) != Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(tip: &str) -> ChangesPastHead {
        ChangesPastHead {
            head: "merged".to_owned(),
            tip: tip.to_owned(),
            own_remote_branch: "origin/feat".to_owned(),
            own_branch: "feat".to_owned(),
        }
    }

    #[test]
    fn a_question_is_asked_once_until_a_services_read_asks_again() {
        let (mut heads, tip) = (MergedHeads::default(), question("tip"));
        let shown = HashSet::from([tip.clone()]);

        assert_eq!(heads.take_questions(&shown, false), [question("tip")]);
        assert_eq!(heads.take_questions(&shown, true), []);
        assert!(heads.take_answer(tip.clone(), Some(true)));
        assert!(heads.is_outgrown(&tip));
        assert_eq!(heads.take_questions(&shown, false), []);

        assert_eq!(heads.take_questions(&shown, true), [question("tip")]);
        assert!(!heads.take_answer(tip.clone(), None));
        assert!(heads.is_outgrown(&tip));
        assert_eq!(heads.take_questions(&shown, true), [question("tip")]);
        assert!(heads.take_answer(tip.clone(), Some(false)));
        assert!(!heads.is_outgrown(&tip));
    }

    #[test]
    fn one_git_could_not_answer_waits_for_a_services_read_and_a_moved_tip_is_another() {
        let (mut heads, tip) = (MergedHeads::default(), question("tip"));
        let shown = HashSet::from([tip.clone()]);
        heads.take_questions(&shown, false);
        assert!(!heads.take_answer(tip.clone(), None));

        assert_eq!(heads.take_questions(&shown, false), []);
        let moved = HashSet::from([question("moved")]);
        assert_eq!(heads.take_questions(&moved, false), [question("moved")]);
        assert_eq!(heads.take_questions(&shown, false), [tip]);
    }
}
