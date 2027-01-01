//! What English makes of a text, without Harper's English dictionary (see `build.rs`). The words
//! are cut and looked up the way Harper's own spell check does it.

use std::sync::LazyLock;

use fst::Set;
use harper_core::CharStringExt;
use harper_core::language_choice::{Evidence, english_unknown_words_by};

static WORDS: LazyLock<Set<&'static [u8]>> = LazyLock::new(|| {
    Set::new(&include_bytes!(concat!(env!("OUT_DIR"), "/english-words.fst"))[..])
        .expect("written by build.rs")
});

/// How many words `text` has and how many of them are neither English nor among `user_words`.
pub fn evidence(text: &str, user_words: &[String]) -> Evidence {
    let known = |word: &[char]| {
        let word: String = word.iter().collect();
        WORDS.contains(&word) || user_words.contains(&word)
    };
    let (words, unknown) = english_unknown_words_by(text, |word| {
        let normalized = word.normalized();
        known(word) || known(&normalized) || known(&normalized.to_lower())
    });
    Evidence {
        words,
        unknown: unknown.len(),
        ..Evidence::default()
    }
}
