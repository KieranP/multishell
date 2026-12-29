//! The newest banners posted, for `debug notifications`, which cannot see the
//! notification centre; no view reads it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::SystemTime;

use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::control::control_id;
use serde_json::{Value, json};

use super::subject::NotificationSubject;
use crate::json_record::without_missing;

const CAPACITY: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PostedBanner {
    pub(super) title: String,
    pub(super) body: String,
    pub(super) subject: NotificationSubject,
    pub(super) posted_at: SystemTime,
}

#[derive(Default)]
pub(super) struct NotificationLog {
    entries: VecDeque<PostedBanner>,
}

impl NotificationLog {
    pub(super) fn append(&mut self, banner: PostedBanner) {
        self.entries.push_back(banner);
        while self.entries.len() > CAPACITY {
            self.entries.pop_front();
        }
    }

    /// Oldest first. A banner is standing while it
    /// is the newest about its subject and has not been taken back.
    pub(super) fn record(&self, up: &HashSet<NotificationSubject>, badge: usize) -> Value {
        let mut newest = HashMap::new();
        for (index, banner) in self.entries.iter().enumerate() {
            newest.insert(&banner.subject, index);
        }
        let banners: Vec<Value> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, banner)| {
                let is_standing =
                    up.contains(&banner.subject) && newest.get(&banner.subject) == Some(&index);
                let (pane, worktree) = match &banner.subject {
                    NotificationSubject::Pane(id) => (Some(id.to_string()), None),
                    NotificationSubject::Worktree(path) => (None, Some(control_id::worktree(path))),
                };
                without_missing(json!({
                    "title": banner.title,
                    "body": banner.body,
                    "postedAt": UtcTime::from_system_time(banner.posted_at).iso_8601(),
                    "isStanding": is_standing,
                    "pane": pane,
                    "worktree": worktree,
                }))
            })
            .collect();
        without_missing(json!({
            "banners": banners,
            "badge": (badge > 0).then_some(badge),
        }))
    }
}

#[cfg(test)]
mod tests {

    use multishell_core::model::worktree::WorktreeId;
    use std::time::{Duration, UNIX_EPOCH};

    use multishell_core::shared::id::PaneId;

    use super::*;

    fn banner(title: &str, subject: NotificationSubject) -> PostedBanner {
        PostedBanner {
            title: title.to_owned(),
            body: "Finished.".to_owned(),
            subject,
            posted_at: UNIX_EPOCH + Duration::from_secs(1_765_445_405),
        }
    }

    #[test]
    fn the_log_keeps_the_newest_fifty_banners() {
        let mut log = NotificationLog::default();
        let pane = NotificationSubject::Pane(PaneId::new());
        for index in 0..60 {
            log.append(banner(&index.to_string(), pane.clone()));
        }
        let record = log.record(&HashSet::new(), 0);
        let banners = record["banners"].as_array().unwrap();
        assert_eq!(banners.len(), 50);
        assert_eq!(banners[0]["title"], "10");
    }

    #[test]
    fn only_the_newest_banner_about_a_subject_still_up_is_standing() {
        let mut log = NotificationLog::default();
        let pane = NotificationSubject::Pane(PaneId::new());
        let worktree = NotificationSubject::Worktree(WorktreeId::new("/code/widgets"));
        log.append(banner("first", pane.clone()));
        log.append(banner("second", pane.clone()));
        log.append(banner("withdrawn", worktree));
        let record = log.record(&HashSet::from([pane]), 2);
        let standing: Vec<bool> = record["banners"]
            .as_array()
            .unwrap()
            .iter()
            .map(|it| it["isStanding"].as_bool().unwrap())
            .collect();
        assert_eq!(standing, [false, true, false]);
        assert_eq!(record["badge"], 2);
    }

    #[test]
    fn a_banner_names_its_pane_or_worktree_and_when_it_was_posted() {
        let mut log = NotificationLog::default();
        let id = PaneId::new();
        log.append(banner("pane", NotificationSubject::Pane(id)));
        log.append(banner(
            "worktree",
            NotificationSubject::Worktree(WorktreeId::new("/code/widgets")),
        ));
        let record = log.record(&HashSet::new(), 0);
        assert_eq!(record["banners"][0]["pane"], id.to_string());
        assert_eq!(
            record["banners"][1]["worktree"],
            json!(control_id::worktree("/code/widgets"))
        );
        assert_eq!(record["banners"][0]["postedAt"], "2025-12-11T09:30:05Z");
        assert!(record.get("badge").is_none());
    }
}
