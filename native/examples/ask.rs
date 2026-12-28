//! `ask <dir with harper-*.wasm> <text>...`: what the plugin itself says, and what the app shows.
//! `HARPER_FALLBACK` is the language of the phone, `sk` by default.
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("plugin dir"));
    let fallback = std::env::var("HARPER_FALLBACK").unwrap_or_else(|_| "sk".into());
    let cache = std::env::temp_dir().join("ask-cache");
    let checker = harper_android::Checker::new(dir, "/nonexistent".into(), cache).unwrap();
    for text in args {
        println!("## {text}");
        let sk = checker.plugin("sk").unwrap();
        println!("detect: {:?}", sk.detect_with_ratio(&text, None));
        for l in sk.lint(&harper_plugin_api::LintRequest::plain(&*text)).unwrap() {
            println!("  plugin: {:?} {} {} {:?}", l.span, l.kind, l.rule, l.suggestions);
        }
        let mut checked = checker.check(&text, "auto", &fallback, None, &[], 5);
        if checked.language == "en" {
            checked = checker.check_english(&text, &[], 5);
        }
        let marked: Vec<String> = checked
            .problems
            .iter()
            .map(|p| {
                let units: Vec<u16> = text.encode_utf16().skip(p.start).take(p.length).collect();
                String::from_utf16_lossy(&units)
            })
            .collect();
        println!("  app: {}, underlined {marked:?}", checked.language);
    }
}
