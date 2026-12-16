//! A program run to its end, a time bound or a stop, whichever comes first,
//! its group hung up on then killed when it does not end by itself.

use std::ffi::OsStr;
use std::io;
use std::time::Duration;

use tokio::sync::oneshot;

use crate::process::{CapturedProgram, Launch, OutputTo, ProgramOutput, stop_group, wait_for_exit};
use crate::protocol::SessionExit;

/// What a run keeps of each stream; an agent's answer is far less.
pub(crate) const OUTPUT_KEPT: usize = 1 << 20;

#[derive(Debug)]
pub(crate) enum BoundedEnd {
    Exited(ProgramOutput),
    TimedOut,
    Stopped,
}

/// `stop` only stops where something is sent on it: a sender dropped
/// without sending leaves the run to its end or its bound.
pub(crate) async fn run_bounded(
    launch: &Launch<'_, impl AsRef<OsStr>>,
    bound: Duration,
    stop: Option<oneshot::Receiver<()>>,
) -> io::Result<BoundedEnd> {
    run_bounded_to(launch, bound, stop, OutputTo::Memory(OUTPUT_KEPT)).await
}

pub(crate) async fn run_bounded_to(
    launch: &Launch<'_, impl AsRef<OsStr>>,
    bound: Duration,
    stop: Option<oneshot::Receiver<()>>,
    output: OutputTo,
) -> io::Result<BoundedEnd> {
    let (program, child) = CapturedProgram::start_to(launch, output, OUTPUT_KEPT)?;
    let pid = child.pid;
    let exit = wait_for_exit(child);
    tokio::pin!(exit);
    let stopped = async {
        let was_sent = match stop {
            Some(stop) => stop.await.is_ok(),
            None => false,
        };
        if !was_sent {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        exit = &mut exit => Ok(BoundedEnd::Exited(program.output(exit?).await)),
        () = tokio::time::sleep(bound) => {
            match stop_group(pid, &mut exit).await? {
                // Already on its way out: see Docs/design/architecture.md.
                finished @ SessionExit::Code(0) => {
                    Ok(BoundedEnd::Exited(program.output(finished).await))
                }
                SessionExit::Code(_) | SessionExit::Signal(_) => Ok(BoundedEnd::TimedOut),
            }
        }
        () = stopped => {
            stop_group(pid, &mut exit).await?;
            Ok(BoundedEnd::Stopped)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_test_support::rerun::is_rerun_holding;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn launch<'a>(arguments: &'a [String], directory: &'a Path) -> Launch<'a> {
        Launch {
            program: Path::new("/bin/sh"),
            argument_zero: "sh".into(),
            arguments,
            directory,
            environment: &[],
            removed: &[],
        }
    }

    fn script(text: &str) -> Vec<String> {
        vec!["-c".to_owned(), text.to_owned()]
    }

    #[tokio::test]
    async fn a_program_that_ends_in_time_gives_its_output() {
        let scratch = scratch_dir("bounded");
        let arguments = script("echo said");

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_secs(20),
            None,
        )
        .await
        .unwrap();

        let BoundedEnd::Exited(output) = end else {
            panic!("{end:?}");
        };
        assert_eq!(output.standard_output, b"said\n");
    }

    #[tokio::test]
    async fn a_program_is_given_none_of_what_the_shell_that_launched_the_app_kept() {
        let kept = [("__MISE_SESSION", "launching"), ("MULTISHELL_PORT", "3000")];
        let test = "bounded_run::tests::a_program_is_given_none_of_what_the_shell_that_launched_the_app_kept";
        if !is_rerun_holding(&kept, test) {
            return;
        }
        let scratch = scratch_dir("bounded");
        let arguments = script("echo \"${__MISE_SESSION-none} ${MULTISHELL_PORT-none}\"");

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_secs(20),
            None,
        )
        .await
        .unwrap();

        let BoundedEnd::Exited(output) = end else {
            panic!("{end:?}");
        };
        assert_eq!(output.standard_output, b"none none\n");
    }

    #[tokio::test]
    async fn a_program_past_its_bound_is_said_to_have_timed_out() {
        let scratch = scratch_dir("bounded");
        let arguments = script("sleep 30");

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_millis(200),
            None,
        )
        .await
        .unwrap();

        assert!(matches!(end, BoundedEnd::TimedOut), "{end:?}");
    }

    #[tokio::test]
    async fn a_program_exiting_0_as_its_bound_passes_is_said_to_have_finished() {
        let scratch = scratch_dir("bounded");
        let arguments = script("trap 'echo done; exit 0' HUP; while :; do sleep 0.05; done");

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_secs(1),
            None,
        )
        .await
        .unwrap();

        let BoundedEnd::Exited(output) = end else {
            panic!("{end:?}");
        };
        assert_eq!(output.standard_output, b"done\n");
    }

    #[tokio::test]
    async fn a_stop_ends_the_run_and_a_dropped_stopper_does_not() {
        let scratch = scratch_dir("bounded");
        let sleeping = script("sleep 30");
        let (stop, stopped) = oneshot::channel();
        let sleeping_launch = launch(&sleeping, scratch.path());
        let running = run_bounded(&sleeping_launch, Duration::from_secs(20), Some(stopped));
        stop.send(()).unwrap();
        assert!(matches!(running.await.unwrap(), BoundedEnd::Stopped));

        let quick = script("true");
        let (dropped, never) = oneshot::channel::<()>();
        drop(dropped);
        let end = run_bounded(
            &launch(&quick, scratch.path()),
            Duration::from_secs(20),
            Some(never),
        )
        .await
        .unwrap();
        assert!(matches!(end, BoundedEnd::Exited(_)), "{end:?}");
    }

    #[tokio::test]
    async fn a_child_left_holding_the_output_goes_on_writing_and_none_of_it_is_kept() {
        let scratch = scratch_dir("bounded");
        let (go, wrote, finished) = (
            scratch.path().join("go"),
            scratch.path().join("wrote"),
            scratch.path().join("finished"),
        );
        let arguments = script(&format!(
            "(while [ ! -e '{go}' ]; do sleep 0.05; done; if (echo late); then : > '{wrote}'; fi; : > '{finished}') & echo said",
            go = go.display(),
            wrote = wrote.display(),
            finished = finished.display(),
        ));

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_secs(20),
            None,
        )
        .await
        .unwrap();
        std::fs::write(&go, "").unwrap();
        let waited = tokio::time::timeout(Duration::from_secs(10), async {
            while !finished.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;

        assert!(waited.is_ok(), "the left child never finished");
        assert!(wrote.exists(), "the left child could not write");
        let BoundedEnd::Exited(output) = end else {
            panic!("{end:?}");
        };
        assert_eq!(output.standard_output, b"said\n");
    }

    #[tokio::test]
    async fn output_past_the_cap_is_read_and_not_kept() {
        let scratch = scratch_dir("bounded");
        let arguments = script(&format!("head -c {} /dev/zero", 2 * OUTPUT_KEPT));

        let end = run_bounded(
            &launch(&arguments, scratch.path()),
            Duration::from_secs(20),
            None,
        )
        .await
        .unwrap();

        let BoundedEnd::Exited(output) = end else {
            panic!("{end:?}");
        };
        assert_eq!(output.standard_output.len(), OUTPUT_KEPT);
    }
}
