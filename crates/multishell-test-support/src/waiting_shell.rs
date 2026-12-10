use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, Stdio};

use crate::shells::shell_environment;

/// A `/bin/sh` blocked on a read, standing in for a program whose pid a test
/// reads. Dropped, it is killed and reaped.
pub struct WaitingShell {
    child: Child,
}

impl WaitingShell {
    pub fn new() -> io::Result<Self> {
        Self::start(None, None)
    }

    pub fn marked(marker: &str) -> io::Result<Self> {
        Self::start(Some(marker), None)
    }

    pub fn backgrounding(job: &str) -> io::Result<Self> {
        Self::start(None, Some(job))
    }

    fn start(marker: Option<&str>, job: Option<&str>) -> io::Result<Self> {
        let read = match job {
            Some(job) => format!("{job} & echo; read line; kill $!"),
            None => "echo; read line".to_string(),
        };
        let script = match marker {
            Some(marker) => format!("{read} # {marker}"),
            None => read,
        };
        let mut child = Command::new("/bin/sh")
            .args(["-c", &script])
            .env_clear()
            .envs(shell_environment())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        // Linux's posix_spawn returns before exec renames the child, so
        // the shell's own first line is what says it is running.
        let mut started = String::new();
        BufReader::new(child.stdout.take().expect("piped")).read_line(&mut started)?;
        Ok(Self { child })
    }

    pub fn pid(&self) -> i32 {
        self.child.id() as i32
    }

    /// Its input closed, so the read returns and the shell exits by itself,
    /// waited for here.
    pub fn finish(mut self) -> io::Result<()> {
        drop(self.child.stdin.take());
        self.child.wait().map(|_| ())
    }
}

impl Drop for WaitingShell {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
