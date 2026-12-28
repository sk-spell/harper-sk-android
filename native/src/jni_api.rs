//! The functions `sk.spell.harper.HarperNative` calls. Answers are JSON. No panic crosses into
//! Java: every entry point catches it and answers `null`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};

use crate::Checker;

static CHECKER: OnceLock<Checker> = OnceLock::new();

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(Into::into)
}

fn answer(env: &mut JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Option<String>) -> jstring {
    catch_unwind(AssertUnwindSafe(|| {
        let text = f(env)?;
        env.new_string(text).ok().map(|s| s.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_init(
    mut env: JNIEnv,
    _: JClass,
    bundled: JString,
    user: JString,
    cache: JString,
) -> jboolean {
    let ready = catch_unwind(AssertUnwindSafe(|| {
        if CHECKER.get().is_some() {
            return true;
        }
        let mut path = |s| string(&mut env, s).map(PathBuf::from);
        let (Some(bundled), Some(user), Some(cache)) = (path(&bundled), path(&user), path(&cache))
        else {
            return false;
        };
        match Checker::new(bundled, user, cache) {
            Ok(checker) => {
                let _ = CHECKER.set(checker);
                true
            }
            Err(_) => false,
        }
    }));
    ready.unwrap_or(false).into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_check(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
    configured: JString,
    fallback: JString,
    previous: JString,
    user_words: JString,
    limit: jint,
) -> jstring {
    answer(&mut env, |env| {
        let text = string(env, &text)?;
        let configured = string(env, &configured)?;
        let fallback = string(env, &fallback)?;
        let previous = string(env, &previous);
        let words: Vec<String> = string(env, &user_words)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let checked = CHECKER.get()?.check(
            &text,
            &configured,
            &fallback,
            previous.as_deref(),
            &words,
            limit.max(0) as usize,
        );
        serde_json::to_string(&checked).ok()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_checkEnglish(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
    user_words: JString,
    limit: jint,
) -> jstring {
    answer(&mut env, |env| {
        let text = string(env, &text)?;
        let words: Vec<String> = string(env, &user_words)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let checked = CHECKER.get()?.check_english(&text, &words, limit.max(0) as usize);
        serde_json::to_string(&checked).ok()
    })
}

/// The languages at hand. Loads every plugin, so not for the main thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_languages(
    mut env: JNIEnv,
    _: JClass,
) -> jstring {
    answer(&mut env, |_| {
        serde_json::to_string(&CHECKER.get()?.languages()).ok()
    })
}

/// `{"Ok": language}` or `{"Err": message}` for a file the user wants to add.
#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_inspect(
    mut env: JNIEnv,
    _: JClass,
    path: JString,
) -> jstring {
    answer(&mut env, |env| {
        let path = string(env, &path)?;
        serde_json::to_string(&CHECKER.get()?.inspect(Path::new(&path))).ok()
    })
}

/// See `Checker::let_go`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_sk_spell_harper_HarperNative_letGo(
    mut env: JNIEnv,
    _: JClass,
    home: JString,
    idle_ms: jint,
) -> jint {
    let left = catch_unwind(AssertUnwindSafe(|| {
        let home = string(&mut env, &home)?;
        let idle = Duration::from_millis(idle_ms.max(0) as u64);
        Some(CHECKER.get()?.let_go(&home, idle) as jint)
    }));
    left.ok().flatten().unwrap_or(0)
}
