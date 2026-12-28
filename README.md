# Harper SK for Android

An unofficial spell checker service for Android, built on [Harper](https://github.com/Automattic/harper).
It underlines typos and grammar mistakes in apps that use the system spell checker, with any
keyboard. Slovak and English are inside, other languages can be added from a `.wasm` file. The app
has no permission to use the internet.

The first preview, 0.2.0, was published with the Slovak module:
[Harper SK for Android 0.2.0-preview](https://github.com/sk-spell/harper-sk/releases/tag/android-v0.2.0-preview).

Android 8.0 or newer, 64-bit ARM. Tried so far on one phone: Redmi Note 10 Pro, LineageOS 23.2
(Android 16).

## Switching it on

1. Install the APK and open Harper SK. The first start takes 10 to 20 seconds.
2. Press "Open system settings" and choose Harper SK as the default spell checker. Android warns
   that a spell checker may collect what you type; it says so about every spell checker.
3. On the same page, under languages, choose "All languages (automatic)". Android goes back to
   "Use system languages" whenever the spell checker is changed.
4. Tap an underlined word to see the corrections.

### Word suggestions of the keyboard

The words offered above the keys while you type come from the keyboard, not from Harper SK. If the
keyboard also replaces words by itself, Harper SK sees only the replaced text. Harper SK works the
same with this switched off.

- AnySoftKeyboard: Language → "Configure correction behavior and other dictionaries" → "Show
  suggestions". Switching it off also stops the automatic replacing.
- Other keyboards: look for word suggestions and automatic correction in their settings.

## Where it works

Checked on 2026-12-26 with 0.2.0-preview: Thunderbird, Beeper and Fossify Notes underline.
Firefox does not underline in web pages (text areas and rich text fields).

## Building

Everything is built from source, the Slovak module too: it is the git submodule `harper-sk`. Clone
with `--recurse-submodules`. Needed are Rust of the version in `scripts/rust-version` with the targets
`aarch64-linux-android` and `wasm32-unknown-unknown`, a C compiler, the Android SDK with NDK
29.0.14206865 (`ANDROID_HOME`, `ANDROID_NDK_HOME`), JDK 21 and Gradle 9.9.4.

`./build.sh` makes `build/outputs/apk/release/harper-android-release-unsigned.apk`. The same commit
is meant to give the same file, byte for byte, so that a published APK can be checked by building it
again. So far this was tried on one computer, directly and in the build image of F-Droid. For that
`patches/blanket` replaces a macro that writes its output in another order in every build. The
published 0.2.0-preview is older than this and cannot be built again exactly.

## Releasing

1. Raise `versionCode` (always) and `versionName` in `build.gradle.kts`, and write what is new in
   `fastlane/metadata/android/{en-US,sk}/changelogs/<versionCode>.txt` (at most 500 characters).
   For a new Slovak module move the submodule to its commit.
2. `./build.sh`, then the tests with the module it built:
   `cd native; HARPER_SK_WASM=$PWD/../src/main/assets/harper-sk.wasm HARPER_DE_WASM=… cargo test --test checker`
3. Commit and tag `v<versionName>`. The APK must be built from the tagged commit.
4. `./sign.sh <key.p12> <out.apk>` signs it with the release key and prints the SHA-256. It takes the
   alias and the password of the key from the environment variables `HARPER_KEY_ALIAS` and
   `HARPER_KEY_PASSWORD`; let a password manager set them. The certificate must be
   `41374e8ed1646a6897d6b8106b63199d170103df889f9231c736dcc143e2fd73`; Android refuses an update
   signed with any other.
5. Install the signed APK over the previous version (`adb install -r`), then look at the
   underlines in the app's own field and in one other app.

The key was made once with `make-key.sh`. Losing the key file or its password means no more updates.

## Licences

The app's own code is under the Apache License 2.0 (`LICENSE`). The Slovak module contains data under
the Mozilla Public License 2.0 and CC BY-SA 4.0; `licenses/NOTICE` says what comes from where.
`patches/blanket` is under the MIT License (`patches/blanket/COPYING`).
