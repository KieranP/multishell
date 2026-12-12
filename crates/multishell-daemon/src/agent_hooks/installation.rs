//! Putting an agent's hooks into its file on disk and taking them out again;
//! see Docs/design/agents/reports-and-hooks.md.

mod entries;
mod merging;

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hook_file::{self, HookFileError, Settings};
use super::integration::AgentHookIntegration;

/// What every file of ours names, which tells it from a user's file at our name.
const HELPER_NAME: &str = "multishell";

/// Whether an installed file holds what this build writes. Nothing rewrites
/// one unasked; see Docs/design/agents/reports-and-hooks.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    Absent,
    Stale,
    Current,
}

impl AgentHookIntegration {
    pub fn install(&self, file: &Path, helper: &str) -> Result<(), HookFileError> {
        if self.is_ours_alone() {
            // A user's own file at our name reads as no hooks, so Add offers to write over it.
            if self.our_file_contents(file).is_none() {
                hook_file::back_up(file)?;
            }
            return hook_file::write_whole(&self.snippet(helper), file);
        }
        let settings = hook_file::read(file)?;
        if self.hooks_section(&settings).is_none() {
            return Err(HookFileError::UnexpectedSectionShape {
                file: file.to_path_buf(),
                section: self.section_key().to_owned(),
            });
        }
        if let Some(event) = self.events_of_unexpected_shape(&settings).first() {
            return Err(HookFileError::UnexpectedEntriesShape {
                file: file.to_path_buf(),
                section: self.section_key().to_owned(),
                event: (*event).to_owned(),
            });
        }
        hook_file::write(&self.replacing_ours(&settings, helper), file)
    }

    /// A file of ours is deleted, and one that turns out not to be ours is
    /// left where it is: the name is ours, but the file on disk decides.
    pub fn remove(&self, file: &Path) -> Result<(), HookFileError> {
        if !file.exists() {
            return Ok(());
        }
        if self.is_ours_alone() {
            if self.our_file_contents(file).is_some() {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        // Nothing of ours in it: the write would sort its keys, re-indent it and
        // leave a backup beside it, all for an edit that changes nothing.
        let settings = hook_file::read(file)?;
        if !self.holds_any_of_our_hooks(&settings) {
            return Ok(());
        }
        hook_file::write(&self.removing(&settings), file)
    }

    /// Whether any hook of ours is there, and whether it is current, from one
    /// read of the file.
    pub fn install_state(&self, file: &Path, helper: &str) -> InstallState {
        if self.is_ours_alone() {
            return match self.our_file_contents(file) {
                None => InstallState::Absent,
                Some(contents) if contents == self.snippet(helper) => InstallState::Current,
                Some(_) => InstallState::Stale,
            };
        }
        // Any of ours, not one under every event: an older build's file lacks the
        // events added since, and that is the update this is here to offer.
        let Some(settings) = hook_file::read_ignoring_comments(file)
            .ok()
            .filter(|settings| self.holds_any_of_our_hooks(settings))
        else {
            return InstallState::Absent;
        };
        if self.is_current(&settings, helper) {
            InstallState::Current
        } else {
            InstallState::Stale
        }
    }

    /// Our groups under each event are exactly the one this build writes, and
    /// none is under an event it no longer asks for.
    fn is_current(&self, settings: &Settings, helper: &str) -> bool {
        let Some(hooks) = self.hooks_section(settings) else {
            return false;
        };
        let object = self.hooks_object(helper);
        let Some(Value::Object(wanted)) = object.get(self.section_key()) else {
            return false;
        };
        // Rendered, as a file's numbers are read as marked literals.
        let rendered = |groups: Vec<Value>| {
            let mut wrapper = Settings::new();
            wrapper.insert("hooks".to_owned(), Value::Array(groups));
            hook_file::render(&wrapper)
        };
        hooks.keys().chain(wanted.keys()).all(|event| {
            let installed: Vec<Value> = hooks
                .get(event)
                .and_then(Value::as_array)
                .filter(|groups| groups.iter().all(Value::is_object))
                .map(|groups| {
                    groups
                        .iter()
                        .filter(|group| group.as_object().is_some_and(merging::holds_our_hook))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let expected = wanted
                .get(event)
                .and_then(Value::as_array)
                .filter(|groups| groups.iter().all(Value::is_object))
                .cloned()
                .unwrap_or_default();
            rendered(installed) == rendered(expected)
        })
    }

    /// A file that is ours alone, `None` where it is absent or names no helper.
    pub(crate) fn our_file_contents(&self, file: &Path) -> Option<String> {
        fs::read_to_string(file)
            .ok()
            .filter(|contents| contents.contains(HELPER_NAME))
    }
}

#[cfg(test)]
mod tests;
