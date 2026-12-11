use std::io::{self, Read, Write};
use std::process::{Command, Stdio};

use process_wrap::std::{ChildWrapper, CommandWrap, ProcessSession};

/// Where a detached child's stderr goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stderr {
    Discarded,
    WithOutput,
}

/// All a child and its inheritors wrote, run in a session of its own so the
/// test's terminal cannot stop it. `environment` is all it gets.
pub fn detached_output(
    program: &str,
    args: &[&str],
    environment: &[(String, String)],
    input: &str,
    stderr: Stderr,
) -> io::Result<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(environment.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if stderr == Stderr::WithOutput {
        let (reader, writer) = io::pipe()?;
        command.stdout(writer.try_clone()?).stderr(writer);
        let mut child = spawn_in_own_session(command)?;
        feed(child.as_mut(), input);
        let output = read_all(reader)?;
        child.wait()?;
        return Ok(output);
    }
    let mut child = spawn_in_own_session(command)?;
    feed(child.as_mut(), input);
    let output = read_all(child.stdout().take().expect("a piped stdout"))?;
    child.wait()?;
    Ok(output)
}

/// The command, holding the child's ends of its pipes, is gone once this returns.
fn spawn_in_own_session(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    wrapped.spawn()
}

/// On a thread of its own: a shell that stops reading would otherwise hold
/// the write, and a write to one already gone fails rather than kills.
fn feed(child: &mut dyn ChildWrapper, input: &str) {
    let mut stdin = child.stdin().take().expect("a piped stdin");
    let input = input.to_string();
    std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
}

fn read_all(mut reader: impl Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
