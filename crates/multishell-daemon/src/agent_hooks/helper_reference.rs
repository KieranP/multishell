//! How a hook line spells the path of the helper's link.

use std::collections::HashMap;
use std::path::Path;

use super::hook_line::HOME_VARIABLE;
use super::integration::home_directory;
use crate::state_paths::StatePaths;

/// The helper as a hook should reference it: through `$HOME`, so a synced
/// dotfile still resolves on another machine.
pub fn helper_reference(environment: &HashMap<String, String>) -> Option<String> {
    let link = StatePaths::for_this_build()?.helper_link();
    Some(abbreviating_home(&link, &home_directory(environment)))
}

fn abbreviating_home(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(below) if home != Path::new("/") => format!("{HOME_VARIABLE}/{}", below.display()),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_reference_goes_through_home() {
        let home = Path::new("/Users/me");
        assert_eq!(
            abbreviating_home(&home.join("Library/x/bin/multishell"), home),
            "$HOME/Library/x/bin/multishell"
        );
        assert_eq!(
            abbreviating_home(Path::new("/opt/bin/multishell"), home),
            "/opt/bin/multishell"
        );
        let environment = HashMap::from([("HOME".to_owned(), "/Users/me".to_owned())]);
        let reference = helper_reference(&environment).unwrap();
        assert!(reference.ends_with("/multishell"), "{reference}");
    }
}
