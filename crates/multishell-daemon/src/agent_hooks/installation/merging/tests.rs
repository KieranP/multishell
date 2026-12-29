use std::collections::BTreeSet;

use serde_json::json;

use super::*;
use crate::agent_hooks::catalogue::{CLAUDE, integrations};
use crate::agent_hooks::fixtures::{
    HELPER, has_our_hook_under_every_event, retired_claude_hook_line, settings,
};
use crate::agent_hooks::hook_line;
use crate::control::ReportedState;

/// SplitMix64, so a seed gives the same settings on every run.
struct SeededGenerator(u64);

impl SeededGenerator {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

/// Keys of the user's own, foreign hooks, ours from an older build, entries in a shape
/// this cannot read, and events left out altogether.
fn random_settings(rng: &mut SeededGenerator, events: &[&str], section: &str) -> Settings {
    let mut hooks = Map::new();
    for event in events
        .iter()
        .copied()
        .chain(["PreCompact", "SomethingLater"])
    {
        let value = match rng.below(7) {
            0 => continue,
            1 => json!([]),
            2 => json!([{"hooks": [{"type": "command", "command": format!("echo {event}")}]}]),
            3 => json!([{"hooks": [{"type": "command", "command": retired_claude_hook_line()}]}]),
            4 => json!(format!("echo {event}")),
            5 => json!({"command": format!("echo {event}")}),
            _ => json!([{"type": "command", "command": format!("echo bare {event}")}]),
        };
        hooks.insert(event.to_owned(), value);
    }
    let mut settings = Settings::new();
    settings.insert(section.to_owned(), Value::Object(hooks));
    if rng.below(2) == 0 {
        settings.insert("model".to_owned(), json!("opus"));
    }
    if rng.below(2) == 0 {
        settings.insert("permissions".to_owned(), json!({"allow": ["Bash(git *)"]}));
    }
    settings
}

/// Every hook in the file that is not ours, by the command it runs, plus
/// whatever sits under an event in a shape these do not write.
fn foreign(settings: &Settings, section: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let Some(Value::Object(hooks)) = settings.get(section) else {
        return found;
    };
    for (event, value) in hooks {
        let Some(groups) = existing_groups(Some(value)) else {
            found.insert(format!("{event}={value}"));
            continue;
        };
        for group in &groups {
            let commands = handlers(group)
                .unwrap_or_default()
                .into_iter()
                .filter_map(command)
                .chain(command(group));
            for command in commands.filter(|it| !is_our_hook(it)) {
                found.insert(format!("{event}={command}"));
            }
        }
    }
    found
}

fn holds_our_hook_under_any_key(settings: &Settings, section: &str) -> bool {
    let hooks = settings.get(section).and_then(Value::as_object);
    hooks
        .into_iter()
        .flat_map(Map::values)
        .filter_map(|value| existing_groups(Some(value)))
        .any(|groups| groups.iter().any(holds_our_hook))
}

fn commands_under(settings: &Settings, event: &str) -> Vec<String> {
    settings["hooks"][event]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default())
        .filter_map(|hook| hook["command"].as_str().map(str::to_owned))
        .collect()
}

fn claude_line() -> String {
    hook_line::command("claude", HELPER, None)
}

#[test]
fn add_and_remove_give_back_the_file_they_were_given() {
    for seed in [1, 2, 3, 5, 8, 13, 21, 34, 55, 89] {
        let mut rng = SeededGenerator(seed);
        for integration in integrations().filter(|it| !it.is_ours_alone()) {
            let section = integration.section_key();
            let names: Vec<&str> = integration.events.iter().map(|it| it.name).collect();
            let before = random_settings(&mut rng, &names, section);
            let misshapen = integration.events_of_unexpected_shape(&before);
            let context = format!("seed {seed} {}", integration.id);

            let added = integration.adding(&before, HELPER);
            assert_eq!(
                has_our_hook_under_every_event(integration, &added),
                misshapen.is_empty(),
                "{context}"
            );
            let added_twice = integration.adding(&added, HELPER);
            assert_eq!(added_twice.get(section), added.get(section), "{context}");

            let after = integration.removing(&added);
            assert_eq!(
                foreign(&after, section),
                foreign(&before, section),
                "{context}"
            );
            assert!(!holds_our_hook_under_any_key(&after, section), "{context}");
            for (key, value) in before.iter().filter(|(key, _)| *key != section) {
                assert_eq!(after.get(key), Some(value), "{context} {key}");
            }
        }
    }
}

#[test]
fn remove_leaves_a_user_hook_named_after_us() {
    let theirs = "~/bin/multishell-agent-hook-logger";
    let file = settings(json!({"hooks": {"Stop": [
        {"hooks": [{"type": "command", "command": theirs}]},
        {"hooks": [{"type": "command", "command": claude_line()}]},
    ]}}));
    assert_eq!(commands_under(&CLAUDE.removing(&file), "Stop"), [theirs]);
}

#[test]
fn add_still_writes_ours_under_an_event_holding_a_user_hook_named_after_us() {
    let theirs = "~/bin/multishell-agent-hook-logger";
    let file =
        settings(json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": theirs}]}]}}));
    let commands = commands_under(&CLAUDE.adding(&file, HELPER), "Stop");
    assert_eq!(commands.len(), 2);
    assert!(commands.iter().any(|it| it == theirs));
    assert!(commands.iter().any(|it| is_our_hook(it)));
}

#[test]
fn adding_leaves_other_hooks_and_other_settings_alone() {
    let existing = settings(json!({
        "model": "opus",
        "permissions": {"allow": ["Bash(git *)"]},
        "hooks": {
            "Notification": [{"hooks": [{"type": "command", "command": "curl -sf http://127.0.0.1:9/hook"}]}],
            "PreCompact": [{"hooks": [{"type": "command", "command": "echo compacting"}]}],
        },
    }));
    assert!(!has_our_hook_under_every_event(&CLAUDE, &existing));

    let added = CLAUDE.adding(&existing, HELPER);

    assert!(has_our_hook_under_every_event(&CLAUDE, &added));
    assert_eq!(added["model"], "opus");
    assert_eq!(added["permissions"], json!({"allow": ["Bash(git *)"]}));
    let notification = commands_under(&added, "Notification");
    assert_eq!(notification.len(), 2);
    assert!(notification[0].starts_with("curl"));
    assert!(is_our_hook(&notification[1]));
    assert_eq!(added["hooks"]["PreCompact"].as_array().unwrap().len(), 1);

    let twice = CLAUDE.adding(&added, HELPER);
    assert_eq!(twice["hooks"]["Stop"].as_array().unwrap().len(), 1);
}

#[test]
fn removing_takes_only_ours_and_drops_emptied_events() {
    let existing = settings(json!({"hooks": {
        "Notification": [{"hooks": [{"type": "command", "command": "curl -sf http://127.0.0.1:9/hook"}]}],
    }}));
    let removed = CLAUDE.removing(&CLAUDE.adding(&existing, HELPER));
    let hooks = removed["hooks"].as_object().unwrap();
    assert_eq!(hooks.keys().collect::<Vec<_>>(), ["Notification"]);
    assert_eq!(hooks["Notification"].as_array().unwrap().len(), 1);
    assert!(!has_our_hook_under_every_event(&CLAUDE, &removed));

    let bare = CLAUDE.removing(&CLAUDE.adding(&Settings::new(), HELPER));
    assert!(!bare.contains_key("hooks"));
}

#[test]
fn removing_keeps_a_hook_the_user_put_in_our_group() {
    let mut ours = CLAUDE.adding(&Settings::new(), HELPER);
    ours["hooks"]["Stop"][0]["hooks"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "command", "command": "~/bin/audit-log.sh"}));
    let removed = CLAUDE.removing(&ours);
    assert_eq!(commands_under(&removed, "Stop"), ["~/bin/audit-log.sh"]);
    assert!(!has_our_hook_under_every_event(&CLAUDE, &removed));
}

#[test]
fn removing_splits_a_hand_written_group_mixing_the_two_shapes() {
    let ours = claude_line();
    let mixed = settings(json!({"hooks": {"Stop": [
        {
            "type": "command", "command": ours, "timeout": 5,
            "hooks": [{"type": "command", "command": "~/bin/theirs.sh"}],
        },
        {
            "type": "command", "command": "~/bin/also-theirs.sh",
            "hooks": [{"type": "command", "command": ours}],
        },
    ]}}));

    let removed = CLAUDE.removing(&mixed);

    let stop = removed["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 2);
    assert!(stop[0].get("command").is_none());
    assert!(stop[0].get("timeout").is_none());
    assert_eq!(
        stop[0]["hooks"],
        json!([{"type": "command", "command": "~/bin/theirs.sh"}])
    );
    assert_eq!(stop[1]["command"], "~/bin/also-theirs.sh");
    assert!(stop[1].get("hooks").is_none());
    assert!(!CLAUDE.holds_any_of_our_hooks(&removed));
}

#[test]
fn an_entry_this_cannot_read_is_left_to_the_user() {
    let existing = settings(json!({"hooks": {
        "Stop": ["echo done"],
        "PreToolUse": {"command": "echo before"},
        "Notification": [{"hooks": [{"type": "command", "command": "say hi"}]}],
    }}));

    let removed = CLAUDE.removing(&existing);
    assert_eq!(removed["hooks"]["Stop"], json!(["echo done"]));
    assert_eq!(removed["hooks"]["PreToolUse"]["command"], "echo before");
    assert_eq!(
        removed["hooks"]["Notification"].as_array().unwrap().len(),
        1
    );

    let added = CLAUDE.adding(&existing, HELPER);
    assert_eq!(added["hooks"]["Stop"], json!(["echo done"]));
    assert_eq!(added["hooks"]["PreToolUse"]["command"], "echo before");
    assert_eq!(added["hooks"]["Notification"].as_array().unwrap().len(), 2);
}

#[test]
fn removing_from_another_agents_hooks_keeps_a_key_named_enabled() {
    let stop = AgentHookEvent::new("Stop", ReportedState::Done);
    let file = settings(json!({"hooks": {
        "enabled": true,
        "Stop": [CLAUDE.our_group(&stop, HELPER)],
    }}));
    let left = CLAUDE.removing(&file);
    assert_eq!(left["hooks"]["enabled"], true);
}
