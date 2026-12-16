//! A page on a service's site as its own tool finds it, for the app to open on
//! the desktop, which need not be this host. See Docs/develop/rust-services.md.

use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use tokio::task::spawn_blocking;

use super::installed_tools::InstalledTools;
use super::readings::ServiceReadFailure;
use super::tool_runner::InstalledTool;
use crate::login_environment::LoginEnvironment;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWebPage {
    /// The newest CI run of `branch`, by its name on the remote.
    CiRun { branch: String },
}

/// What `circleci` looks for on the PATH to open a browser, on macOS then Linux.
const BROWSER_OPENERS: [&str; 5] = [
    "open",
    "xdg-open",
    "x-www-browser",
    "www-browser",
    "wslview",
];
const PRINT_ADDRESS_SCRIPT: &str = "#!/bin/sh\nprintf '%s\\n' \"$1\"\n";
const ADDRESS_STARTS: [&str; 2] = ["https://", "http://"];

/// The address of `page` for the checkout at `folder`.
pub(crate) async fn find_web_page(
    page: &ServiceWebPage,
    folder: &Path,
    environment: &LoginEnvironment,
) -> Result<String, ServiceReadFailure> {
    let environment = environment.clone();
    let prepared = spawn_blocking(move || {
        let printing = PrintingOpeners::new()?;
        let tools = InstalledTools::find(Arc::new(environment));
        Ok::<_, io::Error>((printing, tools))
    });
    let Ok(Ok((printing, tools))) = prepared.await else {
        return Err(ServiceReadFailure::NotRun);
    };
    let ServiceWebPage::CiRun { branch } = page;
    let circleci = tools.circleci().ok_or(ServiceReadFailure::NotRun)?;
    let said = printing
        .used_by(circleci)
        .read(&["run", "open", "--branch", branch], folder)
        .await?;
    address_in(&String::from_utf8_lossy(&said)).ok_or(ServiceReadFailure::UnreadableAnswer)
}

fn address_in(said: &str) -> Option<String> {
    said.split_whitespace()
        .find(|word| ADDRESS_STARTS.iter().any(|start| word.starts_with(start)))
        .map(str::to_owned)
}

/// Stand-ins for the programs that open a browser, which print the address
/// they are given: `circleci` has no flag for printing it.
struct PrintingOpeners(TempDir);

impl PrintingOpeners {
    fn new() -> io::Result<PrintingOpeners> {
        let folder = tempfile::tempdir()?;
        for name in BROWSER_OPENERS {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o700)
                .open(folder.path().join(name))?;
            io::Write::write_all(&mut file, PRINT_ADDRESS_SCRIPT.as_bytes())?;
        }
        Ok(PrintingOpeners(folder))
    }

    /// `tool` finding these before the programs they stand in for.
    fn used_by(&self, tool: &InstalledTool) -> InstalledTool {
        let mut environment = LoginEnvironment::clone(&tool.environment);
        let own = environment.path().unwrap_or_default();
        let path = format!("{}:{own}", self.0.path().display());
        environment.variables.insert("PATH".to_owned(), path);
        InstalledTool {
            environment: Arc::new(environment),
            ..tool.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    const OPENING_CIRCLECI: &str = r#"
[ "$1 $2 $3" = "run open --branch" ] || exit 9
echo "Opening the latest run"
for opener in open xdg-open; do
  "$opener" "https://app.circleci.com/runs/$4?in=$(basename "$PWD")"
done
"#;

    async fn page_of(branch: &str, circleci: Option<&str>) -> Result<String, ServiceReadFailure> {
        let scratch = scratch_dir("service-web-page");
        let folder = scratch.path().join("widgets");
        std::fs::create_dir(&folder).unwrap();
        if let Some(script) = circleci {
            write_script(script, &scratch.path().join("circleci")).unwrap();
        }
        let environment = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([(
                "PATH".to_owned(),
                format!("{}:/usr/bin:/bin", scratch.path().display()),
            )]),
            fallback_reason: None,
        };
        let page = ServiceWebPage::CiRun {
            branch: branch.to_owned(),
        };
        find_web_page(&page, &folder, &environment).await
    }

    #[tokio::test]
    async fn a_runs_page_is_what_circleci_would_have_opened_for_the_branch_in_that_folder() {
        assert_eq!(
            page_of("kp/feat", Some(OPENING_CIRCLECI)).await.as_deref(),
            Ok("https://app.circleci.com/runs/kp/feat?in=widgets")
        );
    }

    #[tokio::test]
    async fn a_page_not_found_says_why() {
        let refused = page_of("feat", Some("echo 'No runs on feat' >&2; exit 1")).await;
        let said_no_address = page_of("feat", Some("echo Opened")).await;

        assert_eq!(
            refused,
            Err(ServiceReadFailure::Said("No runs on feat".to_owned()))
        );
        assert_eq!(said_no_address, Err(ServiceReadFailure::UnreadableAnswer));
        assert_eq!(page_of("feat", None).await, Err(ServiceReadFailure::NotRun));
    }
}
