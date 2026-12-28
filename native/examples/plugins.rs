//! `plugins <dir> <text>...`: how sure each plugin is, what it does not know, and how long it takes.
use std::time::Instant;
fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("plugin dir"));
    let checker = harper_android::Checker::new(dir, "/nonexistent".into(), std::env::temp_dir().join("ask-cache")).unwrap();
    for id in ["sk", "de"] {
        let t = Instant::now();
        checker.plugin(id).unwrap();
        println!("load {id} {:?}", t.elapsed());
    }
    for text in args {
        println!("## {text}");
        for id in ["sk", "de"] {
            let plugin = checker.plugin(id).unwrap();
            let t = Instant::now();
            let sure = plugin.detect_with_ratio(&text, None);
            let detected = t.elapsed();
            let t = Instant::now();
            let lints = plugin.lint(&harper_plugin_api::LintRequest::plain(&*text)).unwrap();
            let words: Vec<String> = lints.iter().map(|l| text.chars().skip(l.span.0).take(l.span.1 - l.span.0).collect()).collect();
            println!("  {id}: sure {sure:?} in {detected:?}, lint {:?}: {words:?}", t.elapsed());
        }
        let t = Instant::now();
        let c = checker.check(&text, "auto", "sk", None, &[], 5);
        println!("  app: {} {:?} in {:?}", c.language, c.problems.iter().map(|p| p.start).collect::<Vec<_>>(), t.elapsed());
        println!("  English does not know {}", harper_android::english_words::unknown(&text, &[]));
    }
    let own = || {
        let s = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
        s.lines().find(|l| l.starts_with("Anonymous:")).unwrap().to_owned()
    };
    println!("all used    {}", own());
    checker.let_go("sk", std::time::Duration::ZERO);
    println!("only sk     {}", own());
}
