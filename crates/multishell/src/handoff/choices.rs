//! Which of a worktree's items its Send carries, and which an agent has had, by
//! keys that change where the item does. See Docs/design/services/send-feedback.md.

use std::collections::HashMap;

use crate::components::check_box::CheckBoxState;

/// The read that lists an item, as one kind's answer lets go of no other's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemSource {
    Checks,
    Threads,
    CiRun,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ItemKey {
    /// Two checks can share a link, and some keep theirs across a push.
    Check {
        pull_request: u64,
        name: String,
        link: Option<String>,
        head_commit: String,
    },
    Thread {
        id: String,
        newest_comment: String,
    },
    /// By its place too, as two workflows can share a name and a job can have
    /// no id. One sent before its run's report was read is another once it is.
    CiJob {
        run: String,
        workflow_index: usize,
        job_index: usize,
        job: Option<String>,
        has_report: bool,
    },
    /// A rerun can keep its run's id, so its text tells the two apart.
    CiRunOutput {
        run: String,
        text_hash: u64,
    },
}

impl ItemKey {
    fn source(&self) -> ItemSource {
        match self {
            ItemKey::Check { .. } => ItemSource::Checks,
            ItemKey::Thread { .. } => ItemSource::Threads,
            ItemKey::CiJob { .. } | ItemKey::CiRunOutput { .. } => ItemSource::CiRun,
        }
    }
}

/// Something a page lists that Send can carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SendableItem {
    pub(crate) key: ItemKey,
    pub(crate) starts_checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ItemState {
    Unchecked,
    Checked,
    SentTo(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ItemChoices {
    picks: HashMap<ItemKey, bool>,
    /// By the agent's name.
    sent_to: HashMap<ItemKey, String>,
}

impl ItemChoices {
    pub(crate) fn state_of(&self, item: &SendableItem) -> ItemState {
        if let Some(agent_name) = self.sent_to.get(&item.key) {
            return ItemState::SentTo(agent_name.clone());
        }
        match self.picks.get(&item.key).unwrap_or(&item.starts_checked) {
            true => ItemState::Checked,
            false => ItemState::Unchecked,
        }
    }

    pub(crate) fn is_checked(&self, item: &SendableItem) -> bool {
        self.state_of(item) == ItemState::Checked
    }

    fn is_sent(&self, item: &SendableItem) -> bool {
        self.sent_to.contains_key(&item.key)
    }

    pub(crate) fn checked_count(&self, items: &[SendableItem]) -> usize {
        items.iter().filter(|it| self.is_checked(it)).count()
    }

    pub(crate) fn has_sent_any(&self, items: &[SendableItem]) -> bool {
        items.iter().any(|it| self.is_sent(it))
    }

    /// The box over them all, which speaks of those not sent; `None` with none.
    pub(crate) fn group_state(&self, items: &[SendableItem]) -> Option<CheckBoxState> {
        let unsent = items.iter().filter(|it| !self.is_sent(it)).count();
        if unsent == 0 {
            return None;
        }
        Some(match self.checked_count(items) {
            0 => CheckBoxState::Unchecked,
            checked if checked == unsent => CheckBoxState::Checked,
            _ => CheckBoxState::Mixed,
        })
    }

    /// Also takes back a sent one's mark, checking it to be sent again.
    pub(crate) fn toggle(&mut self, item: &SendableItem) {
        let is_checked = !self.is_checked(item);
        self.sent_to.remove(&item.key);
        self.picks.insert(item.key.clone(), is_checked);
    }

    /// Checks every unsent one, or unchecks them where all were.
    pub(crate) fn toggle_group(&mut self, items: &[SendableItem]) {
        let is_checked = self.group_state(items) != Some(CheckBoxState::Checked);
        for item in items {
            if !self.is_sent(item) {
                self.picks.insert(item.key.clone(), is_checked);
            }
        }
    }

    pub(super) fn mark_sent(&mut self, items: &[SendableItem], agent_name: &str) {
        for item in items {
            self.picks.remove(&item.key);
            self.sent_to.insert(item.key.clone(), agent_name.to_owned());
        }
    }

    /// Lets go of the source's keys that its newest answer does not list.
    pub(crate) fn keep_only(&mut self, listed: &[SendableItem], source: ItemSource) {
        let is_kept =
            |key: &ItemKey| key.source() != source || listed.iter().any(|it| it.key == *key);
        self.picks.retain(|key, _| is_kept(key));
        self.sent_to.retain(|key, _| is_kept(key));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.picks.is_empty() && self.sent_to.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, head_commit: &str, starts_checked: bool) -> SendableItem {
        SendableItem {
            key: ItemKey::Check {
                pull_request: 7,
                name: name.to_owned(),
                link: None,
                head_commit: head_commit.to_owned(),
            },
            starts_checked,
        }
    }

    fn thread(id: &str) -> SendableItem {
        SendableItem {
            key: ItemKey::Thread {
                id: id.to_owned(),
                newest_comment: "c1".to_owned(),
            },
            starts_checked: true,
        }
    }

    #[test]
    fn an_item_is_as_it_starts_until_it_is_toggled_and_sent_until_it_is_taken_back() {
        let (lint, danger) = (check("lint", "tip", true), check("danger", "tip", false));
        let mut choices = ItemChoices::default();
        assert_eq!(choices.state_of(&lint), ItemState::Checked);
        assert_eq!(choices.state_of(&danger), ItemState::Unchecked);

        choices.toggle(&lint);
        choices.toggle(&danger);
        assert_eq!(choices.state_of(&lint), ItemState::Unchecked);
        assert_eq!(choices.state_of(&danger), ItemState::Checked);

        choices.mark_sent(std::slice::from_ref(&danger), "Codex");
        assert_eq!(
            choices.state_of(&danger),
            ItemState::SentTo("Codex".to_owned())
        );
        choices.toggle(&danger);
        assert_eq!(choices.state_of(&danger), ItemState::Checked);
    }

    #[test]
    fn a_group_is_mixed_where_some_are_checked_and_has_no_box_once_all_are_sent() {
        let items = [check("lint", "tip", true), check("danger", "tip", false)];
        let mut choices = ItemChoices::default();
        assert_eq!(choices.group_state(&items), Some(CheckBoxState::Mixed));

        choices.toggle_group(&items);
        assert_eq!(choices.group_state(&items), Some(CheckBoxState::Checked));
        choices.toggle_group(&items);
        assert_eq!(choices.group_state(&items), Some(CheckBoxState::Unchecked));

        choices.mark_sent(&items[..1], "Codex");
        assert_eq!(choices.group_state(&items), Some(CheckBoxState::Unchecked));
        choices.toggle_group(&items);
        assert_eq!(choices.group_state(&items), Some(CheckBoxState::Checked));
        assert!(choices.is_sent(&items[0]));
        choices.mark_sent(&items, "Codex");
        assert_eq!(choices.group_state(&items), None);
        assert_eq!(choices.group_state(&[]), None);
    }

    #[test]
    fn an_answer_lets_go_of_what_it_no_longer_lists_and_of_no_other_kinds() {
        let (before, after) = (check("lint", "old", true), check("lint", "new", true));
        let comment = thread("t1");
        let mut choices = ItemChoices::default();
        choices.toggle(&before);
        choices.toggle(&comment);

        assert_eq!(choices.state_of(&after), ItemState::Checked);
        choices.keep_only(std::slice::from_ref(&before), ItemSource::Checks);
        assert_eq!(choices.state_of(&before), ItemState::Unchecked);
        choices.keep_only(std::slice::from_ref(&after), ItemSource::Checks);

        assert_eq!(choices.state_of(&before), ItemState::Checked);
        assert_eq!(choices.state_of(&comment), ItemState::Unchecked);
        choices.keep_only(&[], ItemSource::Threads);
        assert!(choices.is_empty());
    }
}
