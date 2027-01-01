//! Harper as Android's system spell checker: everything below the Kotlin service.
//!
//! English is built in (`harper-core`). Every other language is a language plugin
//! (`harper-<id>.wasm`) run by `harper-plugin-host`, the same file and the same host `harper-ls`
//! and the Sonnet plugin use. Plugins come from two directories: the one the app unpacks its
//! bundled plugins to, and the one the user adds files to; a user's file wins over a bundled one
//! of the same language, so a newer module does not need a new app.

pub mod english_words;
mod jni_api;
mod spans;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use harper_core::language_choice::{Detected, ENGLISH, Evidence, Languages, Run, languages_of};
use harper_core::linting::{Lint, LintGroup};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document, remove_overlaps_map};
use harper_plugin_api::{LintRequest, PluginLint, lint_to_plugin};
use harper_plugin_host::{LoadedPlugin, PluginHost};
use serde::Serialize;

use spans::utf16_offsets;
pub use spans::{Problem, problems};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One language as the settings screen lists it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Language {
    pub id: String,
    pub name: String,
    pub version: String,
    /// `builtin`, `bundled` or `user`.
    pub origin: &'static str,
}

/// A stretch of a text in one language, in UTF-16 units.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Stretch {
    pub start: usize,
    pub length: usize,
    pub language: String,
    /// The text is in a language that is not installed; `language` is only the best guess.
    pub unexplained: bool,
}

/// The answer for one text.
#[derive(Debug, Clone, Serialize)]
pub struct Checked {
    /// The languages of the text, in its order. Empty for a text without words.
    pub stretches: Vec<Stretch>,
    /// None from the English stretches: those come from [`Checker::check_english`]. None at all
    /// from the unexplained ones: nearly every word would be marked, and Android has no quieter
    /// way to say that a language is missing.
    pub problems: Vec<Problem>,
}

impl Checked {
    /// The languages of the text, in its order: "sk", or "sk en sk"; "?" where none is installed.
    pub fn languages(&self) -> String {
        let all: Vec<&str> =
            self.stretches.iter().map(|s| if s.unexplained { "?" } else { s.language.as_str() }).collect();
        all.join(" ")
    }
}

struct English {
    dictionary: Arc<MergedDictionary>,
    group: LintGroup,
    user_words: Vec<String>,
}

impl English {
    fn new(user_words: &[String]) -> Self {
        let mut merged = MergedDictionary::new();
        merged.add_dictionary(FstDictionary::curated());
        if !user_words.is_empty() {
            let mut user = MutableDictionary::new();
            user.extend_words(
                user_words
                    .iter()
                    .map(|w| (w.chars().collect::<Vec<char>>(), DictWordMetadata::default())),
            );
            merged.add_dictionary(Arc::new(user));
        }
        let dictionary = Arc::new(merged);
        Self {
            group: LintGroup::new_curated(dictionary.clone(), Dialect::American),
            dictionary,
            user_words: user_words.to_vec(),
        }
    }

    fn lint(&mut self, text: &str) -> Vec<PluginLint> {
        let document = Document::new(text, &PlainEnglish, &self.dictionary);
        let mut lints: BTreeMap<String, Vec<Lint>> = self.group.organized_lints(&document);
        remove_overlaps_map(&mut lints);
        lints
            .iter()
            .flat_map(|(rule, lints)| lints.iter().map(move |lint| lint_to_plugin(lint, rule)))
            .collect()
    }
}

type Stamp = (PathBuf, Option<SystemTime>);

pub struct Checker {
    host: PluginHost,
    bundled: PathBuf,
    user: PathBuf,
    cache: PathBuf,
    /// Loaded plugins by language, each with the file it came from, so that a replaced file is
    /// loaded again. `None`: the file could not be loaded.
    plugins: Mutex<HashMap<String, (Stamp, Option<Arc<LoadedPlugin>>)>>,
    english: Mutex<Option<English>>,
    /// When a plugin last checked a text. Recognizing a language does not count: it needs no
    /// dictionary.
    used: Mutex<HashMap<String, Instant>>,
}

impl Checker {
    pub fn new(bundled: PathBuf, user: PathBuf, cache: PathBuf) -> Result<Self, String> {
        Ok(Self {
            host: PluginHost::new().map_err(|e| e.to_string())?,
            bundled,
            user,
            cache,
            plugins: Mutex::default(),
            english: Mutex::default(),
            used: Mutex::default(),
        })
    }

    /// The plugin files by language id; a user's file hides the bundled one.
    fn files(&self) -> BTreeMap<String, (PathBuf, &'static str)> {
        let mut found = BTreeMap::new();
        for (dir, origin) in [(&self.bundled, "bundled"), (&self.user, "user")] {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if let Some(id) = plugin_id(&path) {
                    found.insert(id, (path, origin));
                }
            }
        }
        found
    }

    /// The plugin for `id`, loaded on first use. The first load of a file compiles it, which takes
    /// seconds; later starts read the compiled module from the cache.
    pub fn plugin(&self, id: &str) -> Option<Arc<LoadedPlugin>> {
        let (path, _) = self.files().remove(id)?;
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let stamp = (path, modified);
        // Held while loading: a second text waits for the first load instead of starting its own.
        let mut plugins = lock(&self.plugins);
        if let Some((known, plugin)) = plugins.get(id)
            && *known == stamp
        {
            return plugin.clone();
        }
        let before = compiled(&self.cache);
        let mut loaded = self.host.load_file_cached(&stamp.0, &self.cache);
        if loaded.is_ok() && compiled(&self.cache) > before {
            // Just compiled, so all of it is in this process's own memory. Read from the cache it
            // is mapped from the file, and Android can drop what is not in use.
            drop(loaded);
            loaded = self.host.load_file_cached(&stamp.0, &self.cache);
        }
        let plugin = loaded
            .ok()
            .filter(|p| p.info().id == id)
            .map(Arc::new);
        plugins.insert(id.to_owned(), (stamp, plugin.clone()));
        give_memory_back();
        plugin
    }

    /// Forgets the plugins that have checked nothing for `idle`, except `home`, the language that
    /// stays in memory. Returns how many others are still waiting for their time. The next text in
    /// a forgotten language loads it from the cache again.
    pub fn let_go(&self, home: &str, idle: Duration) -> usize {
        let mut used = lock(&self.used);
        let old: Vec<String> = used
            .iter()
            .filter(|(id, last)| *id != home && last.elapsed() >= idle)
            .map(|(id, _)| id.clone())
            .collect();
        let mut plugins = lock(&self.plugins);
        for id in &old {
            used.remove(id);
            plugins.remove(id);
        }
        if !old.is_empty() {
            drop(plugins);
            give_memory_back();
        }
        used.keys().filter(|id| *id != home).count()
    }

    /// Loads the plugin file at `path` and says which language it is, without keeping it.
    pub fn inspect(&self, path: &Path) -> Result<Language, String> {
        let plugin = self
            .host
            .load_file_cached(path, &self.cache)
            .map_err(|e| e.to_string())?;
        let info = plugin.info();
        if info.id.is_empty() || info.id == "en" || !info.id.chars().all(|c| c.is_ascii_lowercase())
        {
            return Err(format!("unexpected language id {:?}", info.id));
        }
        Ok(Language {
            id: info.id.clone(),
            name: info.name.clone(),
            version: info.plugin_version.clone(),
            origin: "user",
        })
    }

    pub fn languages(&self) -> Vec<Language> {
        let mut all = vec![Language {
            id: "en".into(),
            name: "English".into(),
            version: harper_core::core_version().to_string(),
            origin: "builtin",
        }];
        for (id, (_, origin)) in self.files() {
            if let Some(plugin) = self.plugin(&id) {
                all.push(Language {
                    id,
                    name: plugin.info().name.clone(),
                    version: plugin.info().plugin_version.clone(),
                    origin,
                });
            }
        }
        all
    }

    /// Notes that `language` needs its dictionary now, see [`Checker::let_go`].
    fn uses(&self, language: &str) {
        lock(&self.used).insert(language.to_owned(), Instant::now());
    }

    fn lint_in(&self, language: &str, text: &str, user_words: &[String]) -> Option<Vec<PluginLint>> {
        self.uses(language);
        let mut request = LintRequest::plain(text);
        if !user_words.is_empty() {
            request.user_words = Some(user_words.to_vec());
        }
        self.plugin(language)?.lint(&request).ok()
    }

    /// Checks the parts of `text` that are not English: English takes more memory than everything
    /// else together and cannot be unloaded, so the app keeps it in a process of its own and asks
    /// [`Checker::check_english`] there about the stretches the answer calls `en`.
    ///
    /// `configured` is `auto` or a language id. For `auto`, the rules every Harper shares decide,
    /// sentence by sentence (`harper_core::language_choice`). `previous` is the language of the
    /// text field so far, `fallback` the one of the keyboard or the phone. A language the user
    /// chose is used for whatever they write, except for text no installed language explains.
    pub fn check(
        &self,
        text: &str,
        configured: &str,
        fallback: &str,
        previous: Option<&str>,
        user_words: &[String],
        limit: usize,
    ) -> Checked {
        let chars: Vec<char> = text.chars().collect();
        let auto = configured == "auto";
        let mut asked = Asked { checker: self, user_words, detects: auto };
        let runs: Vec<Run> = if auto {
            languages_of(text, fallback, previous, &mut asked)
        } else {
            in_one_language(languages_of(text, configured, None, &mut asked), configured, chars.len())
        };
        let mut lints = Vec::new();
        for run in runs.iter().filter(|run| !run.unexplained && run.language != ENGLISH) {
            let part: String = chars[run.start..run.end].iter().collect();
            for mut lint in self.lint_in(&run.language, &part, user_words).unwrap_or_default() {
                lint.span = (lint.span.0 + run.start, lint.span.1 + run.start);
                lints.push(lint);
            }
        }
        let units = utf16_offsets(&chars);
        Checked {
            stretches: runs
                .into_iter()
                .map(|run| Stretch {
                    start: units[run.start],
                    length: units[run.end] - units[run.start],
                    language: run.language,
                    unexplained: run.unexplained,
                })
                .collect(),
            problems: problems(text, &lints, limit),
        }
    }

    /// Both halves in one process, put together as `Engine.kt` does it. For the tests and the
    /// examples; a phone has not the memory for it.
    pub fn check_here(
        &self,
        text: &str,
        configured: &str,
        fallback: &str,
        previous: Option<&str>,
        user_words: &[String],
        limit: usize,
    ) -> Checked {
        let mut checked = self.check(text, configured, fallback, previous, user_words, limit);
        let units: Vec<u16> = text.encode_utf16().collect();
        for stretch in checked.stretches.iter().filter(|s| s.language == ENGLISH && !s.unexplained) {
            let part = &units[stretch.start..stretch.start + stretch.length];
            for mut p in self.check_english(&String::from_utf16_lossy(part), user_words, limit) {
                p.start += stretch.start;
                checked.problems.push(p);
            }
        }
        checked.problems.sort_by_key(|p| p.start);
        checked
    }

    /// Checks `text` as English.
    pub fn check_english(&self, text: &str, user_words: &[String], limit: usize) -> Vec<Problem> {
        let mut english = lock(&self.english);
        if english.as_ref().is_none_or(|e| e.user_words != user_words) {
            *english = Some(English::new(user_words));
        }
        let lints = english.as_mut().map(|e| e.lint(text)).unwrap_or_default();
        problems(text, &lints, limit)
    }
}

/// `runs` of a text of `length` characters, with everything an installed language explains in
/// `language`.
fn in_one_language(runs: Vec<Run>, language: &str, length: usize) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for run in runs {
        match out.last_mut() {
            Some(last) if last.unexplained == run.unexplained => last.end = run.end,
            _ => out.push(Run { language: language.to_owned(), ..run }),
        }
    }
    if out.is_empty() {
        // A text without words can still have something to correct.
        out.push(Run { start: 0, end: length, language: language.to_owned(), unexplained: false });
    }
    out
}

/// What the shared rules ask about one text.
struct Asked<'a> {
    checker: &'a Checker,
    user_words: &'a [String],
    /// Whether the plugins are asked if the text is in their language, which loads all of them.
    /// Where the language is chosen, it comes first anyway, and the others are only asked about
    /// a text that neither it nor English explains.
    detects: bool,
}

impl Languages for Asked<'_> {
    fn detect(&mut self, text: &str) -> Vec<Detected> {
        if !self.detects {
            return Vec::new();
        }
        self.checker
            .files()
            .into_keys()
            .filter_map(|language| {
                let plugin = self.checker.plugin(&language)?;
                let confidence = plugin.detect_with_ratio(text, None).ok()??;
                Some(Detected { language, confidence })
            })
            .collect()
    }

    fn evidence(&mut self, language: &str, text: &str) -> Option<Evidence> {
        let plugin = self.checker.plugin(language)?;
        self.checker.uses(language);
        let user_words = (!self.user_words.is_empty()).then_some(self.user_words);
        Some(Evidence::from(&plugin.unknown_words(text, user_words).ok()?))
    }

    fn english(&mut self, text: &str) -> Evidence {
        english_words::evidence(text, self.user_words)
    }

    fn installed(&mut self) -> Vec<String> {
        self.checker.files().into_keys().collect()
    }
}

/// How many compiled plugins are in the cache.
fn compiled(cache: &Path) -> usize {
    std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cwasm"))
        .count()
}

/// Compiling a plugin takes some 150 MB for a moment, which Android's allocator would keep.
fn give_memory_back() {
    #[cfg(target_os = "android")]
    {
        unsafe extern "C" {
            fn mallopt(option: i32, value: i32) -> i32;
        }
        const M_PURGE_ALL: i32 = -104; // Android 14
        const M_PURGE: i32 = -101; // Android 9
        // SAFETY: a documented call without memory arguments; an unknown option answers 0.
        unsafe {
            if mallopt(M_PURGE_ALL, 0) == 0 {
                mallopt(M_PURGE, 0);
            }
        }
    }
}

/// `sk` for `…/harper-sk.wasm`.
fn plugin_id(path: &Path) -> Option<String> {
    let id = path
        .file_name()?
        .to_str()?
        .strip_prefix("harper-")?
        .strip_suffix(".wasm")?;
    (!id.is_empty() && id != "en" && id.chars().all(|c| c.is_ascii_lowercase()))
        .then(|| id.to_owned())
}
