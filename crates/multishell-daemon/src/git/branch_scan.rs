//! Every branch's tip, upstream and last commit, and the default branch, in
//! one `for-each-ref`; what the merge badge and the sidebar's last-commit
//! order start from. See Docs/design/merged-branch.md.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{lines, output_of};

pub(crate) const LOCAL_PREFIX: &str = "refs/heads/";
pub(crate) const REMOTE_PREFIX: &str = "refs/remotes/";
/// The ref a clone records as the remote's default branch.
const ORIGIN_HEAD: &str = "refs/remotes/origin/HEAD";
const REF_QUERY_ATOMS: [&str; 9] = [
    "%(refname)",
    "%(objectname)",
    "%(upstream)",
    "%(upstream:track)",
    "%(symref)",
    "%(committerdate:unix)",
    "%(upstream:remotename)",
    "%(upstream:remoteref)",
    "%(push:remotename)",
];

/// One row of `for-each-ref` over `refs/heads` and `refs/remotes`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BranchRef {
    /// `refs/heads/feat`, `refs/remotes/origin/main`.
    pub(crate) full_name: String,
    pub(crate) tip: String,
    /// The upstream is configured and no longer there: git's `[gone]`.
    pub(crate) is_upstream_gone: bool,
    /// What a symbolic ref, as `refs/remotes/origin/HEAD`, points at.
    pub(crate) symref: Option<String>,
    /// Seconds since the epoch of the commit it points at.
    pub(crate) committed_at: Option<i64>,
    pub(crate) upstream: FollowedRef,
}

/// What git is configured to pull a branch from and push it to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FollowedRef {
    /// `refs/remotes/origin/feat`, whether or not it is still there.
    pub(crate) tracking_ref: Option<String>,
    /// `origin`, or `.` for a branch of this repository.
    pub(crate) remote: Option<String>,
    /// `refs/heads/feat`, as the remote names it.
    pub(crate) remote_ref: Option<String>,
    pub(crate) push_remote: Option<String>,
}

impl BranchRef {
    fn is_local(&self) -> bool {
        self.full_name.starts_with(LOCAL_PREFIX)
    }

    fn is_remote(&self) -> bool {
        self.full_name.starts_with(REMOTE_PREFIX)
    }

    /// `feat`, `origin/main`: `%(refname:lstrip=2)`, never `:short`'s
    /// `heads/feat` where a tag ties.
    fn short_name(&self) -> &str {
        self.full_name
            .strip_prefix(REMOTE_PREFIX)
            .or_else(|| self.full_name.strip_prefix(LOCAL_PREFIX))
            .unwrap_or(&self.full_name)
    }
}

/// Tab separated, as a ref name may hold anything else; a row missing its
/// name or tip is dropped.
pub(crate) fn parse_branch_refs(output: &[u8]) -> Vec<BranchRef> {
    String::from_utf8_lossy(output)
        .split('\n')
        .filter_map(|line| {
            // A trailing \r where git ran with a Windows-configured core.autocrlf.
            let fields: Vec<&str> = line
                .split('\t')
                .map(|it| it.trim_end_matches('\r'))
                .collect();
            let field = |index: usize| fields.get(index).copied().filter(|it| !it.is_empty());
            let (full_name, tip) = (field(0)?, field(1)?);
            let upstream = field(2);
            Some(BranchRef {
                full_name: full_name.to_owned(),
                tip: tip.to_owned(),
                is_upstream_gone: upstream.is_some()
                    && field(3).is_some_and(|track| track.contains("gone")),
                symref: field(4).map(str::to_owned),
                // A date that is not a number costs the date, not the row.
                committed_at: field(5).and_then(|seconds| seconds.parse().ok()),
                upstream: FollowedRef {
                    tracking_ref: upstream.map(str::to_owned),
                    remote: field(6).map(str::to_owned),
                    remote_ref: field(7).map(str::to_owned),
                    push_remote: field(8).map(str::to_owned),
                },
            })
        })
        .collect()
}

/// The ref a project's merges are measured against, and where it points now.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DefaultBranch {
    /// As git prints it short: `origin/main`, `main`, `upstream/trunk`.
    pub short_name: String,
    /// What a worktree sitting on the default branch has as its own branch.
    pub name_without_remote: String,
    pub tip: String,
    /// What git is handed: a tag named `main` or `origin/main` ties with the
    /// short form and wins it.
    pub full_name: String,
}

impl DefaultBranch {
    /// The first candidate `refs` holds. No default means no badge rather
    /// than one measured against a guess.
    pub(crate) fn resolve(
        refs: &[BranchRef],
        override_name: Option<&str>,
        remote_names: &[String],
    ) -> Option<DefaultBranch> {
        let by_name = first_of_each_name(refs);
        let origin_head = by_name.get(ORIGIN_HEAD).and_then(|it| it.symref.clone());
        candidate_refs(override_name, origin_head)
            .into_iter()
            .find_map(|candidate| {
                let found = by_name.get(candidate.as_str())?;
                Some(DefaultBranch {
                    short_name: found.short_name().to_owned(),
                    name_without_remote: name_without_remote(found, remote_names),
                    tip: found.tip.clone(),
                    full_name: found.full_name.clone(),
                })
            })
    }
}

fn first_of_each_name(refs: &[BranchRef]) -> HashMap<&str, &BranchRef> {
    let mut by_name = HashMap::new();
    for reference in refs {
        by_name
            .entry(reference.full_name.as_str())
            .or_insert(reference);
    }
    by_name
}

/// Past the longest remote holding it; detection's candidates are all
/// origin's, so only an override needs the list.
fn name_without_remote(reference: &BranchRef, remote_names: &[String]) -> String {
    let short = reference.short_name();
    if !reference.is_remote() {
        return short.to_owned();
    }
    let remote = remote_names
        .iter()
        .map(String::as_str)
        .chain(["origin"])
        .filter(|remote| short.starts_with(&format!("{remote}/")))
        .max_by_key(|remote| remote.len());
    match remote {
        Some(remote) => short[remote.len() + 1..].to_owned(),
        None => short
            .split_once('/')
            .map_or(short, |(_, branch)| branch)
            .to_owned(),
    }
}

/// In order; a remote-tracking ref beats a local branch of the same name, and
/// an override falls back to no default at all.
pub(crate) fn candidate_refs(
    override_name: Option<&str>,
    origin_head: Option<String>,
) -> Vec<String> {
    let mut refs: Vec<String> = Vec::new();
    let mut add = |reference: String| {
        if !refs.contains(&reference) {
            refs.push(reference);
        }
    };
    if let Some(name) = override_name.map(str::trim).filter(|it| !it.is_empty()) {
        add(format!("{REMOTE_PREFIX}origin/{name}"));
        add(format!("{LOCAL_PREFIX}{name}"));
        add(format!("{REMOTE_PREFIX}{name}"));
        return refs;
    }
    // What the clone recorded as the remote's own default, the only answer
    // that is not a guess.
    if let Some(target) = origin_head.filter(|it| !it.is_empty()) {
        add(target);
    }
    add(format!("{REMOTE_PREFIX}origin/main"));
    add(format!("{REMOTE_PREFIX}origin/master"));
    add(format!("{LOCAL_PREFIX}main"));
    add(format!("{LOCAL_PREFIX}master"));
    refs
}

/// What one `for-each-ref` answers about a project's branches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BranchScan {
    /// Seconds since the epoch, by the name a worktree has as its branch.
    pub(crate) last_commits: HashMap<String, i64>,
    /// Each local branch's tip, by the same name.
    pub(crate) tips: HashMap<String, String>,
    /// Local branches whose upstream is gone from its remote.
    pub(crate) gone_upstreams: HashSet<String>,
    /// `None` for a repository with nothing to measure merges against.
    pub(crate) default_branch: Option<DefaultBranch>,
}

impl BranchScan {
    pub(crate) fn new(
        refs: &[BranchRef],
        override_name: Option<&str>,
        remote_names: &[String],
    ) -> BranchScan {
        let mut scan = BranchScan {
            default_branch: DefaultBranch::resolve(refs, override_name, remote_names),
            ..BranchScan::default()
        };
        for reference in refs.iter().filter(|it| it.is_local()) {
            let name = reference.short_name().to_owned();
            if scan.tips.contains_key(&name) {
                continue;
            }
            if let Some(date) = reference.committed_at {
                scan.last_commits.insert(name.clone(), date);
            }
            if reference.is_upstream_gone {
                scan.gone_upstreams.insert(name.clone());
            }
            scan.tips.insert(name, reference.tip.clone());
        }
        scan
    }
}

/// Every branch with its tip, upstream and date, in one process. `None` is a
/// failed read, not a repository with no branches.
pub(crate) async fn branch_refs(git: &Path, project: &Path) -> Option<Vec<BranchRef>> {
    let format = format!("--format={}", REF_QUERY_ATOMS.join("%09"));
    let arguments = ["for-each-ref", &format, "refs/heads", "refs/remotes"];
    let output = output_of(git, project, &arguments).await.ok()?;
    Some(parse_branch_refs(&output.standard_output))
}

/// The default branch, every local branch and each last commit. `None` is a
/// failed read.
pub(crate) async fn scan_branches(
    git: &Path,
    project: &Path,
    override_name: Option<&str>,
) -> Option<BranchScan> {
    let refs = branch_refs(git, project).await?;
    scan_refs(git, project, &refs, override_name).await
}

/// As `scan_branches`, over refs already read.
pub(crate) async fn scan_refs(
    git: &Path,
    project: &Path,
    refs: &[BranchRef],
    override_name: Option<&str>,
) -> Option<BranchScan> {
    let mut remote_names = Vec::new();
    if may_name_a_slashed_remote(override_name, refs) {
        // Read as none, the base's name would flip for one scan and count as a move.
        let output = output_of(git, project, &["remote"]).await.ok()?;
        remote_names = lines(&output.standard_output);
    }
    Some(BranchScan::new(refs, override_name, &remote_names))
}

/// Only an override taken as `<remote>/<branch>` names a remote other than
/// origin, and with one slash its remote is the part before it.
fn may_name_a_slashed_remote(override_name: Option<&str>, refs: &[BranchRef]) -> bool {
    let Some(name) = override_name.map(str::trim).filter(|it| !it.is_empty()) else {
        return false;
    };
    name.matches('/').count() > 1
        && DefaultBranch::resolve(refs, Some(name), &[])
            .is_some_and(|base| base.full_name == format!("{REMOTE_PREFIX}{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn reference(full_name: &str, tip: &str) -> BranchRef {
        BranchRef {
            full_name: full_name.to_owned(),
            tip: tip.to_owned(),
            ..BranchRef::default()
        }
    }

    #[test]
    fn branch_refs_carry_their_tip_and_whether_their_upstream_is_gone() {
        let refs = parse_branch_refs(
            b"refs/heads/main\tab1\trefs/remotes/origin/main\t\n\
              refs/heads/feat\tcd2\trefs/remotes/origin/feat\t[ahead 1]\t\t1700000000\n\
              refs/heads/squashed\tef3\trefs/remotes/origin/squashed\t[gone]\n\
              refs/heads/local-only\t004\t\t\n\
              refs/remotes/origin/main\tab1\t\t\n\
              refs/remotes/origin/HEAD\tab1\t\t\trefs/remotes/origin/main\n",
        );
        let by_name = first_of_each_name(&refs);

        assert_eq!(refs.len(), 6);
        assert_eq!(
            by_name[ORIGIN_HEAD].symref.as_deref(),
            Some("refs/remotes/origin/main")
        );
        assert_eq!(by_name["refs/heads/main"].symref, None);
        assert_eq!(by_name["refs/heads/feat"].tip, "cd2");
        assert!(!by_name["refs/heads/feat"].is_upstream_gone);
        assert!(by_name["refs/heads/squashed"].is_upstream_gone);
        assert!(!by_name["refs/heads/local-only"].is_upstream_gone);
        assert!(by_name["refs/remotes/origin/main"].is_remote());
        assert_eq!(by_name["refs/heads/feat"].committed_at, Some(1_700_000_000));
        assert_eq!(by_name["refs/heads/main"].committed_at, None);
    }

    #[test]
    fn a_ref_whose_date_is_not_a_number_keeps_the_rest() {
        let refs = parse_branch_refs(b"refs/heads/main\tab1\t\t\t\tMon Jan 1 2024\n");
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].tip, "ab1");
        assert_eq!(refs[0].committed_at, None);
    }

    #[test]
    fn a_row_without_a_name_or_a_tip_is_dropped_and_the_rest_survive() {
        let refs = parse_branch_refs(
            b"refs/heads/main\tab1\t\t\r\nnonsense\n\t\tx\t\nrefs/heads/feat\tcd2\t\t\r\n",
        );
        let names: Vec<&str> = refs.iter().map(|it| it.full_name.as_str()).collect();
        assert_eq!(names, ["refs/heads/main", "refs/heads/feat"]);
        assert_eq!(refs[0].tip, "ab1");
    }

    #[test]
    fn a_branch_name_holding_a_line_separator_is_one_ref() {
        let refs = parse_branch_refs(
            "refs/heads/a\u{2028}b\tab1\t\t\nrefs/heads/main\tcd2\t\t\n".as_bytes(),
        );
        let names: Vec<&str> = refs.iter().map(|it| it.full_name.as_str()).collect();
        assert_eq!(names, ["refs/heads/a\u{2028}b", "refs/heads/main"]);
    }

    #[test]
    fn an_override_is_tried_on_origin_then_locally_and_nothing_else() {
        assert_eq!(
            candidate_refs(Some(" trunk "), Some("refs/remotes/origin/main".to_owned())),
            [
                "refs/remotes/origin/trunk",
                "refs/heads/trunk",
                "refs/remotes/trunk"
            ]
        );
        assert!(
            candidate_refs(Some("upstream/trunk"), None)
                .contains(&"refs/remotes/upstream/trunk".to_owned())
        );
    }

    #[test]
    fn with_no_override_origins_own_default_leads_then_main_and_master() {
        assert_eq!(
            candidate_refs(None, Some("refs/remotes/origin/develop".to_owned())),
            [
                "refs/remotes/origin/develop",
                "refs/remotes/origin/main",
                "refs/remotes/origin/master",
                "refs/heads/main",
                "refs/heads/master"
            ]
        );
        assert_eq!(
            candidate_refs(None, None),
            [
                "refs/remotes/origin/main",
                "refs/remotes/origin/master",
                "refs/heads/main",
                "refs/heads/master"
            ]
        );
    }

    #[test]
    fn the_clones_own_default_is_read_from_the_symbolic_ref_in_the_same_scan() {
        let refs = [
            reference("refs/remotes/origin/main", "a"),
            reference("refs/remotes/origin/trunk", "b"),
            BranchRef {
                symref: Some("refs/remotes/origin/trunk".to_owned()),
                ..reference(ORIGIN_HEAD, "b")
            },
        ];
        let resolved = DefaultBranch::resolve(&refs, None, &[]).unwrap();
        assert_eq!(resolved.short_name, "origin/trunk");
    }

    #[test]
    fn resolving_takes_the_first_candidate_the_repository_actually_has() {
        let refs = [
            reference("refs/heads/main", "local"),
            reference("refs/remotes/origin/main", "remote"),
        ];
        assert_eq!(
            DefaultBranch::resolve(&refs, None, &[]),
            Some(DefaultBranch {
                short_name: "origin/main".to_owned(),
                name_without_remote: "main".to_owned(),
                tip: "remote".to_owned(),
                full_name: "refs/remotes/origin/main".to_owned(),
            })
        );
        let local_only = DefaultBranch::resolve(&refs[..1], None, &[]).unwrap();
        assert_eq!(local_only.short_name, "main");
    }

    #[test]
    fn a_base_with_a_slash_in_its_branch_name_keeps_the_whole_branch_name() {
        let refs = [reference("refs/remotes/origin/team/main", "a")];
        let base = DefaultBranch::resolve(&refs, Some("team/main"), &[]).unwrap();
        assert_eq!(base.name_without_remote, "team/main");
    }

    #[test]
    fn a_base_on_a_remote_named_with_a_slash_is_named_past_the_whole_remote() {
        let refs = [reference("refs/remotes/team/origin/main", "a")];
        let remotes = ["team".to_owned(), "team/origin".to_owned()];
        let base = DefaultBranch::resolve(&refs, Some("team/origin/main"), &remotes).unwrap();
        assert_eq!(base.name_without_remote, "main");
        assert!(may_name_a_slashed_remote(Some("team/origin/main"), &refs));
        assert!(!may_name_a_slashed_remote(Some("team/main"), &refs));
    }

    #[test]
    fn an_override_naming_nothing_leaves_no_default_branch_rather_than_a_guess() {
        let refs = [reference("refs/remotes/origin/main", "a")];
        assert_eq!(DefaultBranch::resolve(&refs, Some("trunk"), &[]), None);
        assert_eq!(DefaultBranch::resolve(&[], None, &[]), None);
    }

    #[tokio::test]
    async fn each_local_branch_carries_its_last_commit_and_tip_by_the_name_a_worktree_has() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "feat/tabs"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "later"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/main", "main"]);

        let scan = scan_branches(&git_for_tests(), &top, None).await.unwrap();

        let names: HashSet<&str> = scan.last_commits.keys().map(String::as_str).collect();
        assert_eq!(names, HashSet::from(["main", "feat/tabs"]));
        assert!(scan.last_commits["main"] <= scan.last_commits["feat/tabs"]);
        assert_eq!(scan.tips["feat/tabs"], git_in(&top, &["rev-parse", "HEAD"]));
        let base = scan.default_branch.unwrap();
        assert_eq!(
            (base.short_name.as_str(), base.name_without_remote.as_str()),
            ("origin/main", "main")
        );
    }
}
