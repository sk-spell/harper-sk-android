//! The language of a text when the setting is `auto`.
//!
//! Only the rules: nothing here loads a plugin, knows Android or keeps state, so that they can
//! move to code every Harper shares. The caller says what it knows: the language to assume
//! (`fallback`; on a phone the language of the keyboard or the phone), the language the text field
//! had before, which plugin recognized the text, and how many words each language does not know.

use harper_plugin_api::{PluginLint, PluginSuggestion};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::spans::is_spelling;

/// From this many words on a text's language is guessed as in `harper-ls`: the most confident
/// plugin, else English.
pub const MIN_WORDS_FOR_LANGUAGE_DETECTION: usize = 10;
/// How sure a plugin must be that a text is in its language.
pub const MIN_CONFIDENCE: f32 = 0.5;

/// The number of words in `text`, not counting numbers and lone punctuation.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphabetic))
        .count()
}

/// Whether every word these lints do not know is one of their language, only written without its
/// accents ("Dam" for "Dám").
pub fn only_accents_missing(text: &str, lints: &[PluginLint]) -> bool {
    let plain = |s: &str| -> String {
        s.nfd()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .collect()
    };
    lints.iter().filter(|l| is_spelling(l)).all(|lint| {
        let (start, end) = lint.span;
        let word: String = text.chars().take(end).skip(start).collect();
        lint.suggestions.iter().any(
            |s| matches!(s, PluginSuggestion::ReplaceWith(with) if plain(with) == plain(&word)),
        )
    })
}

/// What a language other than English makes of a text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Known {
    /// How many of its words the language does not know.
    pub unknown: usize,
    /// See [`only_accents_missing`].
    pub only_accents: bool,
}

/// The language of a text of `words` words.
///
/// - `plugins`: the installed languages other than English.
/// - `recognized`: the plugin that is surest the text is in its language, if any is sure enough.
/// - `english`: how many words of the text English does not know.
/// - `known`: the same for a plugin's language; `None` if it cannot be used.
pub fn choose(
    words: usize,
    fallback: &str,
    previous: Option<&str>,
    plugins: &[String],
    recognized: Option<&str>,
    english: usize,
    known: impl Fn(&str) -> Option<Known>,
) -> String {
    const NOTHING: Known = Known {
        unknown: 0,
        only_accents: false,
    };
    // One unknown word is a typo or a name, not another language.
    let mostly_unknown = |k: Known| k.unknown >= 2 && k.unknown * 2 >= words;
    let knows_most = |except: Option<&str>| {
        plugins
            .iter()
            .filter(|id| Some(id.as_str()) != except)
            .filter_map(|id| Some((id.as_str(), known(id)?.unknown)))
            .min_by_key(|(_, n)| *n)
    };
    // The language knows most of the words, so it is this one; but not when English knows even
    // those it does not: "Nice!", "I agree". Unless only accents are missing: "Dam to" is Slovak.
    let unless_english = |language: &str, k: Known| {
        let is_english = k.unknown > 0 && english == 0 && !k.only_accents;
        if is_english { "en" } else { language }.to_owned()
    };
    // The language knows few of the words. The user may have added others: the one that knows
    // most of them is right, unless English knows more.
    let best = |first: &str, k: Known| {
        let (language, unknown) = knows_most(Some(first))
            .filter(|(_, n)| *n < k.unknown)
            .unwrap_or((first, k.unknown));
        if english < unknown { "en" } else { language }.to_owned()
    };

    // A plugin can be wrong about a text, so its words have to agree.
    if let Some(id) = recognized {
        let k = known(id).unwrap_or(NOTHING);
        return if mostly_unknown(k) {
            best(id, k)
        } else {
            unless_english(id, k)
        };
    }

    // English comes first where it is the fallback, and for a text that is long enough for its own
    // plugin to have recognized it. A plugin language then needs English not to know the words.
    // (Dictionaries of other languages know many English words: the German one nearly every one
    // of a simple sentence.)
    if fallback == "en" || words >= MIN_WORDS_FOR_LANGUAGE_DETECTION {
        let english_knows_most = words == 0 || english * 2 < words;
        return match knows_most(None) {
            Some((id, n)) if !english_knows_most && n * 2 < words && n < english => id,
            _ => "en",
        }
        .to_owned();
    }

    // English is not kept: a short Slovak text after an English one would be all underlined.
    if let Some(previous) = previous.filter(|p| *p != "en" && *p != fallback)
        && let Some(k) = known(previous).filter(|k| !mostly_unknown(*k))
    {
        return unless_english(previous, k);
    }
    let k = known(fallback).unwrap_or(NOTHING);
    if mostly_unknown(k) {
        best(fallback, k)
    } else {
        unless_english(fallback, k)
    }
}
