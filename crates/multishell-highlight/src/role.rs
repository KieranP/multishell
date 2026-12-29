use strum::VariantArray;

/// What a highlighted range is, which the theme's `file` section colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub enum Role {
    /// A diff's added line, coloured as a file tab marks one.
    Added,
    Attribute,
    /// A context diff's `!` line, coloured as the git badge marks a changed file.
    Changed,
    Comment,
    Function,
    Keyword,
    /// A number, a boolean or a built-in constant.
    Number,
    /// Clears what it covers and colours nothing: `variable`, `operator` and the like.
    Plain,
    Punctuation,
    Removed,
    String,
    Type,
}

impl Role {
    pub const ALL: &[Self] = Self::VARIANTS;
}
