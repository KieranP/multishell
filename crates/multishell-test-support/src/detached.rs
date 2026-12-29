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
        .stdin(Stdio::piped());
    let (reader, writer) = io::pipe()?;
    match stderr {
        Stderr::Discarded => command.stderr(Stdio::null()),
        Stderr::WithOutput => command.stderr(writer.try_clone()?),
    };
    command.stdout(writer);
    let mut child = spawn_in_own_session(command)?;
    feed(child.as_mut(), input);
    output_reaping(child.as_mut(), reader)
}

/// Reaped while the output is still read: an inheritor that waits for the child
/// to go, holding the output open, sees one not yet reaped as running.
fn output_reaping(
    child: &mut dyn ChildWrapper,
    reader: impl Read + Send + 'static,
) -> io::Result<String> {
    let output = std::thread::spawn(move || read_all(reader));
    child.wait()?;
    output.join().expect("the output's reader")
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
