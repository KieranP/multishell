//! `debug tools`, the View menu's item; `debug samples`, `memory`, `git` and `mark`, what
//! they measured; `debug screenshot`, drawn by the app and written
//! here, so the app never writes a path a request names; `debug notifications`;
//! `debug report`, a state as a hook sends it; and `debug services`, answers in
//! place of `gh` and `circleci`.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use multishell_daemon::control::{
    ControlRefusal, ControlRequest, ReportedState, SessionStateReport,
};

use super::DEBUG;
use super::debug_log::run_log;
use crate::Environment;
use crate::arguments::{absolute_path, positionals, tab_or_pane_id};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout, output, refused};
use crate::json_output::print_json;
use crate::reports::state_list;
use crate::usage_error::{Failure, Outcome, UsageError};

/// /tmp is shared, so a name already there is passed over; past this many the
/// write gives up.
const MOST_NAME_ATTEMPTS: u32 = 100;
/// The Swift helper's other options of `debug samples`.
const LATER_SAMPLES_OPTIONS: [&str; 3] = ["--follow", "--count", "--summary"];
/// What `debug git` prints unless told.
const RUNS_PRINTED: usize = 20;

pub(super) fn run_debug(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments.split_first() {
        Some((subcommand, rest)) if subcommand == "screenshot" => run_screenshot(rest, environment),
        Some((subcommand, rest)) if subcommand == "report" => run_report(rest, environment),
        Some((subcommand, [switch])) if subcommand == "tools" && switch == "on" => ask(
            &ControlRequest::SetDebugTools { enabled: true },
            environment,
        ),
        Some((subcommand, [switch])) if subcommand == "tools" && switch == "off" => ask(
            &ControlRequest::SetDebugTools { enabled: false },
            environment,
        ),
        Some((subcommand, [word])) if subcommand == "info" && word == "show" => {
            ask(&ControlRequest::SetDebugInfo { shown: true }, environment)
        }
        Some((subcommand, [word])) if subcommand == "info" && word == "hide" => {
            ask(&ControlRequest::SetDebugInfo { shown: false }, environment)
        }
        Some((subcommand, rest)) if subcommand == "samples" => {
            ask(&samples_request(rest)?, environment)
        }
        // Answered once the projects in view are read through it, however long.
        Some((subcommand, rest)) if subcommand == "services" => {
            ask_without_timeout(&services_request(rest)?, environment)
        }
        Some((subcommand, [])) if subcommand == "memory" => {
            ask(&ControlRequest::DebugMemory {}, environment)
        }
        Some((subcommand, rest)) if subcommand == "git" => {
            let options = CommandOptions::parse(rest, &["last"], &[], DEBUG)?;
            let last = options.count("last")?.unwrap_or(RUNS_PRINTED);
            ask(&ControlRequest::DebugGitRuns { last }, environment)
        }
        Some((subcommand, [name])) if subcommand == "mark" => ask(
            &ControlRequest::MarkDebugSample { name: name.clone() },
            environment,
        ),
        Some((subcommand, rest)) if subcommand == "log" => run_log(rest, environment),
        Some((subcommand, [])) if subcommand == "notifications" => {
            ask(&ControlRequest::DebugNotifications {}, environment)
        }
        _ => Err(UsageError::new(
            "debug needs one of: tools, info, samples, memory, notifications, git, mark, \
             report, screenshot, log, services",
            DEBUG,
        )
        .into()),
    }
}

/// A usage error, as a typo is, so a script sees exit 2 either way.
pub(super) fn not_in_this_build(words: &str) -> UsageError {
    let says = format!("{DEBUG} {words} is not in this build of Multishell yet");
    UsageError::without_topic(says)
}

fn samples_request(arguments: &[String]) -> Result<ControlRequest, UsageError> {
    let later = arguments
        .iter()
        .find(|word| LATER_SAMPLES_OPTIONS.contains(&word.as_str()));
    if let Some(later) = later {
        return Err(not_in_this_build(&format!("samples {later}")));
    }
    let options = CommandOptions::parse(arguments, &["last"], &[], DEBUG)?;
    Ok(ControlRequest::DebugSamples {
        last: options.count("last")?.unwrap_or(1),
    })
}

/// The stand-in goes as text, the app reading it, so its fields stay the app's.
fn services_request(arguments: &[String]) -> Result<ControlRequest, Failure> {
    let json = match arguments {
        [subcommand, source] if subcommand == "stand-in" => Some(stand_in_text(source)?),
        [subcommand] if subcommand == "clear" => None,
        _ => {
            let needs = "debug services needs: stand-in FILE, stand-in - or clear";
            return Err(UsageError::new(needs, DEBUG).into());
        }
    };
    Ok(ControlRequest::StandInServices { json })
}

fn stand_in_text(source: &str) -> Result<String, Failure> {
    if source != "-" && source.starts_with('-') {
        let takes = "debug services stand-in takes a FILE, or - for standard input";
        return Err(UsageError::new(takes, DEBUG).into());
    }
    let mut bytes = Vec::new();
    let read = match source {
        "-" => io::stdin().read_to_end(&mut bytes).map(|_| bytes),
        path => std::fs::read(absolute_path(path)),
    };
    let bytes = read.map_err(|error| Failure::Said(format!("reading {source}: {error}")))?;
    String::from_utf8(bytes)
        .map_err(|_| UsageError::new("the stand-in is not UTF-8 text", DEBUG).into())
}

/// Through the app's own handling of a hook's report, so the dot, banner
/// and board follow; prints the pane as it then is.
fn run_report(arguments: &[String], environment: &Environment) -> Outcome {
    ask(&report_request(arguments)?, environment)
}

fn report_request(arguments: &[String]) -> Result<ControlRequest, UsageError> {
    let (words, option_words) = positionals(arguments);
    let [pane, state] = words.as_slice() else {
        return Err(report_needs());
    };
    let state = ReportedState::from_word(state).ok_or_else(report_needs)?;
    let options = CommandOptions::parse(&option_words, &["agent", "message"], &[], DEBUG)?;
    Ok(ControlRequest::ReportPaneState {
        report: Box::new(SessionStateReport {
            session: Some(tab_or_pane_id(pane, DEBUG)?),
            message: options.get("message").map(str::to_owned),
            agent_id: options.get("agent").map(str::to_owned),
            ..SessionStateReport::new(state)
        }),
    })
}

fn report_needs() -> UsageError {
    UsageError::new(
        format!("debug report needs PANE_ID and one of: {}", state_list()),
        DEBUG,
    )
}

fn run_screenshot(arguments: &[String], environment: &Environment) -> Outcome {
    let (words, option_words) = positionals(arguments);
    if words.len() > 1 {
        return Err(UsageError::new("debug screenshot takes one FILE at most", DEBUG).into());
    }
    let options = CommandOptions::parse(&option_words, &["pane"], &["settings"], DEBUG)?;
    if options.has("settings") && options.get("pane").is_some() {
        let both = "debug screenshot takes --pane or --settings, not both";
        return Err(UsageError::new(both, DEBUG).into());
    }
    let pane = options
        .get("pane")
        .map(|id| tab_or_pane_id(id, DEBUG))
        .transpose()?;
    let request = if options.has("settings") {
        ControlRequest::SettingsScreenshot {}
    } else {
        ControlRequest::Screenshot { pane }
    };
    let encoded = output(&request, environment)?.unwrap_or_default();
    let image = STANDARD
        .decode(encoded.trim())
        .ok()
        .filter(|image| !image.is_empty())
        .ok_or_else(|| refused(&ControlRefusal::ScreenshotFailed {}))?;
    let file = words.first().map(|path| absolute_path(path));
    let written = write_screenshot(&image, file.as_deref(), SystemTime::now())
        .map_err(|error| Failure::Said(format!("writing the screenshot: {error}")))?;
    print_json(&serde_json::json!({ "path": written.display().to_string() }))?;
    Ok(0)
}

/// `None` is a new file under /tmp, named for `now`.
fn write_screenshot(image: &[u8], path: Option<&Path>, now: SystemTime) -> io::Result<PathBuf> {
    if let Some(path) = path {
        std::fs::write(path, image)?;
        return Ok(path.to_owned());
    }
    let stem = format!("/tmp/multishell-screenshot-{}", local_timestamp(now));
    for attempt in 0..MOST_NAME_ATTEMPTS {
        let suffix = if attempt == 0 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let file = PathBuf::from(format!("{stem}{suffix}.png"));
        // Exclusive, so neither a file nor a link planted at the name is written through.
        match OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut opened) => {
                opened.write_all(image)?;
                return Ok(file);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// `yyyyMMdd-HHmmss-SSS` in local time, so screenshots in a row keep apart.
fn local_timestamp(now: SystemTime) -> String {
    let local = jiff::Timestamp::try_from(now)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned(jiff::tz::TimeZone::system());
    local.strftime("%Y%m%d-%H%M%S-%3f").to_string()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_screenshot_under_tmp_never_writes_through_a_name_already_there() {
        let moment = SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 365);
        let planted = write_screenshot(&[0], None, moment).unwrap();
        let target = tempfile::NamedTempFile::new_in("/tmp").unwrap();
        std::fs::write(target.path(), [9]).unwrap();
        std::fs::remove_file(&planted).unwrap();
        std::os::unix::fs::symlink(target.path(), &planted).unwrap();

        let written = write_screenshot(&[1, 2, 3], None, moment).unwrap();

        let _ = std::fs::remove_file(&planted);
        let read = std::fs::read(&written);
        let _ = std::fs::remove_file(&written);
        assert_eq!(std::fs::read(target.path()).unwrap(), [9]);
        assert_ne!(written, planted);
        assert_eq!(read.unwrap(), [1, 2, 3]);
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_report_names_the_pane_its_state_and_what_the_options_add() {
        let id = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";
        let request = report_request(&words(&format!(
            "{id} error --agent claude --message failed"
        )))
        .unwrap();
        let ControlRequest::ReportPaneState { report } = request else {
            panic!("{request:?}");
        };
        assert_eq!(report.state, ReportedState::Error);
        assert_eq!(report.session.unwrap().to_string().to_uppercase(), id);
        assert_eq!(report.agent_id.as_deref(), Some("claude"));
        assert_eq!(report.message.as_deref(), Some("failed"));
    }

    #[test]
    fn debug_with_no_subcommand_lists_every_one_the_swift_helper_did() {
        let Err(Failure::Usage(error)) = run_debug(&[], &Environment::new()) else {
            panic!("no usage error");
        };
        assert_eq!(
            error.message,
            "debug needs one of: tools, info, samples, memory, notifications, git, mark, \
             report, screenshot, log, services"
        );
    }

    #[test]
    fn a_report_without_a_known_state_lists_the_states() {
        let error =
            report_request(&words("E621E1F8-C36C-495A-93FC-0C247A3E6E5F busy")).unwrap_err();
        assert_eq!(
            error.message,
            "debug report needs PANE_ID and one of: idle, running, attention, done, error"
        );
        assert!(report_request(&[]).is_err());
    }

    #[test]
    fn the_timestamp_reads_year_to_millisecond() {
        let moment = SystemTime::UNIX_EPOCH + Duration::from_millis(1_234);
        let stamp = local_timestamp(moment);
        assert_eq!(stamp.len(), "yyyyMMdd-HHmmss-SSS".len(), "{stamp}");
        assert!(stamp.ends_with("-234"), "{stamp}");
    }
}
