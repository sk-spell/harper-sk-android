//! Harper as Android's system spell checker: everything below the Kotlin service.
//!
//! English is built in (`harper-core`). Every other language is a language plugin
//! (`harper-<id>.wasm`) run by `harper-plugin-host`, the same file and the same host `harper-ls`
//! and the Sonnet plugin use. Plugins come from two directories: the one the app unpacks its
//! bundled plugins to, and the one the user adds files to; a user's file wins over a bundled one
//! of the same language, so a newer module does not need a new app.

pub mod auto;
pub mod english_words;
mod jni_api;
mod spans;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use harper_core::linting::{Lint, LintGroup};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document, remove_overlaps_map};
use harper_plugin_api::{LintRequest, PluginLint, lint_to_plugin};
use harper_plugin_host::{LoadedPlugin, PluginHost};
use serde::Serialize;

use auto::{Known, MIN_CONFIDENCE, word_count};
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

/// The answer for one text.
#[derive(Debug, Clone, Serialize)]
pub struct Checked {
    pub language: String,
    /// Always empty for English: those come from [`Checker::check_english`].
    pub problems: Vec<Problem>,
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

    /// The plugin language `text` is most likely in. Asked without the share of English words.
    fn detect(&self, text: &str) -> Option<String> {
        self.files()
            .into_keys()
            .filter_map(|id| {
                let sure = self.plugin(&id)?.detect_with_ratio(text, None).ok()??;
                (sure >= MIN_CONFIDENCE).then_some((id, sure))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    fn lint_in(&self, language: &str, text: &str, user_words: &[String]) -> Option<Vec<PluginLint>> {
        lock(&self.used).insert(language.to_owned(), Instant::now());
        let mut request = LintRequest::plain(text);
        if !user_words.is_empty() {
            request.user_words = Some(user_words.to_vec());
        }
        self.plugin(language)?.lint(&request).ok()
    }

    /// Checks `text`, unless it is English: English takes more memory than everything else
    /// together and cannot be unloaded, so the app keeps it in a process of its own and asks
    /// [`Checker::check_english`] there when the answer says `en`.
    ///
    /// `configured` is `auto` or a language id. For `auto`, the plugin that recognizes the text
    /// decides. Most messages are too short for that; then the words decide: the first language
    /// that knows them, out of `previous` (the language of the field so far), `fallback` (the
    /// one of the keyboard or the phone) and English.
    pub fn check(
        &self,
        text: &str,
        configured: &str,
        fallback: &str,
        previous: Option<&str>,
        user_words: &[String],
        limit: usize,
    ) -> Checked {
        let answer = |language: &str, lints: Vec<PluginLint>| Checked {
            language: language.to_owned(),
            problems: problems(text, &lints, limit),
        };
        let lint = |language: &str| self.lint_in(language, text, user_words);
        if configured != "auto" {
            return match configured {
                "en" => answer("en", Vec::new()),
                id => answer(id, lint(id).unwrap_or_default()),
            };
        }
        // Asked more than once about the same language.
        let checked: RefCell<HashMap<String, Option<Vec<PluginLint>>>> = RefCell::default();
        let known = |id: &str| {
            let mut checked = checked.borrow_mut();
            let lints = checked.entry(id.to_owned()).or_insert_with(|| lint(id));
            lints.as_deref().map(|lints| Known {
                unknown: lints.iter().filter(|l| spans::is_spelling(l)).count(),
                only_accents: auto::only_accents_missing(text, lints),
            })
        };
        let plugins: Vec<String> = self.files().into_keys().collect();
        let language = auto::choose(
            word_count(text),
            fallback,
            previous,
            &plugins,
            self.detect(text).as_deref(),
            english_words::unknown(text, user_words),
            known,
        );
        let lints = checked.take().remove(&language).flatten().unwrap_or_default();
        answer(&language, lints)
    }

    /// Checks `text` as English.
    pub fn check_english(&self, text: &str, user_words: &[String], limit: usize) -> Checked {
        let mut english = lock(&self.english);
        if english.as_ref().is_none_or(|e| e.user_words != user_words) {
            *english = Some(English::new(user_words));
        }
        let lints = english.as_mut().map(|e| e.lint(text)).unwrap_or_default();
        Checked {
            language: "en".into(),
            problems: problems(text, &lints, limit),
        }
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
