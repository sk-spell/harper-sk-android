//! Turns Harper's lints into what Android can show: a non-empty piece of the text, measured in
//! UTF-16 units, and full replacements for it.

use harper_plugin_api::{PluginLint, PluginSuggestion};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Problem {
    /// UTF-16 offset and length.
    pub start: usize,
    pub length: usize,
    pub spelling: bool,
    pub rule: String,
    pub message: String,
    pub replacements: Vec<String>,
}

fn is_spelling(lint: &PluginLint) -> bool {
    matches!(lint.kind.as_str(), "Spelling" | "Typo")
}

/// Where each character of `text` begins in UTF-16 units, and where the text ends.
pub fn utf16_offsets(text: &[char]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(text.len() + 1);
    let mut units = 0;
    for c in text {
        offsets.push(units);
        units += c.len_utf16();
    }
    offsets.push(units);
    offsets
}

/// The word (run of non-blank characters) that ends at or before `at`, on the same line.
fn word_before(text: &[char], at: usize) -> Option<(usize, usize)> {
    let end = (0..at).rev().find(|&i| !text[i].is_whitespace())? + 1;
    if text[end..at].contains(&'\n') {
        return None;
    }
    let start = (0..end)
        .rev()
        .find(|&i| text[i].is_whitespace())
        .map_or(0, |i| i + 1);
    Some((start, end))
}

/// The word that starts at or after `at`, on the same line.
fn word_after(text: &[char], at: usize) -> Option<(usize, usize)> {
    let start = (at..text.len()).find(|&i| !text[i].is_whitespace())?;
    if text[at..start].contains(&'\n') {
        return None;
    }
    let end = (start..text.len())
        .find(|&i| text[i].is_whitespace())
        .unwrap_or(text.len());
    Some((start, end))
}

/// The piece of text to underline. Android cannot mark a place between two words and offers no
/// empty replacement, so an empty lint, or one that wants something removed, takes in the word
/// next to it.
fn shown_span(text: &[char], lint: &PluginLint) -> Option<(usize, usize)> {
    let (start, end) = lint.span;
    if start > end || end > text.len() {
        return None;
    }
    let removes = lint
        .suggestions
        .iter()
        .any(|s| replaced(&text[start..end], s).trim().is_empty());
    if start < end && !removes {
        return Some((start, end));
    }
    if let Some((word, _)) = word_before(text, start) {
        return Some((word, end));
    }
    word_after(text, end).map(|(_, word_end)| (start, word_end))
}

fn replaced(marked: &[char], suggestion: &PluginSuggestion) -> String {
    match suggestion {
        PluginSuggestion::ReplaceWith(with) => with.clone(),
        PluginSuggestion::InsertAfter(with) => marked.iter().collect::<String>() + with,
        PluginSuggestion::Remove => String::new(),
    }
}

/// The problems of `text`, in the order of the text and without overlaps (one place cannot carry
/// two menus; the lint Harper ranks higher stays). At most `limit` replacements each.
pub fn problems(text: &str, lints: &[PluginLint], limit: usize) -> Vec<Problem> {
    let chars: Vec<char> = text.chars().collect();
    let utf16 = utf16_offsets(&chars);

    let mut ranked: Vec<&PluginLint> = lints.iter().collect();
    ranked.sort_by_key(|l| l.priority);
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut found = Vec::new();
    for lint in ranked {
        let Some((start, end)) = shown_span(&chars, lint) else {
            continue;
        };
        if start == end || taken.iter().any(|&(s, e)| s < end && start < e) {
            continue;
        }
        taken.push((start, end));
        let old: String = chars[start..end].iter().collect();
        let (from, to) = lint.span;
        let mut replacements: Vec<String> = Vec::new();
        for suggestion in &lint.suggestions {
            let mut new: String = chars[start..from].iter().collect();
            new += &replaced(&chars[from..to], suggestion);
            new.extend(&chars[to..end]);
            let new = new.trim().to_owned();
            if !new.is_empty() && new != old && !replacements.contains(&new) {
                replacements.push(new);
            }
        }
        replacements.truncate(limit);
        found.push(Problem {
            start: utf16[start],
            length: utf16[end] - utf16[start],
            spelling: is_spelling(lint),
            rule: lint.rule.clone(),
            message: lint.message.clone(),
            replacements,
        });
    }
    found.sort_by_key(|p| p.start);
    found
}
