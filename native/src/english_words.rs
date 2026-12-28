//! Which words of a text English does not know, without Harper's English dictionary (see
//! `build.rs`). The words are cut and looked up the way Harper's own spell check does it.

use std::sync::LazyLock;

use fst::Set;
use harper_core::CharStringExt;
use harper_core::parsers::{Parser, PlainEnglish};

static WORDS: LazyLock<Set<&'static [u8]>> = LazyLock::new(|| {
    Set::new(&include_bytes!(concat!(env!("OUT_DIR"), "/english-words.fst"))[..])
        .expect("written by build.rs")
});

/// How many words of `text` are neither English nor among `user_words`.
pub fn unknown(text: &str, user_words: &[String]) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let known = |word: &[char]| {
        let word: String = word.iter().collect();
        WORDS.contains(&word) || user_words.contains(&word)
    };
    PlainEnglish
        .parse(&chars)
        .iter()
        .filter(|token| token.kind.is_word())
        .filter(|token| {
            let word = &chars[token.span.start..token.span.end];
            let normalized = word.normalized();
            !(known(word) || known(&normalized) || known(&normalized.to_lower()))
        })
        .count()
}
