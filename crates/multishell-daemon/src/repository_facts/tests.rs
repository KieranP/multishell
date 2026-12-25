use std::collections::HashMap;

use multishell_git::test_repository::{git_for_tests, git_in, repository};
use multishell_test_support::scratch::{scratch_dir, write_script};
use tempfile::TempDir;

use super::*;

/// Stands for every program that could be on the PATH, each start a line of
/// `started`.
const PROGRAM: &str = r#"
echo "${0##*/} $*" >> "${0%/*}/started"
case "$1 $2" in "-G work") echo 'hostname ghe.corp' ;; esac
"#;

struct Machine {
    bin: TempDir,
    environment: Arc<LoginEnvironment>,
    _scratch: TempDir,
    folder: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let bin = scratch_dir("repository-facts");
        for program in ["gh", "circleci", "ssh"] {
            write_script(PROGRAM, &bin.path().join(program)).unwrap();
        }
        let path = bin.path().display().to_string();
        let environment = Arc::new(LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), path)]),
            fallback_reason: None,
        });
        let (scratch, folder) = repository();
        Machine {
            bin,
            environment,
            _scratch: scratch,
            folder,
        }
    }

    fn add_remote(&self, name: &str, url: &str) {
        git_in(&self.folder, &["remote", "add", name, url]);
    }

    fn write(&self, file: &str, contents: &str) {
        std::fs::create_dir_all(self.folder.join(".circleci")).unwrap();
        std::fs::write(self.folder.join(file), contents).unwrap();
    }

    async fn facts_asked(
        &self,
        github: WantsGitHub,
        worktrees: Vec<PathBuf>,
    ) -> Option<RepositoryFacts> {
        let question = RepositoryQuestion {
            folder: self.folder.clone(),
            worktrees,
            github,
        };
        let environment = async { self.environment.clone() };
        RepositoryFacts::answering(&question, &git_for_tests(), environment).await
    }

    async fn facts_wanting(&self, github: WantsGitHub) -> RepositoryFacts {
        self.facts_asked(github, Vec::new()).await.unwrap()
    }

    async fn facts(&self) -> RepositoryFacts {
        self.facts_wanting(WantsGitHub::Yes).await
    }

    fn started(&self) -> String {
        std::fs::read_to_string(self.bin.path().join("started")).unwrap_or_default()
    }
}

#[tokio::test]
async fn a_checkout_says_what_both_tools_would_find_in_it_and_starts_neither() {
    let machine = Machine::new();
    machine.add_remote("origin", "https://github.com/me/app.git");
    machine.add_remote("upstream", "git@work:acme/app.git");
    git_in(
        &machine.folder,
        &["config", "remote.upstream.gh-resolved", "base"],
    );
    machine.write(CONFIGURATION_FILE, "");

    let facts = machine.facts().await;

    let candidates = facts.github.unwrap();
    let github: Vec<_> = candidates
        .iter()
        .map(|it| {
            let repository = &it.repository;
            (
                repository.host.as_str(),
                repository.repository.owner.as_str(),
                it.is_set_default,
            )
        })
        .collect();
    assert_eq!(
        github,
        [("ghe.corp", "acme", true), ("github.com", "me", false)]
    );
    assert_eq!(facts.circleci_slug, Ok("gh/me/app".to_owned()));
    assert!(facts.has_circleci_configuration);
    assert_eq!(facts.remotes.unwrap().len(), 2);
    assert_eq!(machine.started(), "ssh -G work\n");
}

#[tokio::test]
async fn ssh_is_not_asked_where_githubs_repository_is_not_wanted() {
    let machine = Machine::new();
    machine.add_remote("origin", "git@work:acme/app.git");

    let facts = machine.facts_wanting(WantsGitHub::No).await;

    assert_eq!(facts.github, None);
    assert_eq!(machine.started(), "");
}

#[tokio::test]
async fn a_linked_checkout_is_the_project_its_link_names_and_an_unreadable_link_says_so() {
    let machine = Machine::new();
    machine.add_remote("origin", "https://github.com/me/app.git");
    machine.write(LINK_FILE, "project:\n    slug: bb/acme/app\n");
    assert_eq!(
        machine.facts().await.circleci_slug,
        Ok("bb/acme/app".to_owned())
    );

    std::fs::remove_file(machine.folder.join(LINK_FILE)).unwrap();
    std::fs::create_dir(machine.folder.join(LINK_FILE)).unwrap();
    let unreadable = machine.facts().await.circleci_slug;
    assert!(
        matches!(&unreadable, Err(CircleCiSlugFailure::Said(said)) if said.contains(LINK_FILE)),
        "{unreadable:?}"
    );
}

#[tokio::test]
async fn circlecis_file_counts_in_a_worktree_too() {
    let machine = Machine::new();
    let worktree = scratch_dir("repository-facts-worktree");
    let is_configured = async || {
        let worktrees = vec![worktree.path().to_path_buf()];
        let facts = machine.facts_asked(WantsGitHub::No, worktrees).await;
        facts.unwrap().has_circleci_configuration
    };

    assert!(!is_configured().await);
    std::fs::create_dir(worktree.path().join(".circleci")).unwrap();
    std::fs::write(worktree.path().join(CONFIGURATION_FILE), "").unwrap();
    assert!(is_configured().await);
}

#[tokio::test]
async fn a_folder_gone_has_no_facts_and_a_git_that_fails_leaves_the_project_unknown() {
    let machine = Machine::new();
    machine.add_remote("origin", "https://github.com/me/app.git");
    let facts_of = async |git: &Path, folder: &Path| {
        let question = RepositoryQuestion {
            folder: folder.to_path_buf(),
            worktrees: Vec::new(),
            github: WantsGitHub::Yes,
        };
        let environment = async { machine.environment.clone() };
        RepositoryFacts::answering(&question, git, environment).await
    };

    assert_eq!(
        facts_of(&git_for_tests(), &machine.folder.join("gone")).await,
        None
    );
    let unread = facts_of(Path::new("/nowhere/git"), &machine.folder)
        .await
        .unwrap();
    assert_eq!(unread.circleci_slug, Err(CircleCiSlugFailure::NotRun));
    assert_eq!((unread.remotes, unread.github), (None, None));
}

#[tokio::test]
async fn ssh_is_not_asked_of_the_remotes_just_refused_and_is_of_others() {
    let machine = Machine::new();
    machine.add_remote("origin", "git@work:acme/app.git");
    let remotes = machine.facts_wanting(WantsGitHub::No).await.remotes;

    let refused = WantsGitHub::UnlessRemotesAre(remotes.unwrap());
    let of_the_refused = machine.facts_wanting(refused).await;
    let started = machine.started();
    let of_others = machine
        .facts_wanting(WantsGitHub::UnlessRemotesAre(Vec::new()))
        .await;

    assert_eq!(of_the_refused.github, None);
    assert_eq!(started, "");
    let candidates = of_others.github.unwrap();
    assert_eq!(candidates[0].repository.host, "ghe.corp");
}
