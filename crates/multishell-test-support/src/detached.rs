use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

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
    // SAFETY: setsid is async-signal-safe, the one call made between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    if stderr == Stderr::WithOutput {
        let (reader, writer) = io::pipe()?;
        command.stdout(writer.try_clone()?).stderr(writer);
        let mut child = command.spawn()?;
        drop(command);
        feed(&mut child, input);
        let output = read_all(reader)?;
        child.wait()?;
        return Ok(output);
    }
    let mut child = command.spawn()?;
    feed(&mut child, input);
    let output = read_all(child.stdout.take().expect("a piped stdout"))?;
    child.wait()?;
    Ok(output)
}

/// On a thread of its own: a shell that stops reading would otherwise hold
/// the write, and a write to one already gone fails rather than kills.
fn feed(child: &mut std::process::Child, input: &str) {
    let mut stdin = child.stdin.take().expect("a piped stdin");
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
