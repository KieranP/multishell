//! The theme's colours for a file's text and its changes, which its rows and
//! its rendered page read.

use gpui::Hsla;
use multishell_highlight::Role;
use multishell_ui::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};

use super::diff::diff_rows::RowKind;

/// The theme's colours a row reads, copied once a render.
#[derive(Clone, Copy)]
pub(super) struct RowColors {
    background: Hsla,
    pub(super) text: Hsla,
    pub(super) removed_text: Hsla,
    pub(super) line_number: Hsla,
    pub(super) added: Hsla,
    pub(super) removed: Hsla,
    added_tint: Hsla,
    removed_tint: Hsla,
    pub(super) added_part: Hsla,
    pub(super) removed_part: Hsla,
    padding_tint: Hsla,
    pub(super) divider: Hsla,
    pub(super) find_match: Hsla,
    pub(super) selection: Hsla,
    pub(super) stepped_border: Hsla,
    pub(super) comment_mark: Hsla,
    roles: RoleColors,
}

#[derive(Clone, Copy)]
struct RoleColors {
    attribute: Hsla,
    comment: Hsla,
    function: Hsla,
    keyword: Hsla,
    number: Hsla,
    punctuation: Hsla,
    string: Hsla,
    kind: Hsla,
    added: Hsla,
    removed: Hsla,
    changed: Hsla,
}

impl RoleColors {
    fn of(self, role: Role) -> Option<Hsla> {
        Some(match role {
            Role::Attribute => self.attribute,
            Role::Comment => self.comment,
            Role::Function => self.function,
            Role::Keyword => self.keyword,
            Role::Number => self.number,
            Role::Punctuation => self.punctuation,
            Role::String => self.string,
            Role::Type => self.kind,
            Role::Added => self.added,
            Role::Removed => self.removed,
            Role::Changed => self.changed,
            Role::Plain => return None,
        })
    }
}

impl RowColors {
    pub(super) fn of(theme: &Theme) -> RowColors {
        let color = |key| theme.file_color(key);
        let text = color(FileColorKey::Text);
        RowColors {
            background: color(FileColorKey::Background),
            text,
            removed_text: color(FileColorKey::RemovedText),
            line_number: color(FileColorKey::LineNumber),
            added: color(FileColorKey::Added),
            removed: color(FileColorKey::Removed),
            added_tint: color(FileColorKey::AddedBackground),
            removed_tint: color(FileColorKey::RemovedBackground),
            added_part: color(FileColorKey::AddedWordBackground),
            removed_part: color(FileColorKey::RemovedWordBackground),
            padding_tint: color(FileColorKey::PaddingBackground),
            divider: color(FileColorKey::Divider),
            find_match: color(FileColorKey::FindMatch),
            selection: color(FileColorKey::SelectionBackground),
            // No theme key: every theme's text reads against both tints.
            stepped_border: text.opacity(0.55),
            comment_mark: theme
                .interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
            roles: RoleColors {
                attribute: color(FileColorKey::Attribute),
                comment: color(FileColorKey::Comment),
                function: color(FileColorKey::Function),
                keyword: color(FileColorKey::Keyword),
                number: color(FileColorKey::Number),
                punctuation: color(FileColorKey::Punctuation),
                string: color(FileColorKey::String),
                kind: color(FileColorKey::Type),
                added: color(FileColorKey::Added),
                removed: color(FileColorKey::Removed),
                changed: theme.interface_color(InterfaceColorKey::Changed, InterfaceSection::Git),
            },
        }
    }

    pub(super) fn background(&self) -> Hsla {
        self.background
    }

    pub(super) fn role(&self, role: Role) -> Hsla {
        self.colored_role(role).unwrap_or(self.text)
    }

    /// `None` for text its row colours whole.
    pub(super) fn colored_role(&self, role: Role) -> Option<Hsla> {
        self.roles.of(role)
    }

    /// The line numbers' colour, quiet on the background of either theme.
    pub(super) fn scroll_thumb(&self) -> Hsla {
        self.line_number
    }

    pub(super) fn tint(&self, kind: RowKind) -> Option<Hsla> {
        match kind {
            RowKind::Added => Some(self.added_tint),
            RowKind::Removed => Some(self.removed_tint),
            RowKind::Padding => Some(self.padding_tint),
            RowKind::Context => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_context_diffs_changed_line_takes_the_git_badges_colour() {
        let theme = multishell_ui::theme::default_theme();

        let badge = theme.interface_color(InterfaceColorKey::Changed, InterfaceSection::Git);

        assert_ne!(badge, theme.file_color(FileColorKey::Keyword));
        assert_eq!(RowColors::of(theme).role(Role::Changed), badge);
    }
}
