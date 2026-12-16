//! What each of several builds costs as a host's daemon: one machine, one
//! client, the same work. Docs/develop/build/helper-builds.md has the readings.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use multishell_daemon::{
    BuildShelf, ChangesSince, Client, FileListingOrder, SessionUpdate, StatusCounting,
    keep_connected,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::fake_host::*;

const ROUNDS: usize = 3;
const OUTPUT_FILE_BYTES: usize = 32 * 1024 * 1024;
const TERMINALS_AT_ONCE: usize = 8;
const REPOSITORY_FOLDERS: usize = 200;
const FILES_PER_FOLDER: usize = 100;
const LISTINGS: usize = 40;
const LISTINGS_AT_ONCE: usize = 4;

/// `name=path` for each, separated by commas.
fn builds_to_compare() -> Vec<(String, PathBuf)> {
    std::env::var("MULTISHELL_BUILDS_TO_COMPARE")
        .expect("MULTISHELL_BUILDS_TO_COMPARE names no builds, as musl=/path,glibc=/path")
        .split(',')
        .map(|build| {
            let (name, path) = build.split_once('=').expect("a build is name=path");
            (name.to_owned(), PathBuf::from(path))
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, of the builds MULTISHELL_BUILDS_TO_COMPARE names"]
async fn what_each_build_costs_as_a_hosts_daemon() {
    let work = tempfile::tempdir().unwrap();
    let output = work.path().join("output.txt");
    std::fs::write(&output, coloured_lines(OUTPUT_FILE_BYTES)).unwrap();
    let repository = work.path().join("repository");
    make_repository(&repository);

    for round in 1..=ROUNDS {
        for (name, build) in builds_to_compare() {
            let fake = FakeHost::new();
            let mut link = keep_connected(fake.host(BuildShelf::new(Some(build), None)));
            let client = connected(&mut link.status, &mut Vec::new()).await;
            let daemon = daemon_process(&client, fake.home.path()).await;
            let reading = |work: &str, started: Instant, before: Use| {
                let after = used_by(daemon);
                println!(
                    "round {round} {name:>6} {work:<22} {:>6.2} s, daemon cpu {:>6.2} s, resident {:>4} MB",
                    started.elapsed().as_secs_f64(),
                    after.processor_seconds - before.processor_seconds,
                    after.resident_megabytes,
                );
            };

            for terminals in [1, TERMINALS_AT_ONCE] {
                let (started, before) = (Instant::now(), used_by(daemon));
                let printing = (0..terminals).map(|_| print_whole(&client, &output));
                all_at_once(printing).await;
                reading(&format!("{terminals} terminals printing"), started, before);
            }
            let (started, before) = (Instant::now(), used_by(daemon));
            for _ in 0..LISTINGS / LISTINGS_AT_ONCE {
                let listing = (0..LISTINGS_AT_ONCE).map(|_| list_files(&client, &repository));
                all_at_once(listing).await;
            }
            reading("listing 20,000 files", started, before);
            stop_daemon(&client).await;
        }
    }
}

async fn all_at_once(tasks: impl Iterator<Item = impl Future<Output = ()> + Send + 'static>) {
    let running: Vec<_> = tasks.map(tokio::spawn).collect();
    for task in running {
        task.await.unwrap();
    }
}

fn coloured_lines(length: usize) -> Vec<u8> {
    let mut lines = Vec::with_capacity(length + 128);
    for number in 0.. {
        if lines.len() >= length {
            break;
        }
        let line = format!(
            "\x1b[3{}m{number:>8}\x1b[0m a line as a build prints them, \x1b[1mbold\x1b[0m and plain, caf\u{e9}\n",
            number % 8
        );
        lines.extend_from_slice(line.as_bytes());
    }
    lines
}

fn make_repository(at: &Path) {
    for folder in 0..REPOSITORY_FOLDERS {
        let folder = at.join(format!("folder-{folder}"));
        std::fs::create_dir_all(&folder).unwrap();
        for file in 0..FILES_PER_FOLDER {
            std::fs::write(folder.join(format!("source-file-{file}.rs")), "one\n").unwrap();
        }
    }
    for arguments in [
        &["init", "-q"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@example.com",
            "commit",
            "-qm",
            "one",
        ],
    ] {
        let status = Command::new("git")
            .current_dir(at)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "{arguments:?}");
    }
}

fn print_whole(client: &Client, file: &Path) -> impl Future<Output = ()> + Send + 'static {
    const END: &[u8] = b"all-printed";
    let client = client.clone();
    let script = format!(
        "cat '{}'; printf 'all-%s' printed; sleep 60",
        file.display()
    );
    async move {
        let session = client
            .open_session(launch("/".as_ref(), &script))
            .await
            .unwrap();
        let mut attachment = client.attach(session).await.unwrap();
        let mut tail = Vec::new();
        while let Some(update) = attachment.updates.recv().await {
            let bytes = match update {
                SessionUpdate::Output(bytes) => bytes,
                SessionUpdate::Snapshot(_) => update.text_for_tests().unwrap().into_bytes(),
                _ => continue,
            };
            tail.extend_from_slice(&bytes);
            if tail.windows(END.len()).any(|it| it == END) {
                break;
            }
            tail.drain(..tail.len().saturating_sub(END.len()));
        }
        client.close_session(session).await.unwrap();
    }
}

fn list_files(client: &Client, repository: &Path) -> impl Future<Output = ()> + Send + 'static {
    let listing = client.list_files(
        repository.to_owned(),
        FileListingOrder {
            since: ChangesSince::Head,
            counting: StatusCounting::default(),
            lists_ignored: true,
        },
    );
    async move {
        let listed = listing.await.unwrap().tracked.len();
        assert_eq!(listed, REPOSITORY_FOLDERS * FILES_PER_FOLDER);
    }
}

/// What the daemon has used so far.
struct Use {
    processor_seconds: f64,
    resident_megabytes: u64,
}

/// A session's first program is the daemon's own child.
async fn daemon_process(client: &Client, home: &Path) -> Pid {
    let told = home.join("daemon-pid");
    let script = format!("echo $PPID > '{}'; printf told.; sleep 60", told.display());
    let session = client.open_session(launch(home, &script)).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "told.").await;
    client.close_session(session).await.unwrap();
    let pid = std::fs::read_to_string(told).unwrap();
    pid.trim().parse().unwrap()
}

fn used_by(daemon: Pid) -> Use {
    let mut system = System::new().unwrap();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[daemon]),
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_cmd(UpdateKind::Always),
    );
    let process = system.process(daemon).expect("the daemon is gone");
    assert_eq!(process.cmd(), ["multishell", "daemon"]);
    Use {
        processor_seconds: process.accumulated_cpu_time() as f64 / 1000.0,
        resident_megabytes: process.memory() / (1024 * 1024),
    }
}
