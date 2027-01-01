//! End to end with the released Slovak and German plugins. Needs `HARPER_SK_WASM` and
//! `HARPER_DE_WASM`; fails without them, so that a run that tested nothing cannot pass.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use harper_android::{Checked, Checker, Problem, english_words};

fn wasm() -> PathBuf {
    PathBuf::from(std::env::var_os("HARPER_SK_WASM").expect("set HARPER_SK_WASM"))
}

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

static CHECKER: LazyLock<Arc<Checker>> = LazyLock::new(|| {
    let bundled = dir("bundled");
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    Arc::new(Checker::new(bundled, dir("user"), cache).unwrap())
});

fn check(text: &str, configured: &str, words: &[String]) -> Checked {
    check_after(text, configured, "sk", None, words)
}

fn check_after(text: &str, configured: &str, fallback: &str, previous: Option<&str>, words: &[String]) -> Checked {
    CHECKER.check_here(text, configured, fallback, previous, words, 5)
}

fn unknown(text: &str, words: &[String]) -> usize {
    english_words::evidence(text, words).unknown
}

fn auto(text: &str) -> Checked {
    check(text, "auto", &[])
}

/// The marked piece, cut out of the text the way Android does it, in UTF-16 units.
fn marked(text: &str, p: &Problem) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[p.start..p.start + p.length]).unwrap()
}

#[test]
fn slovak_typo_has_a_correction() {
    let text = "Toto je nezavisle od počasia.";
    let checked = auto(text);
    assert_eq!(checked.languages(), "sk");
    let p = &checked.problems[0];
    assert!(p.spelling);
    assert_eq!(marked(text, p), "nezavisle");
    assert!(p.replacements.contains(&"nezávisle".to_owned()), "{p:?}");
}

#[test]
fn missing_comma_marks_the_word_before_it() {
    let text = "Myslím že prídeš.";
    let checked = auto(text);
    let p = checked.problems.iter().find(|p| !p.spelling).expect("a comma lint");
    assert_eq!(marked(text, p), "Myslím");
    assert_eq!(p.replacements, ["Myslím,"]);
}

#[test]
fn offsets_are_utf16() {
    let text = "😀😀 Toto je nezavisle od počasia.";
    let checked = auto(text);
    assert!(checked.problems.iter().any(|p| marked(text, p) == "nezavisle"));
}

#[test]
fn english_is_built_in() {
    let text = "This is an independant message about teh weather in the city today.";
    let checked = auto(text);
    assert_eq!(checked.languages(), "en");
    let words: Vec<String> = checked.problems.iter().map(|p| marked(text, p)).collect();
    assert!(words.contains(&"independant".to_owned()), "{words:?}");
}

#[test]
fn short_english_in_a_slovak_phone_is_not_all_red() {
    let checked = auto("See you tomorrow morning");
    assert_eq!(checked.languages(), "en");
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
}

#[test]
fn short_english_with_a_typo_shows_only_the_typo() {
    let text = "See you tomorow morning";
    let checked = auto(text);
    assert_eq!(checked.languages(), "en");
    let words: Vec<String> = checked.problems.iter().map(|p| marked(text, p)).collect();
    assert_eq!(words, ["tomorow"]);
}

/// Android sends the sentence that is being typed, so a text begins as one word and grows, and a
/// short sentence is never sent again together with the next one.
#[test]
fn english_is_not_red_while_it_is_typed() {
    for text in [
        "Nice!", "Now ", "Now I ", "Now I am ", "Now I am hungry.", "Nice! Now I am hungry.", "Thanks!", "Hello",
        "I agree", "No way", "Good job", "My bad", "I am here", "How are you?", "I am on my way",
    ] {
        for previous in [None, Some("sk"), Some("en")] {
            let checked = check_after(text, "auto", "sk", previous, &[]);
            assert!(checked.problems.is_empty(), "{text} after {previous:?}: {:?}", checked.problems);
        }
    }
}

/// These are English words too, but what they lack is Slovak accents.
#[test]
fn slovak_words_without_accents_are_marked() {
    for (text, word) in [("Dam to", "Dam"), ("Mas to", "Mas"), ("Co?", "Co"), ("Su doma", "Su"), ("Ty mas pravdu", "mas")] {
        let checked = auto(text);
        assert_eq!(checked.languages(), "sk", "{text}");
        assert!(checked.problems.iter().any(|p| marked(text, p) == word), "{text}: {:?}", checked.problems);
    }
}

#[test]
fn a_slovak_typo_is_marked_in_a_short_text() {
    for (text, word) in [("Dobrre", "Dobrre"), ("Prídme neskôr", "Prídme"), ("Zajtar", "Zajtar")] {
        let checked = auto(text);
        assert_eq!(checked.languages(), "sk", "{text}");
        assert!(checked.problems.iter().any(|p| marked(text, p) == word), "{text}: {:?}", checked.problems);
    }
}

/// The word list decides about the language, the dictionary marks the words: they must agree.
/// Word by word, because in a sentence other rules mark a "typo" too, in words that exist.
#[test]
fn the_word_list_knows_what_the_english_dictionary_knows() {
    for word in "Nice Now I am hungry tomorow Don’t don't I’m it’s Peter peter London london Monday independant teh THE \
        MEETING e-mail iPhone naša bryndzomila lol café naïve 3rd"
        .split_whitespace()
    {
        let marked = CHECKER.check_english(word, &[], 5).iter().any(|p| p.spelling);
        assert_eq!(unknown(word, &[]) > 0, marked, "{word}");
    }
    // The dictionary marks it because it is not American; for the language it is an English word.
    assert_eq!(unknown("colour", &[]), 0);
    assert_eq!(unknown("see https://example.com or write to me@example.com, 12:30", &[]), 0);
    assert_eq!(unknown("See you tomorow at teh office", &[]), 2);
    assert_eq!(unknown("Our Bryndzomila", &["bryndzomila".into()]), 0);
}

#[test]
fn short_slovak_stays_slovak() {
    for text in ["Ahoj", "Dobre", "Prídem neskôr", "Mama je doma"] {
        let checked = auto(text);
        assert_eq!(checked.languages(), "sk", "{text}");
        assert!(checked.problems.is_empty(), "{text}: {:?}", checked.problems);
    }
}

#[test]
fn the_users_words_are_correct() {
    for (language, text) in [("sk", "Naša bryndzomila je tu."), ("en", "Our bryndzomila is here.")] {
        let without = check(text, language, &[]);
        assert!(without.problems.iter().any(|p| p.spelling), "{language}");
        let with = check(text, language, &["bryndzomila".into()]);
        assert!(!with.problems.iter().any(|p| p.spelling), "{language}: {:?}", with.problems);
    }
}

#[test]
fn a_users_plugin_replaces_the_bundled_one_and_a_broken_file_does_no_harm() {
    let (bundled, user) = (dir("bundled2"), dir("user2"));
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user.clone(), cache).unwrap();
    let origins = |c: &Checker| -> Vec<(String, &'static str)> {
        c.languages().into_iter().map(|l| (l.id, l.origin)).collect()
    };
    assert_eq!(origins(&checker), [("en".into(), "builtin"), ("sk".into(), "bundled")]);

    std::fs::copy(wasm(), user.join("harper-sk.wasm")).unwrap();
    std::fs::write(user.join("harper-de.wasm"), b"not a module").unwrap();
    assert_eq!(origins(&checker), [("en".into(), "builtin"), ("sk".into(), "user")]);
    assert_eq!(checker.check("Mama je doma", "auto", "sk", None, &[], 5).languages(), "sk");
    assert!(checker.inspect(&user.join("harper-de.wasm")).is_err());
    assert_eq!(checker.inspect(&user.join("harper-sk.wasm")).unwrap().id, "sk");
}

/// Each sentence is checked in its own language, and what is wrong in one is marked at its place.
#[test]
fn sentences_of_two_languages_are_each_checked_in_their_own() {
    let text = "😀 Prídem neskôr, lebo mešká vlak. See you tomorow at the office. Toto je nezavisle od počasia.";
    let checked = auto(text);
    assert_eq!(checked.languages(), "sk en sk");
    let words: Vec<String> = checked.problems.iter().map(|p| marked(text, p)).collect();
    assert_eq!(words, ["tomorow", "nezavisle"]);
    // The stretches cover the text, so that Android can cut the English one out.
    let end = checked.stretches.iter().fold(0, |at, s| {
        assert_eq!(s.start, at);
        at + s.length
    });
    assert_eq!(end, text.encode_utf16().count());
}

#[test]
fn a_chosen_language_is_used_for_the_whole_text() {
    let text = "Prídem neskôr. See you tomorrow.";
    let checked = check(text, "sk", &[]);
    assert_eq!(checked.languages(), "sk");
    assert!(checked.problems.iter().any(|p| marked(text, p) == "tomorrow"));
}

#[test]
fn nothing_to_check_is_no_problem() {
    for text in ["", " ", "\n\n", "😀", "123", "https://example.com"] {
        assert!(auto(text).problems.is_empty(), "{text:?}");
    }
}

#[test]
fn slovak_does_not_need_english() {
    for text in ["Toto je nezavisle od počasia.", "Myslím že prídeš.", "Prídem neskôr"] {
        assert_eq!(CHECKER.check(text, "auto", "sk", None, &[], 5).languages(), "sk", "{text}");
    }
}

#[test]
fn slovak_without_diacritics_stays_slovak() {
    let checked = auto("Ahoj uz som na ceste pridem neskor");
    assert_eq!(checked.languages(), "sk");
}

#[test]
fn a_field_can_change_its_language() {
    let after = |text, fallback, previous| check_after(text, "auto", fallback, previous, &[]);
    let slovak = after("Chcem aby bolo teplo.", "sk", Some("en"));
    assert_eq!(slovak.languages(), "sk");
    assert!(slovak.problems.iter().all(|p| !p.spelling), "{:?}", slovak.problems);
    assert_eq!(after("See you tomorrow morning", "sk", Some("sk")).languages(), "en");
    // A plugin that is not there (any more) must not leave the text unchecked.
    assert_eq!(after("Chcem aby bolo teplo.", "sk", Some("de")).languages(), "sk");
}

#[test]
fn an_english_phone_knows_slovak_too() {
    for (text, language) in [
        ("Chcem aby bolo teplo.", "sk"),
        ("Mama je doma", "sk"),
        ("Som na csete", "sk"),
        ("Pošlem to včeer", "sk"),
        ("See you tomorrow", "en"),
        ("Hello", "en"),
        ("Helllo", "en"),
        ("OK", "en"),
    ] {
        assert_eq!(check_after(text, "auto", "en", None, &[]).languages(), language, "{text}");
    }
}

#[test]
fn an_added_language_is_used_for_short_texts_too() {
    let (bundled, user) = (dir("bundled3"), dir("user3"));
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let german = std::env::var_os("HARPER_DE_WASM").expect("set HARPER_DE_WASM");
    std::fs::copy(german, user.join("harper-de.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user, cache).unwrap();
    for (text, language) in [
        ("Wir gehen morgen", "de"),
        ("Wir gehen morgen in die Stadtt und kaufen ein Buch.", "de"),
        ("Chcem aby bolo teplo.", "sk"),
        ("Toto je nezavisle od počasia.", "sk"),
        ("See you tomorow morning", "en"),
        ("This is an independant message about teh weather in the city today.", "en"),
        ("The meeting was moved to Monday, so we have more time for the report.", "en"),
        ("I am in the office until five and then I go home.", "en"),
        ("Zajtra ideme do mesta a potom sa stretneme pri stanici.", "sk"),
        ("Morgen fahren wir in die Stadt und treffen uns am Bahnhof.", "de"),
    ] {
        for previous in [None, Some("sk"), Some("de"), Some("en")] {
            let checked = checker.check(text, "auto", "sk", previous, &[], 5);
            assert_eq!(checked.languages(), language, "{text} after {previous:?}");
        }
    }
}

/// An added language costs memory only when a text may be in it.
#[test]
fn a_language_no_text_needs_is_not_loaded() {
    use std::time::Duration;
    let (bundled, user) = (dir("bundled5"), dir("user5"));
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let german = std::env::var_os("HARPER_DE_WASM").expect("set HARPER_DE_WASM");
    std::fs::copy(german, user.join("harper-de.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user, cache).unwrap();
    let others = || checker.let_go("sk", Duration::from_secs(60));
    for text in ["Ahoj", "Toto je nezavisle od počasia.", "Dobrre", "See you tomorow morning", "I agree"] {
        checker.check(text, "auto", "sk", None, &[], 5);
        assert_eq!(others(), 0, "{text}");
    }
    checker.check("Wir gehen morgen", "auto", "sk", None, &[], 5);
    assert_eq!(others(), 1);
}

/// A language chosen in the settings is used for text in another installed language too, and that
/// language is only loaded for a text neither the chosen one nor English explains.
#[test]
fn a_chosen_language_checks_every_installed_language() {
    use std::time::Duration;
    let (bundled, user) = (dir("bundled8"), dir("user8"));
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let german = std::env::var_os("HARPER_DE_WASM").expect("set HARPER_DE_WASM");
    std::fs::copy(german, user.join("harper-de.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user, cache).unwrap();
    let check = |text: &str, id: &str| checker.check_here(text, id, "sk", None, &[], 9);
    let others = || checker.let_go("sk", Duration::from_secs(60));

    for (text, language, least) in [
        ("Toto je nezavisle od počasia.", "sk", 1),
        ("Prisiel som domov neskoro vecer a hned som zaspal.", "sk", 3),
        ("The meeting was moved to Monday, so we have more time.", "sk", 3),
        ("The meeting was moved to Monday, so we have more time.", "en", 0),
        ("12 + 5", "sk", 0),
    ] {
        let checked = check(text, language);
        assert_eq!(checked.languages(), language, "{text}");
        assert!(checked.problems.len() >= least, "{text}: {:?}", checked.problems);
        assert_eq!(others(), 0, "{text}");
    }
    let german = "Morgen fahren wir in die Stadt und treffen uns am Bahnhof.";
    let checked = check(german, "sk");
    assert_eq!(checked.languages(), "sk");
    assert!(checked.problems.len() > 3, "{:?}", checked.problems);
    assert_eq!(others(), 1);
    assert!(!check("Zajtra ráno ideme všetci na výlet do hôr.", "en").problems.is_empty());
}

/// The neutral app: English until the user adds a file, and again after it is removed.
#[test]
fn an_app_without_a_bundled_language_works() {
    let (bundled, user) = (dir("bundled6"), dir("user6"));
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user.clone(), cache).unwrap();
    let ids = || checker.languages().into_iter().map(|l| l.id).collect::<Vec<_>>();
    let language = |text| checker.check_here(text, "auto", "en", None, &[], 5).languages();
    assert_eq!(ids(), ["en"]);
    assert_eq!(language("See you tomorrow"), "en");
    assert_eq!(language("Mama je doma"), "en");

    let added = user.join("harper-sk.wasm");
    std::fs::copy(wasm(), &added).unwrap();
    assert_eq!(ids(), ["en", "sk"]);
    assert_eq!(language("Mama je doma"), "sk");
    assert_eq!(language("See you tomorrow"), "en");

    std::fs::remove_file(added).unwrap();
    assert_eq!(ids(), ["en"]);
    assert_eq!(language("Mama je doma"), "en");
}

/// Nearly every word would be red, and the field has no quieter way to say that a language is missing.
#[test]
fn a_text_in_a_missing_language_is_not_marked() {
    let foreign = "Holnap reggel mindannyian kirándulni megyünk a hegyekbe.";
    let text = format!("Prídem neskôr. {foreign}");
    for text in [foreign, &text] {
        let checked = auto(text);
        assert!(checked.languages().ends_with('?'), "{text}: {}", checked.languages());
        assert!(checked.problems.is_empty(), "{text}: {:?}", checked.problems);
    }
    // The same with a language chosen in the settings: only what it can check is checked.
    for language in ["sk", "en"] {
        let checked = check(foreign, language, &[]);
        assert_eq!((checked.languages().as_str(), checked.problems.len()), ("?", 0), "{language}");
    }
    let text = format!("Toto je nezavisle od počasia. {foreign} Potom ti zavolám a dohodnneme sa.");
    let checked = check(&text, "sk", &[]);
    assert_eq!(checked.languages(), "sk ? sk");
    let words: Vec<String> = checked.problems.iter().map(|p| marked(&text, p)).collect();
    assert_eq!(words, ["nezavisle", "dohodnneme"]);

    let (bundled, user) = (dir("bundled7"), dir("user7"));
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user.clone(), cache).unwrap();
    let slovak = "Zajtra ráno ideme všetci na výlet do hôr, ale mešká nám vlakk.";
    let checked = checker.check_here(slovak, "auto", "en", None, &[], 5);
    assert_eq!((checked.languages().as_str(), checked.problems.len()), ("?", 0));
    std::fs::copy(wasm(), user.join("harper-sk.wasm")).unwrap();
    let checked = checker.check_here(slovak, "auto", "en", None, &[], 5);
    assert_eq!(checked.languages(), "sk");
    assert!(checked.problems.iter().any(|p| marked(slovak, p) == "vlakk"));
}

#[test]
fn only_the_home_language_stays_in_memory() {
    use std::time::Duration;
    let (bundled, user) = (dir("bundled4"), dir("user4"));
    std::fs::copy(wasm(), bundled.join("harper-sk.wasm")).unwrap();
    let german = std::env::var_os("HARPER_DE_WASM").expect("set HARPER_DE_WASM");
    std::fs::copy(german, user.join("harper-de.wasm")).unwrap();
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache");
    let checker = Checker::new(bundled, user, cache).unwrap();
    let check = |text: &str, id: &str| checker.check(text, id, "sk", None, &[], 5).problems.len();
    let both = || (check("Toto je nezavisle.", "sk"), check("Wir gehen in die Stadtt.", "de"));
    assert_eq!(both(), (1, 1));
    // Used just now: both stay, and German waits for its time.
    assert_eq!(checker.let_go("sk", Duration::from_secs(60)), 1);
    let (sk, de) = (checker.plugin("sk").unwrap(), checker.plugin("de").unwrap());
    // German goes, Slovak is the same as before.
    assert_eq!(checker.let_go("sk", Duration::ZERO), 0);
    assert!(std::sync::Arc::ptr_eq(&sk, &checker.plugin("sk").unwrap()));
    assert!(!std::sync::Arc::ptr_eq(&de, &checker.plugin("de").unwrap()));
    assert_eq!(both(), (1, 1));
    // The same the other way round, and with English at home none of them stays.
    assert_eq!(checker.let_go("de", Duration::ZERO), 0);
    assert!(!std::sync::Arc::ptr_eq(&sk, &checker.plugin("sk").unwrap()));
    assert_eq!(both(), (1, 1));
    assert_eq!(checker.let_go("en", Duration::ZERO), 0);
    assert_eq!(both(), (1, 1));
}
