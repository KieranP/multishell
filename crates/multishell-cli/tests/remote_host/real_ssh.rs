//! The same over a real sshd and the builds `make helpers` made, which
//! scripts/linux/ssh-install-check.sh sets up inside the Linux container.

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use multishell_daemon::test_support::{output_until, shell_script_in};
use multishell_daemon::{BuildShelf, RemoteHost, keep_connected};

use crate::fake_host::*;

fn given(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .unwrap_or_else(|| panic!("{variable} is not set; run scripts/linux/ssh-install-check.sh"))
        .into()
}

fn on_the_host(command: &str) -> String {
    let output = Command::new(given("MULTISHELL_CHECK_SSH"))
        .args(["linux-box", command])
        .output()
        .unwrap();
    assert!(output.status.success(), "{command}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn host(builds: BuildShelf) -> RemoteHost {
    RemoteHost {
        destination: "linux-box".to_owned(),
        ssh: given("MULTISHELL_CHECK_SSH"),
        builds,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the sshd scripts/linux/ssh-install-check.sh starts"]
async fn a_real_host_is_given_the_static_build_beside_another_and_told_of_a_missing_one() {
    let static_builds = || BuildShelf::new(None, Some(given("MULTISHELL_CHECK_HELPERS")));
    let count = "ls -d .multishell-server/*/multishell 2>/dev/null | wc -l";
    assert_eq!(on_the_host(count), "0");

    for (shelf, told, builds_then) in [
        (this_build(), "a host with no helper", "1"),
        (static_builds(), "a host with another build's helper", "2"),
    ] {
        let mut seen = Vec::new();
        let started = Instant::now();
        let mut link = keep_connected(host(shelf));
        let client = connected(&mut link.status, &mut seen).await;
        println!("{told}: {seen:?}, connected in {:?}", started.elapsed());
        assert!(seen.contains(&"installing".to_owned()), "{seen:?}");
        assert_eq!(on_the_host(count), builds_then);
        let session = client
            .open_session(shell_script_in(
                "/home/dev".as_ref(),
                "printf 'from:%s.' \"$USER\"; sleep 5",
            ))
            .await
            .unwrap();
        let mut attachment = client.attach(session).await.unwrap();
        output_until(&mut attachment.updates, "from:").await;
        stop_daemon(&client).await;
    }

    let mut seen = Vec::new();
    let started = Instant::now();
    let mut link = keep_connected(host(static_builds()));
    let client = connected(&mut link.status, &mut seen).await;
    println!(
        "a host with this helper: {seen:?}, connected in {:?}",
        started.elapsed()
    );
    assert!(!seen.contains(&"installing".to_owned()), "{seen:?}");
    stop_daemon(&client).await;

    let file = std::env::consts::ARCH;
    let sent = given("MULTISHELL_CHECK_HELPERS").join(format!("multishell-linux-{file}"));
    let mode = std::fs::metadata(&sent).unwrap().permissions().mode();
    assert_ne!(mode & 0o100, 0);
    let digest = Command::new("sha256sum").arg(&sent).output().unwrap();
    let digest = String::from_utf8(digest.stdout).unwrap();
    let build = format!(".multishell-server/{}", &digest[..16]);
    assert_eq!(on_the_host(&format!("stat -c %a {build}")), "700");
    let copied = on_the_host(&format!("sha256sum < {build}/multishell"));
    assert_eq!(copied[..64], digest[..64]);

    let reason = unreachable_reason(&mut keep_connected(host(BuildShelf::default())).status).await;
    println!("a host with no build for it: {reason}");
    assert_eq!(
        reason,
        format!("this app has no build of multishell for linux-{file}")
    );
}
