//! Whether keys can be a command's or an action's, and what giving them does to the rest.

use super::command::ShortcutCommand;
use super::key_combination::KeyCombination;
use super::overrides::{ShortcutOverride, ShortcutOverrides};
use super::refusal::ShortcutRefusal;

/// Why keys were not given to the command or action they were typed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnavailableKeys {
    Refused(ShortcutRefusal),
    /// A command that could give them up holds them.
    HeldBy {
        keys: KeyCombination,
        holder: ShortcutCommand,
    },
}

impl ShortcutOverrides {
    /// Whether `command` could be given `keys` as things stand.
    pub fn judge(
        &self,
        keys: KeyCombination,
        command: ShortcutCommand,
    ) -> Result<(), UnavailableKeys> {
        if command.is_fixed() {
            let refusal = ShortcutRefusal::HeldByFixed {
                keys: self.keys(command).unwrap_or(keys),
                holder: command,
            };
            return Err(UnavailableKeys::Refused(refusal));
        }
        self.judge_for(Some(command), keys)
    }

    /// Keys a menu command holds are never an action's too, as the menu fires first.
    pub fn judge_for_action(&self, keys: KeyCombination) -> Result<(), UnavailableKeys> {
        self.judge_for(None, keys)
    }

    fn judge_for(
        &self,
        asking: Option<ShortcutCommand>,
        keys: KeyCombination,
    ) -> Result<(), UnavailableKeys> {
        if let Some(refusal) = keys.refusal(self.platform()) {
            return Err(UnavailableKeys::Refused(refusal));
        }
        let holder = self.command_holding(keys);
        match holder.filter(|it| Some(*it) != asking) {
            Some(holder) if holder.is_fixed() => {
                let refusal = ShortcutRefusal::HeldByFixed { keys, holder };
                Err(UnavailableKeys::Refused(refusal))
            }
            Some(holder) => Err(UnavailableKeys::HeldBy { keys, holder }),
            None => Ok(()),
        }
    }

    /// These with `keys` given to `command`, where it could be.
    pub fn with_keys(
        &self,
        keys: KeyCombination,
        command: ShortcutCommand,
    ) -> Result<ShortcutOverrides, UnavailableKeys> {
        self.judge(keys, command)?;
        let mut changed = self.clone();
        changed.set(Some(ShortcutOverride::Keys(keys)), command);
        Ok(changed)
    }

    /// These with `keys` given to `command`, and the command that held them left none.
    pub fn with_keys_taken(
        &self,
        keys: KeyCombination,
        command: ShortcutCommand,
    ) -> ShortcutOverrides {
        let mut changed = self.clone();
        match self.judge(keys, command) {
            Err(UnavailableKeys::Refused(_)) => return changed,
            Err(UnavailableKeys::HeldBy { holder, .. }) => {
                changed.set(Some(ShortcutOverride::NoKeys), holder);
            }
            Ok(()) => {}
        }
        changed.set(Some(ShortcutOverride::Keys(keys)), command);
        changed
    }

    /// The command whose change took this one's default, which leaves it none;
    /// `None` where it has its keys or a change of its own.
    pub fn holder_of_default(&self, command: ShortcutCommand) -> Option<ShortcutCommand> {
        if self.get(command).is_some() {
            return None;
        }
        self.command_holding(self.default_keys(command)?)
            .filter(|holder| *holder != command)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ShortcutKey, ShortcutModifiers, ShortcutPlatform};
    use super::*;

    fn command_keys(character: char) -> KeyCombination {
        KeyCombination::command(character, ShortcutModifiers::NONE)
    }

    fn defaults() -> ShortcutOverrides {
        ShortcutOverrides::on(ShortcutPlatform::Mac)
    }

    #[test]
    fn keys_free_of_every_rule_are_set_on_the_command() {
        let changed = defaults().with_keys(command_keys('k'), ShortcutCommand::SplitRight);
        assert_eq!(
            changed.map(|it| it.keys(ShortcutCommand::SplitRight)),
            Ok(Some(command_keys('k')))
        );
    }

    #[test]
    fn keys_another_command_holds_are_not_given_until_they_are_taken_from_it() {
        let keys = command_keys('t');
        let held = UnavailableKeys::HeldBy {
            keys,
            holder: ShortcutCommand::NewTab,
        };
        assert_eq!(
            defaults().with_keys(keys, ShortcutCommand::SplitRight),
            Err(held)
        );
        assert_eq!(defaults().judge_for_action(keys), Err(held));

        let taken = defaults().with_keys_taken(keys, ShortcutCommand::SplitRight);
        assert_eq!(taken.keys(ShortcutCommand::SplitRight), Some(keys));
        assert_eq!(taken.keys(ShortcutCommand::NewTab), None);
    }

    #[test]
    fn a_fixed_commands_keys_are_refused_and_never_taken() {
        let keys = command_keys('c');
        let refused = Err(UnavailableKeys::Refused(ShortcutRefusal::HeldByFixed {
            keys,
            holder: ShortcutCommand::Copy,
        }));
        assert_eq!(defaults().judge(keys, ShortcutCommand::SplitRight), refused);
        assert_eq!(defaults().judge_for_action(keys), refused);
        assert_eq!(
            defaults().with_keys_taken(keys, ShortcutCommand::SplitRight),
            defaults()
        );
    }

    #[test]
    fn keys_nothing_may_have_are_refused_with_the_reason() {
        let bare = KeyCombination::new(ShortcutKey::Character('k'), ShortcutModifiers::NONE);
        let refused = Err(UnavailableKeys::Refused(ShortcutRefusal::NeedsModifier));
        assert_eq!(defaults().judge(bare, ShortcutCommand::SplitRight), refused);
        assert_eq!(defaults().judge_for_action(bare), refused);
    }

    #[test]
    fn keys_a_command_gave_up_are_free_for_an_action() {
        let mut overrides = defaults();
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::NewTab);
        assert_eq!(overrides.judge_for_action(command_keys('t')), Ok(()));
    }

    #[test]
    fn a_command_whose_default_another_holds_unasked_names_that_command() {
        let mut overrides = defaults();
        overrides.set(
            Some(ShortcutOverride::Keys(command_keys('d'))),
            ShortcutCommand::NewTab,
        );
        assert_eq!(
            overrides.holder_of_default(ShortcutCommand::SplitRight),
            Some(ShortcutCommand::NewTab)
        );
        assert_eq!(overrides.holder_of_default(ShortcutCommand::NewTab), None);
    }
}
