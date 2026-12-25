//! A checkout's CircleCI project as `circleci` works it out: the file that
//! `circleci project link` writes, else the URL of `origin`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::remote_repository::without_login;

/// Beside the configuration, in the project's folder alone.
pub(super) const LINK_FILE: &str = ".circleci/info.yml";

type Slug = String;

/// Why a checkout names no CircleCI project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CircleCiSlugFailure {
    /// What is wrong with its link or `origin`, in `circleci`'s words.
    Said(String),
    /// git could not say what its remotes are.
    NotRun,
}

/// `link` is what `LINK_FILE` holds, where it is there, and `origin_url` that
/// remote's as written. A refusal says what `circleci` would, bar a login.
pub(super) fn project_slug(
    link: Option<&str>,
    origin_url: Option<&str>,
) -> Result<Slug, CircleCiSlugFailure> {
    let slug = match (link, origin_url) {
        (Some(link), _) => linked_slug(link),
        (None, Some(url)) => slug_of_origin(&without_login(url.trim())),
        (None, None) => Err("could not read git remote: remote not found".to_owned()),
    };
    slug.map_err(CircleCiSlugFailure::Said)
}

fn linked_slug(link: &str) -> Result<Slug, String> {
    let id = |section: &str, called: &str| match value_in(link, section, "id") {
        None | Some("") => Ok(None),
        Some(id) => Uuid::parse_str(id)
            .map(Some)
            .map_err(|_| format!("{id} is not a valid {called} ID")),
    };
    let (organization, project) = (id("organization", "org")?, id("project", "project")?);
    let slug = value_in(link, "project", "slug").unwrap_or_default();
    if slug.is_empty() {
        return Err(format!(
            "{LINK_FILE} is missing required 'project.slug' field"
        ));
    }
    let slug = checked_slug(slug)?;
    Ok(match (organization, project) {
        // Its API knows only its own projects by these ids, not GitHub's.
        (Some(organization), Some(project)) if slug.starts_with("circleci/") => {
            format!("circleci/{organization}/{project}")
        }
        _ => slug,
    })
}

fn checked_slug(slug: &str) -> Result<Slug, String> {
    let invalid = || format!("\"{slug}\" is not a valid slug");
    let mut parts = slug.splitn(3, '/');
    let (Some(service), Some(owner), Some(name)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid());
    };
    let (service, is_valid): (&str, fn(&str) -> bool) = match service {
        "circleci" => ("circleci", is_circleci_id),
        "gh" | "github" => ("gh", is_hosted_name),
        "bb" | "bitbucket" => ("bb", is_hosted_name),
        other => return Err(format!("slugs may not start with {other}/")),
    };
    if !is_valid(owner) || !is_valid(name) {
        return Err(invalid());
    }
    if service == "circleci" {
        return match (Uuid::parse_str(owner), Uuid::parse_str(name)) {
            (Ok(owner), Ok(name)) => Ok(format!("{service}/{owner}/{name}")),
            (Err(_), Err(_)) => Ok(format!("{service}/{owner}/{name}")),
            _ => Err("mixing ID encodings in a slug is not permitted".to_owned()),
        };
    }
    Ok(format!("{service}/{owner}/{name}"))
}

fn is_circleci_id(text: &str) -> bool {
    (14..=36).contains(&text.len())
        && text
            .bytes()
            .all(|it| it.is_ascii_alphanumeric() || it == b'-')
}

fn is_hosted_name(text: &str) -> bool {
    let is_allowed = |it: u8| it.is_ascii_alphanumeric() || b"._-".contains(&it);
    !text.is_empty() && text != "." && text != ".." && text.bytes().all(is_allowed)
}

/// An alias is not looked up, and any user but `git` over ssh is not
/// recognised, as in `circleci` itself.
fn slug_of_origin(url: &str) -> Result<Slug, String> {
    let unrecognised = || format!("unrecognised git remote URL format: \"{url}\"");
    let (host, path) = host_and_path(url).ok_or_else(unrecognised)?;
    let (owner, name) = path.split_once('/').ok_or_else(unrecognised)?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    if [host, owner, name].contains(&"") {
        return Err(unrecognised());
    }
    let service = if host.contains("github") {
        "gh"
    } else if host.contains("bitbucket") {
        "bb"
    } else {
        return Err(format!(
            "unsupported VCS host \"{host}\" (expected github.com or bitbucket.org)"
        ));
    };
    Ok(format!("{service}/{owner}/{name}"))
}

fn host_and_path(url: &str) -> Option<(&str, &str)> {
    if let Some(rest) = url.strip_prefix("git@") {
        return rest.split_once(':');
    }
    ["ssh://git@", "https://", "http://"]
        .iter()
        .find_map(|start| url.strip_prefix(start))?
        .split_once('/')
}

/// The value of `key` directly under `section`, in the YAML that `circleci`
/// writes: one block of plain or quoted values for each section.
fn value_in<'a>(yaml: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut is_in_section = false;
    let mut section_indent = None;
    for line in yaml.lines() {
        let entry = line.trim_start();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let indent = line.len() - entry.len();
        let Some((name, value)) = entry.split_once(':') else {
            continue;
        };
        if indent == 0 {
            is_in_section = name.trim_end() == section;
            section_indent = None;
        } else if is_in_section
            && *section_indent.get_or_insert(indent) == indent
            && name.trim_end() == key
        {
            return Some(scalar_in(value.trim()));
        }
    }
    None
}

fn scalar_in(written: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(quoted) = written.strip_prefix(quote) {
            return quoted.split(quote).next().unwrap_or_default();
        }
    }
    if written.starts_with('#') {
        return "";
    }
    written
        .split_once(" #")
        .map_or(written, |(value, _comment)| value.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORGANIZATION: &str = "6f9619ff-8b86-4011-b42d-00c04fc964ff";
    const PROJECT: &str = "0e02b2c3-58cc-4372-a567-0e02b2c3d479";

    fn link(slug: &str) -> String {
        format!(
            "organization:\n    id: {}\n    name: Acme\n\
             project:\n    id: \"{PROJECT}\" # kept through renames\n    \
             slug: {slug}\n    name: app\n",
            ORGANIZATION.to_uppercase()
        )
    }

    fn of_link(link: &str) -> Result<Slug, CircleCiSlugFailure> {
        project_slug(Some(link), Some("git@github.com:me/fork.git"))
    }

    fn said(words: &str) -> Result<Slug, CircleCiSlugFailure> {
        Err(CircleCiSlugFailure::Said(words.to_owned()))
    }

    #[test]
    fn a_linked_project_of_circlecis_own_is_named_by_its_two_ids() {
        assert_eq!(
            of_link(&link("circleci/JbAx9qE4KzR5ym/8LBQGWuGvxTqyn")),
            Ok(format!("circleci/{ORGANIZATION}/{PROJECT}"))
        );
    }

    #[test]
    fn a_linked_project_on_github_is_named_by_its_slug_though_it_has_ids() {
        assert_eq!(
            of_link(&link("github/acme/app")),
            Ok("gh/acme/app".to_owned())
        );
        assert_eq!(
            of_link(&link("'gh/acme/app'")),
            Ok("gh/acme/app".to_owned())
        );
        assert_eq!(
            of_link("project:\n  slug: bitbucket/acme/app\n"),
            Ok("bb/acme/app".to_owned())
        );
    }

    #[test]
    fn a_link_that_cannot_be_read_is_said_to_be_wrong_and_origin_is_not_used() {
        assert_eq!(
            of_link("organization:\n  slug: gh/acme/app\nproject:\n  more:\n    slug: gh/a/b\n"),
            said(".circleci/info.yml is missing required 'project.slug' field")
        );
        assert_eq!(
            of_link("project:\n  id: app\n  slug: gh/acme/app\n"),
            said("app is not a valid project ID")
        );
        for slug in [
            "gh/acme",
            "gh/acme/a b",
            "gh/../app",
            "circleci/short/short",
        ] {
            assert_eq!(
                of_link(&format!("project:\n  slug: {slug}\n")),
                said(&format!("\"{slug}\" is not a valid slug"))
            );
        }
        assert_eq!(
            of_link(&format!(
                "project:\n  slug: circleci/{PROJECT}/8LBQGWuGvxTqyn\n"
            )),
            said("mixing ID encodings in a slug is not permitted")
        );
        assert_eq!(
            of_link("project:\n  slug: gitlab/acme/app\n"),
            said("slugs may not start with gitlab/")
        );
    }

    #[test]
    fn an_unlinked_project_is_the_one_origin_names() {
        for (url, slug) in [
            ("git@github.com:acme/app.git", "gh/acme/app"),
            ("git@github-work:acme/app", "gh/acme/app"),
            ("ssh://git@github.com/acme/app.git", "gh/acme/app"),
            ("https://ci@bitbucket.org/acme/app.git", "bb/acme/app"),
        ] {
            assert_eq!(project_slug(None, Some(url)), Ok(slug.to_owned()), "{url}");
        }
    }

    #[test]
    fn an_origin_circleci_cannot_place_is_said_as_it_would_say_it() {
        assert_eq!(
            project_slug(None, Some("git@work:acme/app.git")),
            said("unsupported VCS host \"work\" (expected github.com or bitbucket.org)")
        );
        assert_eq!(
            project_slug(None, Some("org-1@github.com:acme/app.git")),
            said("unrecognised git remote URL format: \"org-1@github.com:acme/app.git\"")
        );
        assert_eq!(
            project_slug(None, None),
            said("could not read git remote: remote not found")
        );
    }

    #[test]
    fn a_refused_origin_is_said_without_the_login_in_its_url() {
        for login in ["me:s3cret@", "s3cret@", "me:s3@cret@"] {
            assert_eq!(
                project_slug(None, Some(&format!("https://{login}gitlab.com/acme/app"))),
                said("unsupported VCS host \"gitlab.com\" (expected github.com or bitbucket.org)")
            );
            for rest in ["gitlab.com", "github.com/acme"] {
                assert_eq!(
                    project_slug(None, Some(&format!("https://{login}{rest}"))),
                    said(&format!(
                        "unrecognised git remote URL format: \"https://{rest}\""
                    ))
                );
            }
        }
    }

    #[test]
    fn a_login_that_names_github_does_not_make_the_host_github() {
        assert_eq!(
            project_slug(None, Some("https://github-ci:s3cret@gitlab.com/acme/app")),
            said("unsupported VCS host \"gitlab.com\" (expected github.com or bitbucket.org)")
        );
    }
}
