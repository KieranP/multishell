//! A branch's name in the room it has, the part through its last slash dimmed and given up first.

use gpui::{Div, Hsla, SharedString, div, prelude::*};

use super::middle_cut_text::middle_cut_text;
use crate::appearance::MONOSPACED_FAMILY;

/// Stands in for the part of a branch name before its last slash.
const ELIDED_PREFIX: &str = "…/";

/// How much of a branch name is drawn, widest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchNameForm {
    Whole {
        prefix: String,
        leaf: String,
    },
    /// `…/leaf`, the prefix given up first since branches share it.
    ElidedPrefix {
        leaf: String,
    },
    /// The leaf alone, cut in its middle where it is still too wide, so
    /// `fix-login-v2` and `-v3` still differ.
    Leaf {
        leaf: String,
    },
}

impl BranchNameForm {
    /// The dimmed part, if any, and the leaf.
    pub fn into_drawn(self) -> (Option<String>, String) {
        match self {
            BranchNameForm::Whole { prefix, leaf } => (Some(prefix), leaf),
            BranchNameForm::ElidedPrefix { leaf } => (Some(ELIDED_PREFIX.to_owned()), leaf),
            BranchNameForm::Leaf { leaf } => (None, leaf),
        }
    }
}

/// The widest form of `name` that fits `room`, as `width_of` measures it.
pub fn branch_name_form(name: &str, room: f32, width_of: &dyn Fn(&str) -> f32) -> BranchNameForm {
    let (prefix, leaf) = split_branch_name(name);
    let leaf = leaf.to_owned();
    if prefix.is_empty() {
        return BranchNameForm::Leaf { leaf };
    }
    if width_of(name) <= room {
        return BranchNameForm::Whole {
            prefix: prefix.to_owned(),
            leaf,
        };
    }
    if width_of(&format!("{ELIDED_PREFIX}{leaf}")) <= room {
        return BranchNameForm::ElidedPrefix { leaf };
    }
    BranchNameForm::Leaf { leaf }
}

/// The widest form of `name` that `room` fits and the width it is drawn at.
/// A name the user gave is no branch, so a `/` in it parts nothing.
pub fn fitted_name(
    name: &str,
    is_branch: bool,
    room: f32,
    width_of: &dyn Fn(&str) -> f32,
) -> (BranchNameForm, f32) {
    let form = if is_branch {
        branch_name_form(name, room, width_of)
    } else {
        BranchNameForm::Leaf {
            leaf: name.to_owned(),
        }
    };
    let (prefix, leaf) = form.clone().into_drawn();
    let width = width_of(&format!("{}{leaf}", prefix.unwrap_or_default()));
    // A box a fraction short of its text would cut it.
    (form, width.ceil().min(room).max(0.0))
}

/// A branch in the `form` its room allows, the prefix in a colour of its own.
pub fn branch_name_text(form: BranchNameForm, prefix_color: Hsla, leaf_color: Hsla) -> Div {
    let (prefix, leaf) = form.into_drawn();
    div()
        .flex()
        .flex_row()
        .min_w_0()
        .overflow_hidden()
        .font_family(MONOSPACED_FAMILY)
        .whitespace_nowrap()
        .children(prefix.map(|prefix| {
            div()
                .flex_none()
                .text_color(prefix_color)
                .child(SharedString::from(prefix))
        }))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_color(leaf_color)
                .child(middle_cut_text(leaf)),
        )
}

/// Its name as drawn: the part through the last slash dimmed, the rest not.
pub fn split_branch_name(name: &str) -> (&str, &str) {
    match name.rfind('/') {
        Some(slash) => name.split_at(slash + 1),
        None => ("", name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cramped_branch_name_gives_up_its_prefix_then_cuts_its_leaf_in_the_middle() {
        let width = |text: &str| text.chars().count() as f32 * 10.0;
        let form = |name, room| branch_name_form(name, room, &width);
        assert_eq!(
            form("feature/search", 140.0),
            BranchNameForm::Whole {
                prefix: "feature/".to_owned(),
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 139.0),
            BranchNameForm::ElidedPrefix {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 79.0),
            BranchNameForm::Leaf {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("main", 10.0),
            BranchNameForm::Leaf {
                leaf: "main".to_owned()
            }
        );
    }

    fn drawn(name: &str, is_branch: bool, room: f32) -> (String, f32) {
        let width = |text: &str| text.chars().count() as f32;
        let (form, width) = fitted_name(name, is_branch, room, &width);
        let (prefix, leaf) = form.into_drawn();
        (format!("{}{leaf}", prefix.unwrap_or_default()), width)
    }

    #[test]
    fn a_slash_in_a_custom_name_parts_nothing_where_there_is_no_room_for_it() {
        let name = "API / auth rework";
        assert_eq!(drawn(name, false, 12.0), (name.to_owned(), 12.0));
    }

    #[test]
    fn a_branch_too_long_for_its_room_gives_up_its_prefix_before_its_leaf() {
        let fitted = |room| drawn("feature/sidebar", true, room);
        assert_eq!(fitted(15.0), ("feature/sidebar".to_owned(), 15.0));
        assert_eq!(fitted(14.0), ("…/sidebar".to_owned(), 9.0));
        assert_eq!(fitted(8.0), ("sidebar".to_owned(), 7.0));
        assert_eq!(fitted(5.0), ("sidebar".to_owned(), 5.0));
    }

    #[test]
    fn a_branch_name_is_dimmed_through_its_last_slash() {
        assert_eq!(
            split_branch_name("fix/parser-crash"),
            ("fix/", "parser-crash")
        );
        assert_eq!(split_branch_name("kp/fix/x"), ("kp/fix/", "x"));
        assert_eq!(split_branch_name("main"), ("", "main"));
    }
}
