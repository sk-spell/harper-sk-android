//! Writes the words of Harper's English dictionary as a compact set. The dictionary itself takes
//! about 190 MB in memory, so the app keeps it in a process of its own; whether a text is English
//! has to be known without it.

use harper_core::spell::{Dictionary, FstDictionary};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let mut words: Vec<String> = FstDictionary::curated()
        .words_iter()
        .map(|word| word.iter().collect())
        .collect();
    words.sort_unstable();
    words.dedup();
    let set = fst::Set::from_iter(words).expect("sorted");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    std::fs::write(out.join("english-words.fst"), set.as_fst().as_bytes()).expect("write");
}
