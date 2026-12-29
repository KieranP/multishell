//! Which encoding text that is not UTF-8 is in, guessed from how it reads in
//! each. See docs/design/files/file-tabs.md.

use encoding_rs::{MACINTOSH, SHIFT_JIS, WINDOWS_1252};

use super::TextEncoding;

/// Letters that are a word on their own in some language.
const ONE_LETTER_WORDS: &str = "ÀÁÈÉÊÓÔÖÅÆØàáèéêíóôòùöåæø";

/// Windows-1252 unless the bytes read better as another, as it is what most
/// such files are.
pub(super) fn guessed_encoding(bytes: &[u8]) -> TextEncoding {
    if reads_as_japanese(bytes) {
        return TextEncoding::ShiftJis;
    }
    let likeness_in = |encoding: &'static encoding_rs::Encoding| {
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        likeness_to_writing(&text)
    };
    match likeness_in(MACINTOSH) > likeness_in(WINDOWS_1252) {
        true => TextEncoding::MacRoman,
        false => TextEncoding::Windows1252,
    }
}

fn reads_as_japanese(bytes: &[u8]) -> bool {
    let Some(text) = SHIFT_JIS.decode_without_bom_handling_and_without_replacement(bytes) else {
        return false;
    };
    let is_unwritten = |it: char| matches!(it, '\u{80}'..='\u{9f}' | '\u{e000}'..='\u{f8ff}');
    if text.contains(is_unwritten) {
        return false;
    }
    let mut likeness = 0;
    let mut before = None;
    let mut rest = bytes;
    while let [first, after_first @ ..] = rest
        && let [second, after_pair @ ..] = after_first
    {
        if first.is_ascii() || is_half_width_katakana(*first) {
            rest = after_first;
        } else {
            likeness += pair_likeness_to_japanese(before, [*first, *second], after_pair.first());
            rest = after_pair;
        }
        before = Some(first);
    }
    likeness > 0
}

/// Two bytes that make a character, for or against Japanese. An accented letter
/// of a European encoding and the byte after it often make one too.
fn pair_likeness_to_japanese(before: Option<&u8>, pair: [u8; 2], after: Option<&u8>) -> i64 {
    /// Punctuation and kana, a sign or a capital in the European encodings.
    const LAST_KANA_LEAD: u8 = 0x83;
    /// Everyday kanji end here; `à` to `ê` of Windows-1252 lead rare ones.
    const LAST_EVERYDAY_LEAD: u8 = 0x97;
    let [first, second] = pair;
    let is_beside = |test: fn(&u8) -> bool| [before, after].into_iter().flatten().any(test);
    let is_beside_japanese = is_beside(|byte| !byte.is_ascii());
    let is_doubled_sign = first == second;
    if is_doubled_sign {
        return 0;
    }
    if first > LAST_EVERYDAY_LEAD {
        return -1;
    }
    match (is_beside_japanese, second.is_ascii()) {
        (true, true) => i64::from(first <= LAST_KANA_LEAD),
        (true, false) => 1,
        (false, false) if !is_beside(u8::is_ascii_alphabetic) => 1,
        (false, _) => -1,
    }
}

fn is_half_width_katakana(byte: u8) -> bool {
    (0xa1..=0xdf).contains(&byte)
}

/// Each character past ASCII counted for or against by what stands beside it.
fn likeness_to_writing(text: &str) -> i64 {
    let mut characters = text.chars().peekable();
    let mut before = None;
    let mut likeness = 0;
    while let Some(character) = characters.next() {
        if !character.is_ascii() {
            likeness += likeness_in_place(before, character, characters.peek().copied());
        }
        before = Some(character);
    }
    likeness
}

fn likeness_in_place(before: Option<char>, character: char, after: Option<char>) -> i64 {
    let is = |neighbour: Option<char>, test: fn(char) -> bool| neighbour.is_some_and(test);
    let follows_letter = is(before, char::is_alphabetic);
    let precedes_letter = is(after, char::is_alphabetic);
    let is_beside_letter = follows_letter || precedes_letter;
    let is_inside_word = follows_letter && precedes_letter;
    let follows_digit = is(before, |it| it.is_ascii_digit());
    let is_beside_digit = follows_digit || is(after, |it| it.is_ascii_digit());
    let opens_question = precedes_letter || is(after, |it| matches!(it, '¿' | '¡'));
    let unless = |is_misplaced: bool| if is_misplaced { -1 } else { 1 };
    match character {
        '\u{80}'..='\u{9f}' => -1,
        '\u{a0}' | 'ﬁ' | 'ﬂ' | 'Ÿ' => 0,
        '’' | '–' | '—' => 1,
        '“' | '”' => i64::from(!is_inside_word),
        '‘' | '«' | '»' | '‹' | '›' | '…' | '•' | '™' | '®' => {
            unless(is_inside_word)
        }
        '‚' | '„' => unless(follows_letter),
        '¿' | '¡' => unless(follows_letter || follows_digit || !opens_question),
        '€' | '£' | '¥' | '¢' if is_beside_digit => 1,
        '°' | 'º' | 'ª' | '²' | '³' | '¹' if follows_digit => 1,
        '²' | '³' if follows_letter && !precedes_letter => 1,
        '°' | 'º' | 'ª' if !precedes_letter => 0,
        letter if is_letter(letter) && !is_beside_letter => {
            i64::from(ONE_LETTER_WORDS.contains(letter))
        }
        letter if is_letter(letter) => unless(match letter.is_uppercase() {
            true => is(before, char::is_lowercase),
            false => is(after, char::is_uppercase),
        }),
        _ => -i64::from(is_beside_letter),
    }
}

/// Not the signs Unicode counts as letters, such as `ˆ`, `ƒ` and `Ω`.
fn is_letter(character: char) -> bool {
    matches!(character, 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ')
        || matches!(character, 'Œ' | 'œ' | 'Š' | 'š' | 'Ž' | 'ž')
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAPANESE_PROSE: &str = "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当が\
        つかぬ。何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。\n";
    const FRENCH_PROSE: &str = "Longtemps, je me suis couché de bonne heure. Parfois, à peine \
        ma bougie éteinte, mes yeux se fermaient si vite que je n’avais pas le temps de me \
        dire : « Je m’endors. » Et, une demi-heure après, la pensée m’éveillait.\n";
    const GERMAN_PROSE: &str = "Als Gregor Samsa eines Morgens aus unruhigen Träumen erwachte, \
        fand er sich in seinem Bett zu einem ungeheueren Ungeziefer verwandelt. Er lag auf \
        seinem panzerartig harten Rücken und sah, wenn er den Kopf ein wenig hob, seinen \
        gewölbten Bauch.\n";

    fn windows_1252(text: &str) -> Vec<u8> {
        encoded(text, WINDOWS_1252)
    }

    fn shift_jis(text: &str) -> Vec<u8> {
        encoded(text, SHIFT_JIS)
    }

    fn encoded(text: &str, encoding: &'static encoding_rs::Encoding) -> Vec<u8> {
        let (bytes, _, is_lossy) = encoding.encode(text);
        assert!(!is_lossy, "{text}");
        bytes.into_owned()
    }

    /// `encoding_rs` reads MacRoman and does not write it.
    fn mac_roman(text: &str) -> Vec<u8> {
        let byte_of = |character: char| {
            (0..=u8::MAX).find(|byte| {
                let (read, _) = MACINTOSH.decode_without_bom_handling(std::slice::from_ref(byte));
                read.chars().eq([character])
            })
        };
        text.chars().map(|it| byte_of(it).unwrap()).collect()
    }

    #[test]
    fn windows_1252_text_never_reads_as_another() {
        for text in [
            "café\n",
            "À la carte\n",
            "É preciso\n",
            "È vero, à la fin\n",
            "Ça va, Où ?\n",
            "Général\nNuméro de téléphone\n",
            "Übergröße\nMüller, naša žena\n",
            "Tänään, Käyttäjätunnus\n",
            "blåbær, påfågel, nåværende\n",
            "satèl·lit, œuvre, cœlacanthe\n",
            "¿Qué? ¡Hola, mañana!\nAÑO, ESPAÑA\n",
            "“Hello,” she said… don’t – word—word\n",
            "„%s“kann nicht gelesen werden\n",
            "Número: ••••\n• item\n",
            "20 °C ±5 µm × 2, £5, 50 €, ½, § 5, 1º, m²\n",
            "© 2020 ® ™ «\u{a0}oui\u{a0}»\n",
            FRENCH_PROSE,
            GERMAN_PROSE,
        ] {
            let guessed = guessed_encoding(&windows_1252(text));

            assert_eq!(guessed, TextEncoding::Windows1252, "{text}");
        }
    }

    #[test]
    fn short_and_long_shift_jis_text_reads_as_it() {
        for text in [
            "日本語\n",
            "設定\n",
            "ブックマーク\n",
            "int x = 0; // 変数\n",
            "ファイル名：test.txt\n",
            "// 表示ソース能\n",
            JAPANESE_PROSE,
        ] {
            let guessed = guessed_encoding(&shift_jis(text));

            assert_eq!(guessed, TextEncoding::ShiftJis, "{text}");
        }
    }

    #[test]
    fn short_and_long_macroman_text_reads_as_it() {
        for text in [
            "café\n",
            "résumé, garçon, naïve\n",
            "Numéro de téléphone\n",
            "Müller und Söhne\n",
            "“quoted” text…\n",
            FRENCH_PROSE,
            GERMAN_PROSE,
        ] {
            let guessed = guessed_encoding(&mac_roman(text));

            assert_eq!(guessed, TextEncoding::MacRoman, "{text}");
        }
    }

    #[test]
    fn text_that_reads_as_well_in_both_is_windows_1252() {
        for text in ["canción\n", "Björk\n"] {
            let guessed = guessed_encoding(&mac_roman(text));

            assert_eq!(guessed, TextEncoding::Windows1252, "{text}");
        }
    }
}
