//! The ssh agent a host's shells reach. sshd gives each connection's a socket of its own and takes
//! it back at the end, so the daemon is told of a link that every new connection moves.

use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::helper_socket::fits_an_address;

pub(super) const AGENT_VARIABLE: &str = "SSH_AUTH_SOCK";
const LINK_NAME: &str = "ssh-agent.sock";

/// The link in `folder`, moved to `agent`; `None` for a connection with no agent, which leaves an
/// earlier one's link as it is, and where the link's path is longer than ssh can connect to.
pub(super) fn link_to(agent: Option<&OsStr>, folder: &Path) -> io::Result<Option<PathBuf>> {
    let link = folder.join(LINK_NAME);
    let Some(agent) = agent.filter(|agent| !agent.is_empty()) else {
        return Ok(None);
    };
    if !fits_an_address(&link) {
        return Ok(None);
    }
    // A relay run from one of the daemon's own shells would point the link at itself.
    if agent != link {
        let moved = folder.join(format!("{LINK_NAME}.{}", std::process::id()));
        symlink(agent, &moved)?;
        std::fs::rename(&moved, &link)?;
    }
    Ok(Some(link))
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::short_scratch_dir;

    use super::*;

    fn linked(folder: &Path) -> PathBuf {
        std::fs::read_link(folder.join(LINK_NAME)).unwrap()
    }

    #[test]
    fn the_link_follows_the_newest_connection_that_has_an_agent() {
        let folder = short_scratch_dir("forwarded-agent");
        let folder = folder.path();
        assert_eq!(link_to(None, folder).unwrap(), None);

        for agent in ["/tmp/ssh-1/agent.1", "/tmp/ssh-2/agent.2"] {
            let link = link_to(Some(OsStr::new(agent)), folder).unwrap();
            assert_eq!(link, Some(folder.join(LINK_NAME)));
            assert_eq!(linked(folder), Path::new(agent));
        }

        assert_eq!(link_to(Some(OsStr::new("")), folder).unwrap(), None);
        assert_eq!(linked(folder), Path::new("/tmp/ssh-2/agent.2"));
    }

    #[test]
    fn a_folder_whose_link_ssh_could_not_connect_to_has_none() {
        let scratch = short_scratch_dir("forwarded-agent");
        let folder = scratch.path().join("d".repeat(100));
        std::fs::create_dir(&folder).unwrap();
        let agent = OsStr::new("/tmp/ssh-1/agent.1");

        assert_eq!(link_to(Some(agent), &folder).unwrap(), None);

        assert!(std::fs::symlink_metadata(folder.join(LINK_NAME)).is_err());
    }

    #[test]
    fn a_connection_made_from_the_daemons_own_shell_leaves_the_link_where_it_points() {
        let folder = short_scratch_dir("forwarded-agent");
        let folder = folder.path();
        let agent = OsStr::new("/tmp/ssh-1/agent.1");
        let link = link_to(Some(agent), folder).unwrap().unwrap();

        link_to(Some(link.as_os_str()), folder).unwrap();

        assert_eq!(linked(folder), Path::new(agent));
    }
}
