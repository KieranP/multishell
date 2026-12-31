//! What a program writes, read from its pipes as it comes or kept until it has exited.

use std::ffi::OsStr;
use std::io;
use std::os::fd::OwnedFd;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::ChildStdout;
use tokio::sync::oneshot;

use crate::launch::{Launch, spawn_detached};
use crate::program_exit::{Child, ProgramExit, wait_for_exit};

/// How long a program's output may keep coming after it exits: past this, a
/// background job it started holds the pipe, and what it says is dropped.
pub const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);

/// What a program run to its end wrote, and how it ended.
#[derive(Debug)]
pub struct ProgramOutput {
    pub exit: ProgramExit,
    pub standard_output: Vec<u8>,
    pub standard_error: Vec<u8>,
}

impl ProgramOutput {
    pub fn succeeded(&self) -> bool {
        self.exit == ProgramExit::Code(0)
    }

    /// Its standard error, trimmed; `None` where that leaves nothing.
    pub fn error_text(&self) -> Option<String> {
        trimmed_text(&self.standard_error)
    }

    /// Its standard error, else its standard output, trimmed.
    pub fn said(&self) -> Option<String> {
        self.error_text()
            .or_else(|| trimmed_text(&self.standard_output))
    }
}

fn trimmed_text(stream: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stream);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Runs a program with no terminal and nothing to read, and collects its output
/// until it exits.
pub async fn run_to_end(launch: &Launch<'_, impl AsRef<OsStr>>) -> io::Result<ProgramOutput> {
    let (program, child) = CapturedProgram::start(launch)?;
    let exit = wait_for_exit(child).await?;
    Ok(program.output(exit).await)
}

type PieceTaker = Box<dyn FnMut(&[u8]) + Send>;

/// Where a program's standard output goes as it comes.
pub enum OutputTo {
    /// Its first bytes, up to so many.
    Memory(usize),
    /// Every piece of it, none kept here.
    Taker(PieceTaker),
}

/// A program's output, read as it comes, so the caller can stop its group
/// before it ends.
pub struct CapturedProgram {
    standard_output: PipeDrain,
    standard_error: PipeDrain,
}

impl CapturedProgram {
    pub fn start(launch: &Launch<'_, impl AsRef<OsStr>>) -> io::Result<(CapturedProgram, Child)> {
        CapturedProgram::start_to(launch, OutputTo::Memory(usize::MAX), usize::MAX)
    }

    /// Reads both streams to their ends whatever is kept of them, so the program
    /// is never held up writing.
    pub(crate) fn start_to(
        launch: &Launch<'_, impl AsRef<OsStr>>,
        output: OutputTo,
        errors_kept: usize,
    ) -> io::Result<(CapturedProgram, Child)> {
        let mut child = spawn_detached(launch, Stdio::null(), Stdio::piped(), Stdio::piped())?;
        let standard_output = child.handle.stdout().take();
        let program = CapturedProgram {
            standard_output: match output {
                OutputTo::Memory(kept) => PipeDrain::start(standard_output, kept),
                OutputTo::Taker(take) => {
                    PipeDrain::handing_to(standard_output, Arc::default(), take)
                }
            },
            standard_error: PipeDrain::start(child.handle.stderr().take(), errors_kept),
        };
        Ok((program, child))
    }

    /// What it wrote, once it has exited.
    pub async fn output(self, exit: ProgramExit) -> ProgramOutput {
        let (standard_output, standard_error) = tokio::join!(
            self.standard_output.collected(),
            self.standard_error.collected()
        );
        ProgramOutput {
            exit,
            standard_output,
            standard_error,
        }
    }
}

/// A program whose standard output the caller reads as it comes, so it can
/// stop the group once it has read enough; its standard error is kept.
pub struct StreamedProgram {
    standard_error: PipeDrain,
}

impl StreamedProgram {
    pub fn start(
        launch: &Launch<'_, impl AsRef<OsStr>>,
    ) -> io::Result<(StreamedProgram, ChildStdout, Child)> {
        let mut child = spawn_detached(launch, Stdio::null(), Stdio::piped(), Stdio::piped())?;
        let standard_output = child.handle.stdout().take();
        let standard_output = standard_output.ok_or(io::ErrorKind::BrokenPipe)?;
        let program = StreamedProgram {
            standard_error: PipeDrain::start(child.handle.stderr().take(), usize::MAX),
        };
        Ok((program, standard_output, child))
    }

    /// What it wrote to its standard error, once it has exited.
    pub async fn standard_error(self) -> Vec<u8> {
        self.standard_error.collected().await
    }
}

/// A program talked to over its standard input and output, as ssh is; what it
/// says on its standard error is kept for when it fails.
pub struct PipedProgram {
    standard_error: PipeDrain,
}

/// The ends the caller keeps: what the program reads, and what it writes.
pub struct ProgramPipes {
    pub input: OwnedFd,
    pub output: OwnedFd,
}

impl PipedProgram {
    pub fn start(launch: &Launch<'_>) -> io::Result<(PipedProgram, ProgramPipes, Child)> {
        let (input_reader, input_writer) = io::pipe()?;
        let (output_reader, output_writer) = io::pipe()?;
        let mut child = spawn_detached(
            launch,
            Stdio::from(input_reader),
            Stdio::from(output_writer),
            Stdio::piped(),
        )?;
        let program = PipedProgram {
            standard_error: PipeDrain::start(child.handle.stderr().take(), usize::MAX),
        };
        let pipes = ProgramPipes {
            input: OwnedFd::from(input_writer),
            output: OwnedFd::from(output_reader),
        };
        Ok((program, pipes, child))
    }

    /// As `ProgramOutput::error_text`, once it has exited.
    pub async fn error_text(self) -> Option<String> {
        trimmed_text(&self.standard_error.collected().await)
    }
}

/// One pipe read on a task until it closes, what comes once collected or dropped
/// thrown away: closed early, it kills with SIGPIPE a server left running.
struct PipeDrain {
    bytes: Arc<Mutex<Vec<u8>>>,
    program_exited: oneshot::Sender<()>,
    all_taken: oneshot::Receiver<()>,
}

impl PipeDrain {
    /// `None`, for a stream that was not piped, reads as nothing written.
    fn start(reader: Option<impl AsyncRead + Unpin + Send + 'static>, kept: usize) -> PipeDrain {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        PipeDrain::handing_to(reader, bytes, move |piece| {
            let mut bytes = sink.lock().unwrap_or_else(PoisonError::into_inner);
            let room = kept.saturating_sub(bytes.len());
            bytes.extend_from_slice(piece.get(..room).unwrap_or(piece));
        })
    }

    fn handing_to(
        reader: Option<impl AsyncRead + Unpin + Send + 'static>,
        bytes: Arc<Mutex<Vec<u8>>>,
        take: impl FnMut(&[u8]) + Send + 'static,
    ) -> PipeDrain {
        let (program_exited, exit_heard) = oneshot::channel();
        let (say_all_taken, all_taken) = oneshot::channel();
        tokio::spawn(async move {
            let Some(mut reader) = reader else {
                return;
            };
            let taking_ends = async {
                if exit_heard.await.is_ok() {
                    tokio::time::sleep(OUTPUT_GRACE_AFTER_EXIT).await;
                }
            };
            tokio::select! {
                // A stall past the grace leaves both ready, and what is in the pipe came in time.
                biased;
                () = read_into(&mut reader, take) => return,
                () = taking_ends => {}
            }
            let _nobody_waits = say_all_taken.send(());
            read_into(reader, |_| {}).await;
        });
        PipeDrain {
            bytes,
            program_exited,
            all_taken,
        }
    }

    async fn collected(self) -> Vec<u8> {
        let _ended_already = self.program_exited.send(());
        let _pipe_closed = self.all_taken.await;
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

async fn read_into(mut reader: impl AsyncRead + Unpin, mut take: impl FnMut(&[u8])) {
    let mut chunk = [0; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => return,
            Ok(count) => take(chunk.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_test_support::wait::poll_until;
    use rustix::process::{WaitId, WaitIdOptions, waitid};

    use super::*;
    use crate::process_group::{kill_group, process_id};

    fn output_of(standard_error: &str, standard_output: &str) -> ProgramOutput {
        ProgramOutput {
            exit: ProgramExit::Code(1),
            standard_output: standard_output.into(),
            standard_error: standard_error.into(),
        }
    }

    #[test]
    fn a_program_said_its_errors_trimmed_before_its_output() {
        let output = output_of("\n fatal: no \n", "a list\n");
        assert_eq!(output.said().as_deref(), Some("fatal: no"));
        assert_eq!(output.error_text().as_deref(), Some("fatal: no"));
    }

    #[test]
    fn a_program_with_blank_errors_said_its_output_but_has_no_error_text() {
        let output = output_of(" \n", "a list\n");
        assert_eq!(output.said().as_deref(), Some("a list"));
        assert_eq!(output.error_text(), None);
    }

    #[test]
    fn a_program_that_wrote_only_blanks_said_nothing() {
        assert_eq!(output_of("\n", " \n").said(), None);
    }

    #[tokio::test]
    async fn a_recorded_program_still_gives_its_output_and_how_it_ended() {
        let _recording = crate::run_recording::RunRecording::start();
        let launch = Launch {
            recorded_name: Some("sh".to_owned()),
            ..Launch::new(
                Path::new("/bin/sh"),
                &["-c", "printf out; exit 3"],
                Path::new("/"),
            )
        };
        let (program, child) = CapturedProgram::start(&launch).unwrap();
        assert!(child.run.is_some());

        let exit = wait_for_exit(child).await.unwrap();

        assert_eq!(exit, ProgramExit::Code(3));
        assert_eq!(program.output(exit).await.standard_output, b"out");
    }

    #[tokio::test]
    async fn what_a_program_wrote_is_kept_though_the_grace_after_its_exit_passed_in_a_stall() {
        let launch = Launch::new(Path::new("/bin/sh"), &["-c", "printf out"], Path::new("/"));
        for _ in 0..8 {
            let (program, child) = CapturedProgram::start(&launch).unwrap();
            assert!(poll_until(Duration::from_secs(10), || has_exited(
                child.pid
            )));
            let exit = wait_for_exit(child).await.unwrap();

            let stall_once_the_grace_began = async {
                tokio::spawn(async { std::thread::sleep(OUTPUT_GRACE_AFTER_EXIT * 2) });
            };
            let (output, ()) = tokio::join!(program.output(exit), stall_once_the_grace_began);

            assert_eq!(output.standard_output, b"out");
        }
    }

    #[tokio::test]
    async fn a_program_that_left_others_writing_without_end_is_done_once_its_grace_is_over() {
        let launch = Launch::new(
            Path::new("/bin/sh"),
            &["-c", "for each in 1 2 3 4; do yes & done; exit 0"],
            Path::new("/"),
        );
        let kept = OutputTo::Memory(1024);
        let (program, child) = CapturedProgram::start_to(&launch, kept, 1024).unwrap();
        let pid = child.pid;
        let exit = wait_for_exit(child).await.unwrap();

        let output = tokio::time::timeout(Duration::from_secs(10), program.output(exit)).await;

        kill_group(pid);
        assert_eq!(output.unwrap().standard_output.len(), 1024);
    }

    fn has_exited(pid: i32) -> bool {
        let looking = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(process_id(pid).unwrap()), looking)
            .unwrap()
            .is_some()
    }

    #[tokio::test]
    async fn a_piped_program_let_go_of_still_has_its_errors_read() {
        let scratch = multishell_test_support::scratch::scratch_dir("piped");
        let finished = scratch.path().join("finished");
        let arguments = vec![
            "-c".to_owned(),
            format!("sleep 0.3; echo late >&2; : > '{}'", finished.display()),
        ];
        let launch = Launch::new(Path::new("/bin/sh"), &arguments, scratch.path());
        let (program, _pipes, child) = PipedProgram::start(&launch).unwrap();

        drop(program);
        let exit = wait_for_exit(child).await.unwrap();

        assert_eq!(exit, ProgramExit::Code(0));
        assert!(finished.exists());
    }
}
