use std::os::unix::fs::OpenOptionsExt;

use super::*;

/// Opened to write, so a reader of `fifo` waits until it is dropped. Without
/// `NONBLOCK` the opening itself waits for a reader, and for ever.
fn held_open_once_read(fifo: &Path) -> std::fs::File {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let opened = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(fifo);
        match opened {
            Ok(file) => return file,
            Err(error) if std::time::Instant::now() > deadline => {
                panic!("nothing read the FIFO in time: {error}")
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// A FIFO stands in for a git directory on a stalled mount: reading it waits.
#[test]
fn a_git_directory_that_cannot_be_read_holds_up_no_other_request() {
    let (_scratch, top) = repository();
    let stalled = StalledFile::among_records_of(&top);
    let (answered, answer) = std::sync::mpsc::channel();
    let (stick, is_stuck) = oneshot::channel();
    let project = top;
    let watching = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let client = connect_in_process(DaemonSetup::default()).await.unwrap();
            client.watch_git(order_of(
                &project,
                vec![worktree(&project, "main", true)],
                true,
            ));
            is_stuck.await.unwrap();
            let kind = client.folder_kind(project.clone()).await;
            answered.send(kind.is_ok()).unwrap();
        });
        // A later read of the FIFO blocks again, and dropping the runtime would wait on it.
        runtime.shutdown_background();
    });

    let held_open = held_open_once_read(&stalled.0);
    stick.send(()).unwrap();
    let got = answer.recv_timeout(Duration::from_secs(10));
    drop(held_open);
    watching.join().unwrap();

    assert_eq!(got, Ok(true));
}

/// A FIFO stands in for a file on a mount that has stopped answering: reading it waits until this
/// goes, as the runtime waits on the thread that reads.
struct StalledFile(PathBuf);

impl StalledFile {
    fn at(path: PathBuf) -> StalledFile {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        StalledFile(path)
    }

    fn among_records_of(top: &Path) -> StalledFile {
        StalledFile::at(top.join(".git/worktrees/stuck/locked"))
    }
}

impl Drop for StalledFile {
    fn drop(&mut self) {
        let let_go = self.0.with_extension("let-go");
        if std::fs::rename(&self.0, &let_go).is_err() {
            return;
        }
        // A reader just woken can miss the end of one writer, so one comes after another until
        // opening the FIFO is refused, no reader being left.
        while std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(&let_go)
            .is_ok()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _already_gone = std::fs::remove_file(&let_go);
    }
}

fn order_of_both(first: &Path, second: &Path) -> GitWatchOrder {
    let mut order = order_of(first, vec![worktree(first, "main", true)], true);
    let second = order_of(second, vec![worktree(second, "main", true)], true);
    order.projects.extend(second.projects);
    order
}

#[tokio::test]
async fn a_project_not_answering_at_its_first_look_leaves_another_projects_state_moving() {
    let (_stalled_scratch, stalled) = repository();
    let (_scratch, answering) = repository();
    let _stall = StalledFile::among_records_of(&stalled);
    let mut watch = watching(order_of_both(&stalled, &answering)).await;
    watch.status_where(&answering, |it| it.untracked == 0).await;

    std::fs::write(answering.join("new.txt"), "a\n").unwrap();

    watch.status_where(&answering, |it| it.untracked == 1).await;
}

#[tokio::test]
async fn a_project_that_stops_answering_holds_its_own_reads_alone_until_it_answers_again() {
    let (_stalled_scratch, stalled) = repository();
    let (_scratch, answering) = repository();
    let mut watch = watching(order_of_both(&stalled, &answering)).await;
    for top in [&stalled, &answering] {
        watch.client.read_status(top.clone()).await.unwrap();
        watch.client.read_branches(top.clone()).await.unwrap();
    }

    let stall = StalledFile::among_records_of(&stalled);
    tokio::time::sleep(Duration::from_secs(1)).await;
    std::fs::write(stalled.join("held.txt"), "a\n").unwrap();
    std::fs::write(answering.join("new.txt"), "a\n").unwrap();

    watch.status_where(&answering, |it| it.untracked == 1).await;
    let is_of_the_stalled = |event: &GitStateEvent| {
        matches!(event, GitStateEvent::Status { worktree, status }
            if *worktree == stalled && status.untracked == 1)
    };
    assert!(
        !watch
            .sees_within(Duration::from_secs(2), is_of_the_stalled)
            .await
    );
    drop(stall);
    watch.status_where(&stalled, |it| it.untracked == 1).await;
}

fn resolve_once_not_stalled(folder: &Path) -> ResolvedFolder {
    let _once_let_go = std::fs::read(folder.join("stalled"));
    resolve_folder(folder)
}

#[tokio::test]
async fn a_worktree_folder_that_does_not_answer_is_not_armed_and_leaves_the_others_read() {
    let (scratch, top) = repository();
    let elsewhere = scratch.path().join("elsewhere");
    let stall = StalledFile::at(elsewhere.join("stalled"));
    let (mut watch, _received) = watch_with_no_order();
    watch.resolve_folder = resolve_once_not_stalled;
    let worktrees = vec![
        worktree(&top, "main", true),
        worktree(&elsewhere, "other", false),
    ];

    watch.apply_order(order_of(&top, worktrees, true));
    while watch.projects[&top].holds_reads() || !watch.rows[&top].is_watched {
        let done = finished_within(&mut watch, PATIENCE).await;
        watch.finish(done.expect("the answering folder was resolved in time"));
    }
    watch.start_due_work();

    let is_read_or_being_read = |folder: &Path| {
        watch.status_log.is_reading(folder) || watch.status_log.next_due(folder).is_some()
    };
    assert!(is_read_or_being_read(&top));
    assert!(!is_read_or_being_read(&elsewhere));
    drop(stall);
    settle(&mut watch).await;
    watch.start_due_work();
    assert!(watch.status_log.is_reading(&elsewhere));
}
