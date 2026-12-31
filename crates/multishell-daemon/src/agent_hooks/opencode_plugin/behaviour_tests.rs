//! The plugin's state is out of Rust's reach, so these run its `setup` under
//! node against a fake context, with `spawn` replaced by one that prints.

mod directory_sessions;
mod reports;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use multishell_test_support::scratch::scratch_dir;
use serde_json::{Map, Value, json};

use super::{ENDED_CHILD_LIMIT, PLACEMENT_LIMIT, WAIT_BOUND_MILLISECONDS, source};

const REGISTER: &str = include_str!("behaviour_tests/register.mjs");
const HOOKS: &str = include_str!("behaviour_tests/hooks.mjs");
const STUB: &str = include_str!("behaviour_tests/stub.mjs");
const DRIVE: &str = include_str!("behaviour_tests/drive.mjs");

/// Node before 22.7 reads a `.js` file as CommonJS without it.
const IS_MODULE: &str = r#"{"type":"module"}"#;

/// Where node is looked for before `PATH`, as a GUI-started test run may lack it.
const FIXED_NODE_PATHS: [&str; 3] = [
    "/usr/local/bin/node",
    "/opt/homebrew/bin/node",
    "/usr/bin/node",
];

/// A hook by name with what OpenCode passes it, or an event off the bus, as
/// the driver reads it.
#[derive(Clone)]
struct Step(Value);

impl Step {
    fn hook(name: &str, input: Value) -> Step {
        Step(json!({"hook": name, "input": input, "isUnawaited": false}))
    }

    /// Lets every lookup the driver answers late land.
    fn answer_late_lookups() -> Step {
        Step(json!({"hook": "answerLateLookups", "isUnawaited": false}))
    }

    fn message(session: Option<&str>) -> Step {
        let input = match session {
            Some(session) => {
                json!({"sessionID": session, "prompt": {"text": "go"}, "delivery": "steer"})
            }
            None => json!({}),
        };
        Step::hook("prompt", input)
    }

    fn tool(session: &str) -> Step {
        Step::hook(
            "execute.before",
            json!({"sessionID": session, "tool": "bash"}),
        )
    }

    fn event(kind: &str, data: Value) -> Step {
        Step(json!({"hook": "event", "event": {"type": kind, "data": data}, "isUnawaited": false}))
    }

    /// A child's creation, its id `parent/child`; `None` leaves its location out.
    fn created_child(child: &str, parent: &str, agent: &str, directory: Option<&str>) -> Step {
        let mut data =
            json!({"sessionID": format!("{parent}/{child}"), "parentID": parent, "agent": agent});
        if let Some(directory) = directory {
            data["location"] = json!({"directory": directory});
        }
        Step::event("session.created", data)
    }

    fn child(child: &str, parent: &str, agent: &str) -> Step {
        Step::created_child(child, parent, agent, Some("/w"))
    }

    /// A top-level session's creation; `None` leaves its location out.
    fn created(session: &str, directory: Option<&str>) -> Step {
        let mut data = json!({"sessionID": session, "agent": "build"});
        if let Some(directory) = directory {
            data["location"] = json!({"directory": directory});
        }
        Step::event("session.created", data)
    }

    /// `count` top-level sessions created in `directory`, pushing older ones
    /// out of the plugin's bounds.
    fn sessions_created(directory: &str, count: usize) -> Vec<Step> {
        (0..count)
            .map(|index| Step::created(&format!("s{index}"), Some(directory)))
            .collect()
    }

    /// `count` children of `parent` that start and end, pushing older ones out
    /// of the ended children the plugin keeps.
    fn ended_children(parent: &str, count: usize) -> Vec<Step> {
        (0..count)
            .flat_map(|index| {
                [
                    Step::child(&format!("e{index}"), parent, "Explore"),
                    Step::succeeded(&format!("{parent}/e{index}")),
                ]
            })
            .collect()
    }

    /// The TUI's move of a session to another worktree.
    fn moved(session: &str, directory: &str) -> Step {
        Step::event(
            "session.moved",
            json!({"sessionID": session, "location": {"directory": directory}}),
        )
    }

    fn started(session: &str) -> Step {
        Step::event("session.execution.started", json!({"sessionID": session}))
    }

    fn succeeded(session: &str) -> Step {
        Step::event("session.execution.succeeded", json!({"sessionID": session}))
    }

    fn failed(session: &str) -> Step {
        Step::event(
            "session.execution.failed",
            json!({"sessionID": session, "error": {"type": "provider.auth", "message": "expired"}}),
        )
    }

    fn interrupted(session: &str, reason: &str) -> Step {
        Step::event(
            "session.execution.interrupted",
            json!({"sessionID": session, "reason": reason}),
        )
    }

    fn asked(session: &str, action: &str, resource: &str) -> Step {
        Step::event(
            "permission.asked",
            json!({
                "id": "per_1", "sessionID": session, "action": action, "resources": [resource],
                "source": {"type": "tool", "messageID": "msg_1", "id": "call_1"},
            }),
        )
    }

    fn replied(session: &str) -> Step {
        Step::event(
            "permission.replied",
            json!({"sessionID": session, "requestID": "per_1", "reply": "once"}),
        )
    }

    /// A hook the driver calls without waiting for, so the next step runs during it.
    fn unawaited(mut self) -> Step {
        self.0["isUnawaited"] = json!(true);
        self
    }

    /// The same event with its envelope naming the directory it belongs to.
    fn located(mut self, directory: &str) -> Step {
        self.0["event"]["location"] = json!({"directory": directory});
        self
    }

    /// The same event with an envelope location that names no directory.
    fn located_nowhere(mut self) -> Step {
        self.0["event"]["location"] = json!({});
        self
    }
}

/// When the plugin's one-second bound on a lookup runs out under the driver:
/// never means only the lookup it waits on can end the wait.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Bounds {
    AfterASecond,
    #[default]
    AtOnce,
    Never,
}

/// `sessions` answers lookups by id, as `{"id": {"parentID": ..., "late": "true"}}`.
#[derive(Default)]
struct Options {
    sessions: Option<Value>,
    as_service: bool,
    bounds: Bounds,
    tool_hook_rejects: bool,
    tool_hook_throws: bool,
}

impl Options {
    fn knowing(sessions: Value) -> Options {
        Options {
            sessions: Some(sessions),
            ..Options::default()
        }
    }
}

/// The reports, how many lookups the plugin made, and every line in order, a
/// helper's exit included.
struct Outcome {
    reports: Vec<Vec<String>>,
    lookups: u64,
    lines: Vec<String>,
}

/// Node, found once per test; `None` skips the test, saying why.
struct Driver {
    node: PathBuf,
}

impl Driver {
    fn found() -> Option<Driver> {
        let on_path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| {
                std::env::split_paths(&path)
                    .map(|it| it.join("node"))
                    .collect()
            })
            .unwrap_or_default();
        let node = FIXED_NODE_PATHS
            .iter()
            .map(PathBuf::from)
            .chain(on_path)
            .find(|candidate| is_executable(candidate));
        if node.is_none() {
            eprintln!("skipped: no node to run the OpenCode plugin under");
        }
        node.map(|node| Driver { node })
    }

    /// What the helper was called with, one report per list.
    fn reports(&self, steps: &[Step]) -> Vec<Vec<String>> {
        self.run(steps, &Options::default()).reports
    }

    fn reports_knowing(&self, steps: &[Step], sessions: Value) -> Vec<Vec<String>> {
        self.run(steps, &Options::knowing(sessions)).reports
    }

    /// The session, socket and app variables each helper was started with.
    fn helper_environments(&self, steps: &[Step], as_service: bool) -> Vec<Map<String, Value>> {
        let options = Options {
            as_service,
            ..Options::default()
        };
        self.run(steps, &options)
            .lines
            .iter()
            .filter_map(|line| match serde_json::from_str(line) {
                Ok(Value::Object(object)) if object.contains_key("session") => Some(
                    object
                        .into_iter()
                        .filter(|(_, value)| value.is_string())
                        .collect(),
                ),
                _ => None,
            })
            .collect()
    }

    /// The variables naming the first tab left in the plugin's process once it
    /// ran, which whatever OpenCode runs there inherits.
    fn pane_variables_left(&self, as_service: bool) -> Vec<String> {
        let options = Options {
            as_service,
            ..Options::default()
        };
        let mut left: Vec<String> = self
            .run(&[Step::message(Some("parent"))], &options)
            .lines
            .iter()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter_map(|object| object.get("paneVariables").cloned())
            .filter_map(|names| serde_json::from_value::<Vec<String>>(names).ok())
            .flatten()
            .collect();
        left.sort();
        left
    }

    fn run(&self, steps: &[Step], options: &Options) -> Outcome {
        let home = scratch_dir("opencode-home");
        let directory = scratch_dir("opencode-plugin");
        let folder = directory.path();
        let drive = DRIVE.replace(
            "{{wait_bound_milliseconds}}",
            &WAIT_BOUND_MILLISECONDS.to_string(),
        );
        let flags = json!({
            "service": options.as_service,
            "realBounds": options.bounds == Bounds::AfterASecond,
            "heldBounds": options.bounds == Bounds::Never,
            "toolHookRejects": options.tool_hook_rejects,
            "toolHookThrows": options.tool_hook_throws,
        });
        let steps = Value::Array(steps.iter().map(|step| step.0.clone()).collect());
        let sessions = options.sessions.clone().unwrap_or_else(|| json!({}));
        for (name, text) in [
            ("multishell.js", source("$HOME/bin/multishell")),
            ("package.json", IS_MODULE.to_owned()),
            ("register.mjs", REGISTER.to_owned()),
            ("hooks.mjs", HOOKS.to_owned()),
            ("stub.mjs", STUB.to_owned()),
            ("drive.mjs", drive),
            ("steps.json", steps.to_string()),
            ("sessions.json", sessions.to_string()),
            ("flags.json", flags.to_string()),
        ] {
            write(folder, name, &text);
        }
        let output = Command::new(&self.node)
            .args([
                "--import",
                "./register.mjs",
                "./drive.mjs",
                "steps.json",
                "sessions.json",
                "flags.json",
            ])
            .current_dir(folder)
            .env_clear()
            .env("HOME", home.path())
            .env("HISTFILE", "")
            .output()
            .expect("node runs");
        assert!(
            output.status.success(),
            "node failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect();
        let lookups = lines
            .iter()
            .rev()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find_map(|object| object.get("lookups").and_then(Value::as_u64))
            .unwrap_or(0);
        Outcome {
            reports: lines
                .iter()
                .filter_map(|line| serde_json::from_str::<Vec<String>>(line).ok())
                .collect(),
            lookups,
            lines,
        }
    }
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn write(folder: &Path, name: &str, text: &str) {
    std::fs::write(folder.join(name), text).expect("a scratch file");
}

/// What a report says about a worker, as the chip reads it: the state, the
/// phase, the kind, a new turn and the message.
fn chip_summary(report: &[String]) -> String {
    let mut parts = vec![report.get(1).cloned().unwrap_or_default()];
    for flag in [
        "--subagent-phase",
        "--subagent-type",
        "--new-turn",
        "--message",
    ] {
        if let Some(value) = flag_value(report, flag) {
            parts.push(value.to_owned());
        }
    }
    parts.join(" ")
}

fn chips(reports: &[Vec<String>]) -> Vec<String> {
    reports.iter().map(|report| chip_summary(report)).collect()
}

fn flag_value<'a>(report: &'a [String], flag: &str) -> Option<&'a str> {
    let index = report.iter().position(|word| word == flag)?;
    report.get(index + 1).map(String::as_str)
}

fn last_reported_out(reports: &[Vec<String>]) -> Option<&str> {
    flag_value(reports.last().expect("a done"), "--out")
}

fn state(report: &[String]) -> Option<&str> {
    report.get(1).map(String::as_str)
}
