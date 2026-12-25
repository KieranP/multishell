//! Why the All changes tab shows no file. See docs/design/files/all-changes-tab.md.

use multishell_core::model::settings::ChangeScope;

/// What a tab with no file to show knows.
pub(in crate::files) struct EmptyTab<'a> {
    /// The project's base branch, as git prints it.
    pub(in crate::files) base: Option<&'a str>,
    pub(in crate::files) scope: ChangeScope,
    /// The last read since the base failed, and is still the one asked for.
    pub(in crate::files) has_failed_read: bool,
    pub(in crate::files) lists_only_nested_repositories: bool,
    pub(in crate::files) has_listed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::files) enum EmptyReason<'a> {
    BaseUnreadable {
        base: &'a str,
    },
    OnlyNestedRepositories,
    NoChangesSince {
        base: &'a str,
    },
    /// Under Branch too, where the project has no base to count from.
    NothingUncommitted {
        base: Option<&'a str>,
    },
    Reading,
}

impl<'a> EmptyTab<'a> {
    pub(in crate::files) fn reason(&self) -> EmptyReason<'a> {
        match self.base {
            Some(base) if self.has_failed_read => EmptyReason::BaseUnreadable { base },
            _ if self.lists_only_nested_repositories => EmptyReason::OnlyNestedRepositories,
            _ if !self.has_listed => EmptyReason::Reading,
            Some(base) if self.scope == ChangeScope::Branch => EmptyReason::NoChangesSince { base },
            base => EmptyReason::NothingUncommitted { base },
        }
    }

    /// Whether Branch may show changes that Modified does not.
    pub(in crate::files) fn offers_branch(&self) -> bool {
        self.has_listed && self.base.is_some() && self.scope == ChangeScope::Modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: EmptyTab = EmptyTab {
        base: Some("main"),
        scope: ChangeScope::Modified,
        has_failed_read: false,
        lists_only_nested_repositories: false,
        has_listed: true,
    };

    #[test]
    fn a_base_unreadable_is_said_before_nested_repositories_and_those_before_the_list() {
        let nested = EmptyTab {
            lists_only_nested_repositories: true,
            ..LISTED
        };
        let failed = EmptyTab {
            has_failed_read: true,
            ..nested
        };

        assert_eq!(
            failed.reason(),
            EmptyReason::BaseUnreadable { base: "main" }
        );
        assert_eq!(nested.reason(), EmptyReason::OnlyNestedRepositories);
    }

    #[test]
    fn a_failed_read_of_a_base_since_gone_says_the_list_is_being_read() {
        let gone = EmptyTab {
            base: None,
            has_failed_read: true,
            has_listed: false,
            ..LISTED
        };

        assert_eq!(gone.reason(), EmptyReason::Reading);
    }

    #[test]
    fn a_list_with_no_change_names_the_base_under_branch_and_offers_it_under_modified() {
        let under_branch = EmptyTab {
            scope: ChangeScope::Branch,
            ..LISTED
        };
        let with_no_base = EmptyTab {
            base: None,
            ..LISTED
        };
        let nothing = |base| EmptyReason::NothingUncommitted { base };

        assert_eq!(
            under_branch.reason(),
            EmptyReason::NoChangesSince { base: "main" }
        );
        assert_eq!(LISTED.reason(), nothing(Some("main")));
        assert_eq!(with_no_base.reason(), nothing(None));
        let offers = [&LISTED, &under_branch, &with_no_base].map(EmptyTab::offers_branch);
        assert_eq!(offers, [true, false, false]);
    }

    #[test]
    fn a_tab_yet_to_list_is_reading_and_offers_nothing() {
        let unlisted = EmptyTab {
            has_listed: false,
            ..LISTED
        };

        assert_eq!(unlisted.reason(), EmptyReason::Reading);
        assert!(!unlisted.offers_branch());
    }
}
