//! UI language (0.9.0): English or Dutch. English is the source text and the key;
//! `ui/lang/nl.json` maps every English text to its Dutch. The page gets the same
//! file before it loads (`init_script`) and translates itself (`ui/i18n.js`); here
//! it translates what the app shows itself: the tray menu, pop-ups and the error
//! texts commands hand to the page. Logs and the problem report stay English.
//!
//! The test at the bottom fails when a text has no Dutch: every `T("…")` in the
//! page's scripts, every text in index.html and every `i18n::t("…")` here.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

const NL_JSON: &str = include_str!("../../ui/lang/nl.json");
static NL: LazyLock<HashMap<String, String>> = LazyLock::new(|| serde_json::from_str(NL_JSON).unwrap_or_default());
static DUTCH: AtomicBool = AtomicBool::new(false);

/// The language in use: "nl" or "en".
pub fn current() -> &'static str {
    if DUTCH.load(Ordering::Relaxed) {
        "nl"
    } else {
        "en"
    }
}

/// Use `lang` ("en", "nl" or "system") from now on.
pub fn set(lang: &str) {
    DUTCH.store(resolve(lang) == "nl", Ordering::Relaxed);
}

/// The setting as a language: "system" (new installs) follows Windows' display language.
pub fn resolve(lang: &str) -> &'static str {
    match lang {
        "nl" => "nl",
        "system" if system_is_dutch() => "nl",
        _ => "en",
    }
}

#[cfg(windows)]
fn system_is_dutch() -> bool {
    // The primary language of the user's Windows display language (LANG_DUTCH = 0x13).
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x13
}

#[cfg(not(windows))]
fn system_is_dutch() -> bool {
    std::env::var("LANG").map(|l| l.starts_with("nl")).unwrap_or(false)
}

/// The text in the current language.
pub fn t(en: &str) -> String {
    tr(DUTCH.load(Ordering::Relaxed), en)
}

fn tr(dutch: bool, en: &str) -> String {
    if dutch {
        if let Some(s) = NL.get(en) {
            return s.clone();
        }
    }
    en.to_string()
}

/// `t` with `{name}` places filled in.
pub fn tf(en: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    fill(&t(en), args)
}

/// `{name}` places filled in, without translating (for the log).
pub fn fill(text: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut s = text.to_string();
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), &v.to_string());
    }
    s
}

/// Marks a text for the test without translating it (translated later, e.g. a
/// pop-up title that is first used to pick the pop-up's kind).
pub const fn k(en: &'static str) -> &'static str {
    en
}

/// Script run in the page before its own: the Dutch texts and the language.
pub fn init_script(lang: &str) -> String {
    // Texts that name Windows have another wording on Linux.
    let system = if cfg!(windows) { "null" } else { include_str!("../../ui/lang/linux.json") };
    format!("window.CLIPPER_I18N = {{ lang: {}, monthFirst: {}, nl: {}, linux: {system} }};", serde_json::Value::from(resolve(lang)), month_first(), NL_JSON)
}

/// "December 30" instead of "30 December": what the user's own date setting says.
#[cfg(windows)]
fn month_first() -> bool {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SSHORTDATE};
    let mut b = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_SSHORTDATE, Some(&mut b)) };
    n > 0 && short_date_month_first(&String::from_utf16_lossy(&b[..n as usize]))
}

/// "M/d/yyyy" yes, "d-M-yyyy" and "yyyy-MM-dd" no.
#[cfg(any(windows, test))]
fn short_date_month_first(format: &str) -> bool {
    format.trim_start().starts_with('M')
}

#[cfg(not(windows))]
fn month_first() -> bool {
    let set = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let zone = std::fs::read_link("/etc/localtime").map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    linux_month_first(&set, &zone)
}

/// en_US is what most Linux PCs have, also outside America: only with a clock from there it says something.
#[cfg(not(windows))]
fn linux_month_first(locale: &str, zone: &str) -> bool {
    locale.starts_with("en_US") && ["/America/", "/US/", "/Pacific/Honolulu"].iter().any(|z| zone.contains(z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;
    use std::collections::BTreeSet;
    use std::path::Path;

    #[test]
    fn dates_follow_the_users_setting() {
        assert!(short_date_month_first("M/d/yyyy"));
        assert!(!short_date_month_first("d-M-yyyy") && !short_date_month_first("yyyy-MM-dd"));
        #[cfg(not(windows))]
        {
            assert!(linux_month_first("en_US.UTF-8", "/usr/share/zoneinfo/America/New_York"));
            assert!(!linux_month_first("en_US.UTF-8", "/usr/share/zoneinfo/Europe/Amsterdam"));
            assert!(!linux_month_first("nl_NL.UTF-8", "/usr/share/zoneinfo/America/New_York"));
        }
    }

    fn unescape(s: &str) -> String {
        let mut out = String::new();
        let mut it = s.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(o) => out.push(o),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    fn norm(s: &str) -> String {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn decode(s: &str) -> String {
        s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", "\u{a0}").replace("&amp;", "&")
    }

    fn worth(s: &str) -> bool {
        let b = s.as_bytes();
        b.windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_lowercase())
    }

    /// Keys in the page's scripts: T/TH/TF/K("…"[, "ctx"]) and TP(n, "…", "…").
    fn js_keys(src: &str, out: &mut BTreeSet<String>) {
        let lit = r#"(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|`((?:\\.|[^`\\$])*)`)"#;
        let one = Regex::new(&format!(r"\b(?:T|TH|TF|K)\(\s*{lit}(?:\s*,\s*{lit})?")).unwrap();
        let pick = |c: &regex::Captures, i: usize| (i..i + 3).find_map(|j| c.get(j)).map(|m| unescape(m.as_str()));
        for c in one.captures_iter(src) {
            let en = pick(&c, 1).unwrap();
            out.insert(match pick(&c, 4) {
                Some(ctx) => format!("{en}|{ctx}"),
                None => en,
            });
        }
        let plural = Regex::new(&format!(r"\bTP\([^,()]+(?:\([^()]*\))?[^,()]*,\s*{lit}\s*,\s*{lit}")).unwrap();
        for c in plural.captures_iter(src) {
            out.insert(pick(&c, 1).unwrap());
            out.insert(pick(&c, 4).unwrap());
        }
    }

    /// Keys in index.html, found the way ui/i18n.js finds them (`scan`).
    fn html_keys(src: &str, out: &mut BTreeSet<String>) {
        let tag = Regex::new(r#"(?s)<(/?)([a-zA-Z][a-zA-Z0-9-]*)((?:[^>"']|"[^"]*"|'[^']*')*?)(/?)>|<!--.*?-->"#).unwrap();
        let attr = Regex::new(r#"([a-zA-Z-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'))?"#).unwrap();
        const VOID: [&str; 8] = ["input", "img", "meta", "link", "br", "hr", "source", "col"];
        const SKIP: [&str; 6] = ["script", "style", "code", "kbd", "textarea", "svg"];
        // Open elements: (tag, skipped).
        let mut stack: Vec<(String, bool)> = vec![];
        let mut skip = 0usize;
        let mut whole: Option<(usize, String, usize)> = None; // (stack depth, text, placeholders)
        let mut at = 0;
        let body = src.find("<body").unwrap_or(0);
        // Text of a data-t element's own (not its children's) goes into its sentence.
        let text = |t: &str, skip: usize, depth: usize, whole: &mut Option<(usize, String, usize)>, out: &mut BTreeSet<String>| {
            if skip > 0 {
                return;
            }
            let t = decode(t);
            match whole {
                Some((d, buf, _)) if depth == *d + 1 => buf.push_str(&t),
                _ => {
                    if worth(&t) {
                        out.insert(norm(&t));
                    }
                }
            }
        };
        for m in tag.captures_iter(&src[body..]) {
            let all = m.get(0).unwrap();
            text(&src[body + at..body + all.start()], skip, stack.len(), &mut whole, out);
            at = all.end();
            let Some(name) = m.get(2) else { continue }; // a comment
            let name = name.as_str().to_ascii_lowercase();
            if m.get(1).map(|c| c.as_str()) == Some("/") {
                if let Some(i) = stack.iter().rposition(|(n, _)| *n == name) {
                    while stack.len() > i {
                        let (_, s) = stack.pop().unwrap();
                        if s {
                            skip -= 1;
                        }
                        if whole.as_ref().is_some_and(|(d, _, _)| *d == stack.len()) {
                            let (_, buf, _) = whole.take().unwrap();
                            out.insert(norm(&buf));
                        }
                    }
                }
                continue;
            }
            let attrs = m.get(3).map(|a| a.as_str()).unwrap_or("");
            let mut no_t = false;
            let mut is_whole = false;
            let mut found = vec![];
            for a in attr.captures_iter(attrs) {
                let k = a[1].to_ascii_lowercase();
                let v = a.get(2).or(a.get(3)).map(|v| decode(v.as_str())).unwrap_or_default();
                match k.as_str() {
                    "data-no-t" => no_t = true,
                    "data-t" => is_whole = true,
                    "title" | "placeholder" | "aria-label" | "alt" | "data-title" if worth(&v) => found.push(norm(&v)),
                    _ => {}
                }
            }
            let skipped = SKIP.contains(&name.as_str()) || no_t;
            // A textarea's placeholder is translated; only its content is not.
            if skip == 0 && (!skipped || (name == "textarea" && !no_t)) {
                out.extend(found);
            }
            // A child element of a data-t element is a {n} in its text.
            if let Some((d, buf, n)) = whole.as_mut() {
                if stack.len() == *d + 1 {
                    buf.push_str(&format!("{{{n}}}"));
                    *n += 1;
                }
            }
            if VOID.contains(&name.as_str()) || m.get(4).is_some_and(|s| s.as_str() == "/") {
                continue;
            }
            if skipped {
                skip += 1;
            }
            stack.push((name, skipped));
            if is_whole && skip == 0 && whole.is_none() {
                whole = Some((stack.len() - 1, String::new(), 0));
            }
        }
    }

    /// Keys in the app's own code: i18n::t / tf / k("…").
    fn rust_keys(src: &str, out: &mut BTreeSet<String>) {
        let re = Regex::new(r#"(?:i18n::(?:t|tf|k)\(|report_error_t\([^,]+,)\s*"((?:\\.|[^"\\])*)""#).unwrap();
        for c in re.captures_iter(src) {
            out.insert(unescape(&c[1]));
        }
    }

    /// Every script of the page, so a new file can't be forgotten in the lists below.
    fn page_scripts() -> Vec<std::path::PathBuf> {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("ui");
        let own = |p: &Path| p.extension().is_some_and(|e| e == "js") && !p.ends_with("i18n.js") && !p.ends_with("accent.js");
        std::fs::read_dir(ui).unwrap().flatten().map(|e| e.path()).filter(|p| own(p)).collect()
    }

    fn all_keys() -> BTreeSet<String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut keys = BTreeSet::new();
        for f in ["main.js", "library.js", "settings-view.js", "months.js", "player.js", "timeline.js", "studio.js", "panels.js", "camera.js", "videos.js", "tools.js", "send.js", "editor.js", "clipcam.js", "setup.js", "select.js", "toast.js"] {
            js_keys(&std::fs::read_to_string(root.join("ui").join(f)).unwrap(), &mut keys);
        }
        for f in page_scripts() {
            js_keys(&std::fs::read_to_string(f).unwrap(), &mut keys);
        }
        html_keys(&std::fs::read_to_string(root.join("ui/index.html")).unwrap(), &mut keys);
        let mut dirs = vec![root.join("src-tauri/src")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("i18n.rs") {
                    rust_keys(&std::fs::read_to_string(&p).unwrap(), &mut keys);
                }
            }
        }
        keys
    }

    #[test]
    fn every_text_has_dutch() {
        let keys = all_keys();
        let missing: Vec<_> = keys.iter().filter(|k| !NL.contains_key(k.as_str())).collect();
        assert!(missing.is_empty(), "{} texts have no Dutch in ui/lang/nl.json:\n{}", missing.len(), missing.iter().map(|k| format!("  {k:?}")).collect::<Vec<_>>().join("\n"));
        // Old texts the code no longer uses only make the file harder to keep up.
        let unused: Vec<_> = NL.keys().filter(|k| !keys.contains(k.as_str())).collect();
        assert!(unused.is_empty(), "ui/lang/nl.json has texts nothing uses:\n{}", unused.iter().map(|k| format!("  {k:?}")).collect::<Vec<_>>().join("\n"));
    }

    /// The page's scripts share one scope: a second function with the same name silently replaces the
    /// first, and next to a `const` or `let` of that name the whole second file doesn't load.
    #[test]
    fn no_name_is_declared_twice() {
        let decl = Regex::new(r"(?m)^(?:(?:async )?function\*? ?|(?:const|let|var|class) )([\w$]+)").unwrap();
        let mut seen = std::collections::HashMap::new();
        for f in page_scripts().into_iter().filter(|f| !f.ends_with("toast.js")) {
            for c in decl.captures_iter(&std::fs::read_to_string(&f).unwrap()) {
                if let Some(other) = seen.insert(c[1].to_string(), f.clone()) {
                    panic!("{} is in both {} and {}", &c[1], other.display(), f.display());
                }
            }
        }
    }

    #[test]
    fn new_scripts_are_written_out() {
        let call = Regex::new(r#"\b(?:T|TF|TH|TP)\((?:[^)"'`]|"[^"]*"|'[^']*')*\?\s*["'`]"#).unwrap();
        for f in page_scripts() {
            for (i, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
                assert!(!call.is_match(line), "{}:{}: put each text in its own T(\"…\"): {}", f.display(), i + 1, line.trim());
            }
        }
    }

    /// `T(a ? "x" : "y")` works, but this test can't see "x" and "y": write `a ? T("x") : T("y")`.
    #[test]
    fn page_texts_are_written_out() {
        let call = Regex::new(r#"\b(?:T|TF|TH|TP)\((?:[^)"'`]|"[^"]*"|'[^']*')*\?\s*["'`]"#).unwrap();
        for f in ["main.js", "library.js", "settings-view.js", "months.js", "player.js", "timeline.js", "studio.js", "panels.js", "camera.js", "videos.js", "tools.js", "send.js", "editor.js", "setup.js"] {
            let path = format!("{}/../ui/{f}", env!("CARGO_MANIFEST_DIR"));
            let text = std::fs::read_to_string(&path).unwrap();
            for (i, line) in text.lines().enumerate() {
                assert!(!call.is_match(line), "ui/{f}:{}: put each text in its own T(\"…\"): {}", i + 1, line.trim());
            }
        }
    }

    #[test]
    fn dutch_keeps_the_places() {
        let place = Regex::new(r"\{\w+\}").unwrap();
        for (en, nl) in NL.iter() {
            let a: BTreeSet<_> = place.find_iter(en).map(|m| m.as_str()).collect();
            let b: BTreeSet<_> = place.find_iter(nl).map(|m| m.as_str()).collect();
            assert_eq!(a, b, "{en:?} → {nl:?}");
            assert!(!nl.trim().is_empty(), "empty Dutch for {en:?}");
        }
    }

    #[test]
    fn file_parses() {
        let v: serde_json::Value = serde_json::from_str(NL_JSON).expect("ui/lang/nl.json is not valid JSON");
        assert!(v.as_object().is_some_and(|o| o.values().all(|x| x.is_string())));
    }

    #[test]
    fn translates_and_fills_in() {
        // Not through set(): other tests run at the same time and expect English.
        let en = NL.keys().find(|k| !k.contains('{')).cloned().unwrap();
        assert_eq!(tr(true, &en), NL[&en]);
        assert_eq!(tr(true, "a text nobody translated"), "a text nobody translated");
        assert_eq!(tr(false, &en), en);
        assert_eq!(tf("{a} and {b}", &[("a", &1), ("b", &"two")]), "1 and two");
    }

    #[test]
    fn finds_keys_like_the_page() {
        let mut k = BTreeSet::new();
        js_keys(r#"T("One") TH('Two', "ctx") TF(`Three {n}`, { n }) TP(list.length, "{n} clip", "{n} clips") K("Four") T(`no ${x}`)"#, &mut k);
        let want: BTreeSet<String> = ["One", "Two|ctx", "Three {n}", "{n} clip", "{n} clips", "Four"].iter().map(|s| s.to_string()).collect();
        assert_eq!(k, want);
        let mut h = BTreeSet::new();
        html_keys(
            r#"<body><b title="Tip &amp; more">Only games <em>recommended</em></b><kbd>F8</kbd><code>C:\x</code>
            <li data-t="">Press <kbd id="k">F8</kbd> now.</li><span data-no-t>English</span><svg><title>x y</title></svg>
            <section data-title="Welcome"><input placeholder="Filter…"></section></body>"#,
            &mut h,
        );
        let want: BTreeSet<String> = ["Tip & more", "Only games", "recommended", "Press {0} now.", "Welcome", "Filter…"].iter().map(|s| s.to_string()).collect();
        assert_eq!(h, want);
    }
}
