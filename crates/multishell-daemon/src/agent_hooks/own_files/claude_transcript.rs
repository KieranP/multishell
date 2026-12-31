//! What Claude's transcript tells a hook: a task's notice still queued at a
//! Stop, which starts a turn, and a question waiting on the user.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use serde_json::{Map, Value};

use crate::agent_hooks::json::{object_of, text_field};

/// Far more than a turn writes, and a read of a few milliseconds where a
/// whole transcript runs to 23 MB.
const TAIL_BYTES: u64 = 4 << 20;
const QUESTION_TOOL_NAME: &str = "AskUserQuestion";
const TOOL_USE_MARKER: &str = "\"tool_use\"";
const TOOL_RESULT_MARKER: &str = "\"tool_result\"";
const NOTICE_OPENING: &str = "<task-notification>";
const STOP_SUMMARY: &str = "stop_hook_summary";

/// The whole lines in the last `TAIL_BYTES` of the file, `None` where it
/// cannot be read.
fn tail(path: &str) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let end = file.seek(SeekFrom::End(0)).ok()?;
    let start = end.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    if start > 0 {
        drop_cut_line(&mut data);
    }
    Some(data)
}

fn drop_cut_line(data: &mut Vec<u8>) {
    let line_end = data.iter().position(|&byte| byte == b'\n');
    data.drain(..line_end.map_or(data.len(), |end| end + 1));
}

fn lines_of(data: &[u8]) -> impl DoubleEndedIterator<Item = &[u8]> {
    data.split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
}

fn block_kind(block: &Value) -> Option<&str> {
    block.get("type").and_then(Value::as_str)
}

fn contains(line: &[u8], marker: &str) -> bool {
    line.windows(marker.len())
        .any(|window| window == marker.as_bytes())
}

fn entry(line: &[u8]) -> Option<Map<String, Value>> {
    object_of(serde_json::from_slice(line).ok()?)
}

/// `false` where the file cannot be read, so the Stop is taken at its word.
pub(crate) fn turn_follows_at(path: &str) -> bool {
    tail(path).is_some_and(|data| turn_follows(&data))
}

/// A notice queued since the last Stop and neither taken off the queue nor
/// handed to the model; by timestamp, the file's order not being time's.
fn turn_follows(data: &[u8]) -> bool {
    let mut last_stop = String::new();
    let mut queued: HashMap<String, String> = HashMap::new();
    let mut delivered: HashMap<String, String> = HashMap::new();
    for line in lines_of(data) {
        if !contains(line, NOTICE_OPENING) && !contains(line, STOP_SUMMARY) {
            continue;
        }
        let Some(entry) = entry(line) else { continue };
        let Some(time) = text_field(&entry, "timestamp") else {
            continue;
        };
        let text = |key: &str| text_field(&entry, key);
        if text("type") == Some("system") && text("subtype") == Some(STOP_SUMMARY) {
            last_stop = last_stop.max(time.to_owned());
        } else if let Some((id, is_queued)) = notice(&entry) {
            let times = if is_queued {
                &mut queued
            } else {
                &mut delivered
            };
            let latest = times.entry(id).or_default();
            if time > latest.as_str() {
                time.clone_into(latest);
            }
        }
    }
    queued.iter().any(|(id, time)| {
        *time > last_stop && delivered.get(id).map_or("", String::as_str) < time.as_str()
    })
}

/// The task a notice names, and whether this entry queues it rather than
/// takes it off the queue or hands it to the model as a prompt or an aside.
fn notice(entry: &Map<String, Value>) -> Option<(String, bool)> {
    let field = |object: Option<&Value>, key: &str| object?.as_object()?.get(key).cloned();
    let (text, is_queued) = match text_field(entry, "type")? {
        "queue-operation" => match text_field(entry, "operation") {
            Some("enqueue") => (entry.get("content").cloned(), true),
            Some("remove") => (entry.get("content").cloned(), false),
            _ => return None,
        },
        "user" => (field(entry.get("message"), "content"), false),
        "attachment" => (field(entry.get("attachment"), "prompt"), false),
        _ => return None,
    };
    let text = text?;
    let text = text.as_str()?.trim_start();
    if !text.starts_with(NOTICE_OPENING) {
        return None;
    }
    Some((task_id(text)?, is_queued))
}

/// What `<task-id>\s*([^<\s]+)\s*</task-id>` first captures.
fn task_id(text: &str) -> Option<String> {
    const OPEN: &str = "<task-id>";
    const CLOSE: &str = "</task-id>";
    let mut rest = text;
    while let Some((_, after)) = rest.split_once(OPEN) {
        rest = after;
        let (id, ending) = rest.split_at(rest.find('<')?);
        let id = id.trim();
        if ending.starts_with(CLOSE) && !id.is_empty() && !id.contains(char::is_whitespace) {
            return Some(id.to_owned());
        }
    }
    None
}

/// `false` where the file cannot be read: the notification keeps its words.
pub(crate) fn asks_question_at(path: &str) -> bool {
    tail(path).is_some_and(|data| asks_question(&data))
}

/// The last tool call is the question tool and has no result yet. Read from
/// the end, as a tail holds hundreds of tool lines and only the last counts.
fn asks_question(data: &[u8]) -> bool {
    let mut answered: HashSet<String> = HashSet::new();
    for line in lines_of(data).rev() {
        if !contains(line, TOOL_USE_MARKER) && !contains(line, TOOL_RESULT_MARKER) {
            continue;
        }
        let Some(entry) = entry(line) else { continue };
        let Some(content) = entry
            .get("message")
            .and_then(Value::as_object)
            .and_then(|message| message.get("content"))
            .and_then(Value::as_array)
            .filter(|blocks| blocks.iter().all(Value::is_object))
        else {
            continue;
        };
        for block in content {
            if block_kind(block) == Some("tool_result")
                && let Some(id) = block.get("tool_use_id").and_then(Value::as_str)
            {
                answered.insert(id.to_owned());
            }
        }
        let Some(last_call) = content
            .iter()
            .rev()
            .find(|block| block_kind(block) == Some("tool_use"))
        else {
            continue;
        };
        let Some(id) = last_call.get("id").and_then(Value::as_str) else {
            continue;
        };
        return !answered.contains(id)
            && last_call.get("name").and_then(Value::as_str) == Some(QUESTION_TOOL_NAME);
    }
    false
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn notice_text(id: &str) -> String {
        format!("<task-notification>\\n<task-id>{id}</task-id>\\n<status>completed</status>")
    }

    fn queued(id: &str, time: &str) -> String {
        format!(
            r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"{time}","content":"{}"}}"#,
            notice_text(id)
        )
    }

    fn stopped(time: &str) -> String {
        format!(r#"{{"type":"system","subtype":"stop_hook_summary","timestamp":"{time}"}}"#)
    }

    fn lines(lines: &[String]) -> Vec<u8> {
        lines.join("\n").into_bytes()
    }

    fn call(id: &str, name: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"{name}"}}]}}}}"#
        )
    }

    fn result(id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}"}}]}}}}"#
        )
    }

    #[test]
    fn a_notice_queued_since_the_last_stop_and_not_yet_delivered_means_a_turn_follows() {
        let data = lines(&[
            stopped("2026-09-30T10:00:00.000Z"),
            queued("a1", "2026-09-30T10:00:05.000Z"),
        ]);
        assert!(turn_follows(&data));
    }

    #[test]
    fn a_notice_delivered_in_any_of_its_three_ways_means_no_turn_follows() {
        let notice = notice_text("a1");
        let deliveries = [
            format!(
                r#"{{"type":"queue-operation","operation":"remove","timestamp":"2026-09-30T10:00:06.000Z","content":"{notice}"}}"#
            ),
            format!(
                r#"{{"type":"attachment","timestamp":"2026-09-30T10:00:06.000Z","attachment":{{"type":"queued_command","prompt":"{notice}"}}}}"#
            ),
            format!(
                r#"{{"type":"user","timestamp":"2026-09-30T10:00:06.000Z","message":{{"content":"{notice}"}}}}"#
            ),
        ];
        for delivery in deliveries {
            let data = lines(&[queued("a1", "2026-09-30T10:00:05.000Z"), delivery.clone()]);
            assert!(!turn_follows(&data), "{delivery}");
        }
    }

    #[test]
    fn a_notice_queued_before_the_last_stop_is_that_stops_and_not_this_ones() {
        let data = lines(&[
            queued("a1", "2026-09-30T10:00:05.000Z"),
            stopped("2026-09-30T10:00:06.000Z"),
        ]);
        assert!(!turn_follows(&data));
    }

    #[test]
    fn a_notice_quoted_inside_something_else_queues_nothing() {
        let data = lines(&[
            format!(
                r#"{{"type":"assistant","timestamp":"2026-09-30T10:00:05.000Z","message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"echo '{}'"}}}}]}}}}"#,
                notice_text("a1")
            ),
            format!(
                r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-09-30T10:00:05.000Z","content":"see {}"}}"#,
                notice_text("a2")
            ),
        ]);
        assert!(!turn_follows(&data));
    }

    #[test]
    fn a_tail_that_starts_mid_line_is_read_from_the_next_line() {
        let directory = scratch_dir("hooks");
        let file = directory.path().join("session.jsonl");
        let tail_of = |text: &str| {
            std::fs::write(&file, text).unwrap();
            tail(file.to_str().unwrap()).unwrap()
        };
        let long = "x".repeat(TAIL_BYTES as usize);
        assert_eq!(tail_of("first\nlast"), b"first\nlast");
        assert_eq!(tail_of(&format!("{long}\nnext\nlast")), b"next\nlast");
        assert_eq!(tail_of(&format!("{long}x")), b"");
    }

    #[test]
    fn a_file_is_read_from_its_tail_and_a_missing_one_says_nothing() {
        let directory = scratch_dir("hooks");
        let file = directory.path().join("session.jsonl");
        let filler = format!(
            r#"{{"type":"user","message":{{"content":"{}"}}}}"#,
            "x".repeat(TAIL_BYTES as usize)
        );
        std::fs::write(
            &file,
            lines(&[
                stopped("2026-09-30T10:00:09.000Z"),
                filler,
                queued("a1", "2026-09-30T10:00:05.000Z"),
            ]),
        )
        .unwrap();
        assert!(turn_follows_at(file.to_str().unwrap()));
        assert!(!turn_follows_at(
            directory.path().join("none").to_str().unwrap()
        ));
    }

    #[test]
    fn the_task_id_is_the_first_whole_one_between_its_tags() {
        assert_eq!(task_id("<task-id> a1 </task-id>").as_deref(), Some("a1"));
        assert_eq!(
            task_id("<task-id>a b</task-id><task-id>c</task-id>").as_deref(),
            Some("c")
        );
        assert_eq!(task_id("<task-id></task-id>"), None);
    }

    fn asks(lines: &[String]) -> bool {
        asks_question(lines.join("\n").as_bytes())
    }

    #[test]
    fn an_unanswered_question_after_answered_calls_is_still_asked() {
        assert!(asks(&[
            call("t1", "Bash"),
            result("t1"),
            call("t2", "AskUserQuestion")
        ]));
    }

    #[test]
    fn only_the_last_call_counts_though_an_earlier_question_is_unanswered() {
        assert!(!asks(&[call("t1", "AskUserQuestion"), call("t2", "Bash")]));
    }

    #[test]
    fn a_question_answered_or_never_asked_is_not_asked() {
        assert!(!asks(&[call("t1", "AskUserQuestion"), result("t1")]));
        assert!(!asks(&[
            r#"{"type":"user","message":{"content":"hello"}}"#.to_owned()
        ]));
        assert!(!asks(&[]));
    }
}
