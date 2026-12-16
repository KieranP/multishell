use std::ops::RangeInclusive;

use super::platform::ShortcutPlatform;

/// The key a shortcut presses: a character as the keyboard layout types it
/// unshifted, lowercase, or a key that types none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutKey {
    Backspace,
    Character(char),
    DownArrow,
    End,
    ForwardDelete,
    /// F1 to F20, by number.
    Function(u8),
    Home,
    LeftArrow,
    PageDown,
    PageUp,
    Return,
    RightArrow,
    Space,
    Tab,
    UpArrow,
}

/// AppKit's function keys run to F35; past F20 no Mac keyboard has one.
pub(super) const FUNCTION_NUMBERS: RangeInclusive<u8> = 1..=20;

/// A key without a character: its word in the state file, the control
/// protocol's where it names the same key, its glyph, and its name on Linux.
struct NamedKey {
    key: ShortcutKey,
    word: &'static str,
    glyph: &'static str,
    linux_name: &'static str,
}

const fn named(
    key: ShortcutKey,
    word: &'static str,
    glyph: &'static str,
    linux_name: &'static str,
) -> NamedKey {
    NamedKey {
        key,
        word,
        glyph,
        linux_name,
    }
}

const NAMED_KEYS: [NamedKey; 13] = [
    named(ShortcutKey::Tab, "tab", "⇥", "Tab"),
    named(ShortcutKey::Return, "enter", "↩", "Enter"),
    named(ShortcutKey::Space, "space", "Space", "Space"),
    named(ShortcutKey::Backspace, "backspace", "⌫", "Backspace"),
    named(ShortcutKey::ForwardDelete, "delete", "⌦", "Delete"),
    named(ShortcutKey::Home, "home", "↖", "Home"),
    named(ShortcutKey::End, "end", "↘", "End"),
    named(ShortcutKey::PageUp, "pageup", "⇞", "Page Up"),
    named(ShortcutKey::PageDown, "pagedown", "⇟", "Page Down"),
    named(ShortcutKey::LeftArrow, "left", "←", "Left"),
    named(ShortcutKey::RightArrow, "right", "→", "Right"),
    named(ShortcutKey::UpArrow, "up", "↑", "Up"),
    named(ShortcutKey::DownArrow, "down", "↓", "Down"),
];

/// Punctuation by name in the state file, so `+` never parts a combination
/// and a quote needs no escaping.
const PUNCTUATION_WORDS: [(char, &str); 12] = [
    ('`', "backquote"),
    ('-', "minus"),
    ('=', "equal"),
    ('[', "bracket_left"),
    (']', "bracket_right"),
    ('\\', "backslash"),
    (';', "semicolon"),
    ('\'', "quote"),
    (',', "comma"),
    ('.', "period"),
    ('/', "slash"),
    ('+', "plus"),
];

/// Glyphs naming keys this has no variant for, which no key types as a
/// character.
const KEY_NAME_GLYPHS: [char; 6] = ['⏎', '⌤', '⎋', '⇪', '⏏', '⌽'];

/// The modifier keys held for a shortcut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShortcutModifiers {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Control,
    Option,
    Shift,
    Command,
}

/// Linux's name for the key the state file calls `cmd`.
const SUPER_WORD: &str = "super";

/// Each modifier's glyph and its word in the state file, in the order a
/// menu draws them, ⌃⌥⇧⌘.
const MENU_ORDER: [(Modifier, char, &str); 4] = [
    (Modifier::Control, '⌃', "ctrl"),
    (Modifier::Option, '⌥', "alt"),
    (Modifier::Shift, '⇧', "shift"),
    (Modifier::Command, '⌘', "cmd"),
];

impl ShortcutModifiers {
    /// In the order a menu draws them.
    pub fn glyphs(self) -> String {
        MENU_ORDER
            .iter()
            .filter(|(modifier, _, _)| self.holds(*modifier))
            .map(|(_, glyph, _)| *glyph)
            .collect()
    }

    /// As its system names them: `⇧⌘`, `Ctrl+Shift`.
    pub fn label(self, platform: ShortcutPlatform) -> String {
        match platform {
            ShortcutPlatform::Mac => self.glyphs(),
            ShortcutPlatform::Linux => self.linux_names().join("+"),
        }
    }

    fn linux_names(self) -> Vec<&'static str> {
        [
            (self.control, "Ctrl"),
            (self.option, "Alt"),
            (self.shift, "Shift"),
            (self.command, "Super"),
        ]
        .into_iter()
        .filter_map(|(is_held, name)| is_held.then_some(name))
        .collect()
    }

    pub const NONE: ShortcutModifiers = ShortcutModifiers {
        control: false,
        option: false,
        shift: false,
        command: false,
    };
    pub const COMMAND: ShortcutModifiers = ShortcutModifiers {
        command: true,
        ..Self::NONE
    };
    pub const CONTROL: ShortcutModifiers = ShortcutModifiers {
        control: true,
        ..Self::NONE
    };

    pub const fn with_control(self) -> ShortcutModifiers {
        ShortcutModifiers {
            control: true,
            ..self
        }
    }

    pub const fn with_option(self) -> ShortcutModifiers {
        ShortcutModifiers {
            option: true,
            ..self
        }
    }

    pub const fn with_shift(self) -> ShortcutModifiers {
        ShortcutModifiers {
            shift: true,
            ..self
        }
    }

    pub const fn with_command(self) -> ShortcutModifiers {
        ShortcutModifiers {
            command: true,
            ..self
        }
    }

    fn holds(self, modifier: Modifier) -> bool {
        match modifier {
            Modifier::Control => self.control,
            Modifier::Option => self.option,
            Modifier::Shift => self.shift,
            Modifier::Command => self.command,
        }
    }

    fn flag(&mut self, modifier: Modifier) -> &mut bool {
        match modifier {
            Modifier::Control => &mut self.control,
            Modifier::Option => &mut self.option,
            Modifier::Shift => &mut self.shift,
            Modifier::Command => &mut self.command,
        }
    }
}

/// A key and the modifiers held with it, as a menu item's key equivalent
/// matches it. It names no engine; the app spells it for the terminal's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyCombination {
    pub key: ShortcutKey,
    pub modifiers: ShortcutModifiers,
}

impl KeyCombination {
    /// A character is kept lowercase, Shift being a modifier of its own.
    pub fn new(key: ShortcutKey, modifiers: ShortcutModifiers) -> KeyCombination {
        let key = match key {
            ShortcutKey::Character(character) => {
                ShortcutKey::Character(character.to_lowercase().next().unwrap_or(character))
            }
            other => other,
        };
        KeyCombination { key, modifiers }
    }

    /// Command and a character, as most defaults are; already lowercase.
    pub(super) const fn command(character: char, extra: ShortcutModifiers) -> KeyCombination {
        KeyCombination {
            key: ShortcutKey::Character(character),
            modifiers: extra.with_command(),
        }
    }

    pub(super) const fn with(key: ShortcutKey, modifiers: ShortcutModifiers) -> KeyCombination {
        KeyCombination { key, modifiers }
    }

    /// As the state file keeps it, modifiers in menu order:
    /// `ctrl+shift+tab`, `cmd+backslash`.
    pub fn spelled(&self) -> String {
        let mut words: Vec<String> = MENU_ORDER
            .iter()
            .filter(|(modifier, _, _)| self.modifiers.holds(*modifier))
            .map(|(_, _, word)| (*word).to_owned())
            .collect();
        words.push(key_word(self.key));
        words.join("+")
    }

    /// As a Mac menu draws it, `⌃⇧⇥`, `⌘K`, `F5`.
    pub fn glyphs(&self) -> String {
        let mut glyphs = self.modifiers.glyphs();
        match self.key {
            ShortcutKey::Character(character) => glyphs.push_str(&capital_of(character)),
            ShortcutKey::Function(number) => glyphs.push_str(&format!("F{number}")),
            named => glyphs.push_str(
                NAMED_KEYS
                    .iter()
                    .find(|it| it.key == named)
                    .map(|it| it.glyph)
                    .unwrap_or_default(),
            ),
        }
        glyphs
    }

    /// As a menu or a tooltip of its system names them: `⇧⌘D`, `Ctrl+Shift+D`.
    pub fn label(&self, platform: ShortcutPlatform) -> String {
        if platform == ShortcutPlatform::Mac {
            return self.glyphs();
        }
        let key = match self.key {
            ShortcutKey::Character(character) => capital_of(character),
            ShortcutKey::Function(number) => format!("F{number}"),
            named => NAMED_KEYS
                .iter()
                .find(|it| it.key == named)
                .map(|it| it.linux_name.to_owned())
                .unwrap_or_default(),
        };
        let mut names = self.modifiers.linux_names();
        names.push(&key);
        names.join("+")
    }

    /// `None` for an unknown word or a modifier given twice. Any case, any modifier order,
    /// and a key may be its own character: `cmd+\`.
    pub fn from_spelling(text: &str) -> Option<KeyCombination> {
        let lowered = text.to_lowercase();
        let mut parts: Vec<&str> = lowered.split('+').collect();
        if lowered.ends_with("++") {
            parts.truncate(parts.len() - 2);
            parts.push("+");
        }
        let (key_word, modifier_words) = parts.split_last()?;
        let key = key_named(key_word)?;
        let mut modifiers = ShortcutModifiers::NONE;
        for word in modifier_words {
            let word = if *word == SUPER_WORD { "cmd" } else { *word };
            let (modifier, _, _) = MENU_ORDER.iter().find(|(_, _, it)| *it == word)?;
            let held = modifiers.flag(*modifier);
            if *held {
                return None;
            }
            *held = true;
        }
        Some(KeyCombination::new(key, modifiers))
    }
}

impl KeyCombination {
    /// Keys as a menu draws them, `⌃⇧⇥`; `None` for a glyph given twice or no key.
    pub fn from_glyphs(text: &str) -> Option<KeyCombination> {
        let mut modifiers = ShortcutModifiers::NONE;
        let mut rest = text;
        while let Some((modifier, glyph, _)) = MENU_ORDER
            .iter()
            .find(|(_, glyph, _)| rest.starts_with(*glyph))
        {
            let held = modifiers.flag(*modifier);
            if *held {
                return None;
            }
            *held = true;
            rest = rest.strip_prefix(*glyph)?;
        }
        let key = key_named(&rest.to_lowercase())?;
        Some(KeyCombination::new(key, modifiers))
    }
}

/// The character itself where its capital would read back as another key:
/// ß capitalises to SS, and Turkish ı to I, which is i's.
fn capital_of(character: char) -> String {
    let capital: String = character.to_uppercase().collect();
    let reads_back =
        capital.chars().count() == 1 && capital.to_lowercase() == character.to_string();
    if reads_back {
        capital
    } else {
        character.to_string()
    }
}

fn key_word(key: ShortcutKey) -> String {
    match key {
        ShortcutKey::Character(character) => PUNCTUATION_WORDS
            .iter()
            .find(|(it, _)| *it == character)
            .map_or_else(|| character.to_string(), |(_, word)| (*word).to_owned()),
        ShortcutKey::Function(number) => format!("f{number}"),
        named => NAMED_KEYS
            .iter()
            .find(|it| it.key == named)
            .map(|it| it.word.to_owned())
            .unwrap_or_default(),
    }
}

fn key_named(word: &str) -> Option<ShortcutKey> {
    // A glyph pasted from the page, ⌘←, names its key, not a character no
    // key types.
    if let Some(named) = NAMED_KEYS
        .iter()
        .find(|it| it.word == word || it.glyph == word || it.linux_name.eq_ignore_ascii_case(word))
    {
        return Some(named.key);
    }
    if let Some((character, _)) = PUNCTUATION_WORDS.iter().find(|(_, it)| *it == word) {
        return Some(ShortcutKey::Character(*character));
    }
    if let Some(number) = word.strip_prefix('f').filter(|it| !it.is_empty())
        && let Ok(number) = number.parse::<u8>()
        && FUNCTION_NUMBERS.contains(&number)
    {
        return Some(ShortcutKey::Function(number));
    }
    let mut characters = word.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) if is_typable(character) => Some(ShortcutKey::Character(character)),
        _ => None,
    }
}

/// A space, a modifier's or key's glyph, a control code, a format mark or an AppKit
/// private-use key is no character key; the named keys stand for those with a word.
pub(crate) fn is_typable(character: char) -> bool {
    !character.is_whitespace()
        && !character.is_control()
        && !KEY_NAME_GLYPHS.contains(&character)
        && !MENU_ORDER.iter().any(|(_, glyph, _)| *glyph == character)
        && !is_private_use(character)
        && !is_format(character)
}

fn is_private_use(character: char) -> bool {
    matches!(
        character,
        '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}'
    )
}

/// Unicode's general category Cf, which `char` does not expose.
fn is_format(character: char) -> bool {
    matches!(
        character,
        '\u{AD}'
            | '\u{600}'..='\u{605}'
            | '\u{61C}'
            | '\u{6DD}'
            | '\u{70F}'
            | '\u{890}'..='\u{891}'
            | '\u{8E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_drawn_as_a_menu_draws_them_read_back_as_the_same_keys() {
        for spelling in [
            "ctrl+shift+tab",
            "cmd+backslash",
            "cmd+k",
            "cmd+f5",
            "ctrl+alt+shift+cmd+left",
            "cmd+space",
            "cmd+plus",
        ] {
            let keys = KeyCombination::from_spelling(spelling).unwrap();
            assert_eq!(KeyCombination::from_glyphs(&keys.glyphs()), Some(keys));
        }
        for text in ["⌘", "⌘⌘K", "⌘KK", "", "K⌘"] {
            assert_eq!(KeyCombination::from_glyphs(text), None, "{text}");
        }
    }

    #[test]
    fn glyphs_draw_modifiers_in_menu_order_then_the_capital_or_named_key() {
        let none = ShortcutModifiers::NONE;
        let tab = KeyCombination::new(ShortcutKey::Tab, none.with_shift().with_control());
        assert_eq!(tab.glyphs(), "⌃⇧⇥");
        assert_eq!(KeyCombination::command('k', none).glyphs(), "⌘K");
        let f5 = KeyCombination::new(ShortcutKey::Function(5), ShortcutModifiers::COMMAND);
        assert_eq!(f5.glyphs(), "⌘F5");
        assert_eq!(KeyCombination::command('ß', none).glyphs(), "⌘ß");
        assert_eq!(KeyCombination::command('[', none).glyphs(), "⌘[");
    }

    #[test]
    fn a_linux_label_names_each_key_in_words_and_reads_back_as_the_same_keys() {
        for (spelling, label) in [
            ("ctrl+shift+d", "Ctrl+Shift+D"),
            ("ctrl+cmd+bracket_right", "Ctrl+Super+]"),
            ("ctrl+alt+right", "Ctrl+Alt+Right"),
            ("ctrl+shift+pageup", "Ctrl+Shift+Page Up"),
            ("ctrl+minus", "Ctrl+-"),
            ("ctrl+plus", "Ctrl++"),
            ("f11", "F11"),
        ] {
            let keys = KeyCombination::from_spelling(spelling).unwrap();
            assert_eq!(keys.label(ShortcutPlatform::Linux), label);
            assert_eq!(KeyCombination::from_spelling(label), Some(keys));
        }
        let held = ShortcutModifiers::CONTROL.with_shift();
        assert_eq!(held.label(ShortcutPlatform::Linux), "Ctrl+Shift");
        assert_eq!(held.label(ShortcutPlatform::Mac), "⌃⇧");
    }

    fn all_modifiers() -> ShortcutModifiers {
        ShortcutModifiers::NONE
            .with_control()
            .with_option()
            .with_shift()
            .with_command()
    }

    fn character(character: char, modifiers: ShortcutModifiers) -> KeyCombination {
        KeyCombination::new(ShortcutKey::Character(character), modifiers)
    }

    fn spelled(text: &str) -> Option<KeyCombination> {
        KeyCombination::from_spelling(text)
    }

    #[test]
    fn a_character_is_kept_lowercase_shift_being_a_modifier_of_its_own() {
        assert_eq!(
            character('K', ShortcutModifiers::COMMAND),
            character('k', ShortcutModifiers::COMMAND)
        );
    }

    #[test]
    fn a_combination_is_spelled_with_its_modifiers_in_menu_order() {
        let command_shift = ShortcutModifiers::COMMAND.with_shift();
        assert_eq!(character('k', command_shift).spelled(), "shift+cmd+k");
        let tab = KeyCombination::new(ShortcutKey::Tab, ShortcutModifiers::CONTROL.with_shift());
        assert_eq!(tab.spelled(), "ctrl+shift+tab");
        assert_eq!(
            character('\\', ShortcutModifiers::COMMAND).spelled(),
            "cmd+backslash"
        );
        assert_eq!(
            character('+', ShortcutModifiers::COMMAND).spelled(),
            "cmd+plus"
        );
        let f5 = KeyCombination::new(ShortcutKey::Function(5), ShortcutModifiers::NONE);
        assert_eq!(f5.spelled(), "f5");
    }

    #[test]
    fn every_spelling_reads_back_as_the_same_combination() {
        let keys = NAMED_KEYS
            .iter()
            .map(|it| it.key)
            .chain(FUNCTION_NUMBERS.map(ShortcutKey::Function))
            .chain("abz09`-=[]\\;',./+ößı".chars().map(ShortcutKey::Character));
        for key in keys {
            let combination = KeyCombination::new(key, all_modifiers());
            assert_eq!(
                spelled(&combination.spelled()),
                Some(combination),
                "{combination:?}"
            );
        }
    }

    #[test]
    fn a_spelling_takes_any_case_any_order_and_a_keys_own_character() {
        assert_eq!(
            spelled("CMD+Shift+K"),
            Some(character('k', ShortcutModifiers::COMMAND.with_shift()))
        );
        assert_eq!(
            spelled("cmd+\\"),
            Some(character('\\', ShortcutModifiers::COMMAND))
        );
        assert_eq!(
            spelled("cmd++"),
            Some(character('+', ShortcutModifiers::COMMAND))
        );
    }

    #[test]
    fn a_named_keys_glyph_spelled_as_its_key_is_that_key_not_a_character() {
        assert_eq!(
            spelled("cmd+←"),
            Some(KeyCombination::new(
                ShortcutKey::LeftArrow,
                ShortcutModifiers::COMMAND
            ))
        );
        assert_eq!(
            spelled("cmd+⌫"),
            Some(KeyCombination::new(
                ShortcutKey::Backspace,
                ShortcutModifiers::COMMAND
            ))
        );
        assert_eq!(spelled("cmd+⌘"), None, "a modifier is no key");
        for glyph in ["⏎", "⌤", "⎋", "⇪"] {
            assert_eq!(
                spelled(&format!("cmd+{glyph}")),
                None,
                "no key types {glyph}"
            );
        }
    }

    #[test]
    fn a_spelling_with_an_unknown_word_or_a_repeated_modifier_is_no_combination() {
        for text in [
            "hyper+k",
            "cmd+cmd+k",
            "cmd+",
            "cmd+f21",
            "cmd+ab",
            "cmd+f0",
            "",
        ] {
            assert_eq!(spelled(text), None, "{text}");
        }
    }

    #[test]
    fn a_control_code_a_format_mark_or_a_private_use_key_is_not_typable() {
        for character in ['\u{1}', '\u{200B}', '\u{FEFF}', '\u{F700}', ' ', '\u{A0}'] {
            assert!(!is_typable(character), "{character:?}");
        }
        for character in ['a', 'ß', '€', '\\'] {
            assert!(is_typable(character), "{character:?}");
        }
    }
}
