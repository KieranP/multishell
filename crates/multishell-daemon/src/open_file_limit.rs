//! The open-file limit, raised at launch: launchd starts an app with 256 and a
//! Linux login has 1,024, where each pane, watch and git run holds some.

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// Darwin refuses a soft limit over its `OPEN_MAX`; enough on Linux too, where
/// a child closing every descriptor up to its limit would be slow with more.
const ENOUGH_OPEN_FILES: u64 = 10_240;

/// Never lowers. A refusal leaves the limit as it was.
pub fn raise_open_file_limit() {
    let limit = getrlimit(Resource::Nofile);
    if let Some(raised) = raised(limit) {
        let _refused = setrlimit(Resource::Nofile, raised);
    }
}

/// `None` where it is high enough already; a limit of `None` is no limit.
fn raised(limit: Rlimit) -> Option<Rlimit> {
    let wanted = limit
        .maximum
        .map_or(ENOUGH_OPEN_FILES, |maximum| maximum.min(ENOUGH_OPEN_FILES));
    limit.current.filter(|current| *current < wanted)?;
    Some(Rlimit {
        current: Some(wanted),
        maximum: limit.maximum,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soft_after(current: Option<u64>, maximum: Option<u64>) -> Option<u64> {
        let limit = Rlimit { current, maximum };
        raised(limit).unwrap_or(limit).current
    }

    #[test]
    fn the_limit_is_raised_as_far_as_the_hard_one_allows_and_never_lowered() {
        assert_eq!(soft_after(Some(256), None), Some(10_240));
        assert_eq!(soft_after(Some(1024), Some(524_288)), Some(10_240));
        assert_eq!(soft_after(Some(256), Some(4096)), Some(4096));
        assert_eq!(soft_after(Some(65_536), None), Some(65_536));
        assert_eq!(soft_after(None, None), None);
    }

    #[test]
    fn this_process_is_granted_what_it_asks_for() {
        raise_open_file_limit();
        assert_eq!(raised(getrlimit(Resource::Nofile)), None);
    }
}
