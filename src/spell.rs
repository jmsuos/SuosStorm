//! Spellingcontrole, zoals de *Typo*-controle in PhpStorm: woorden in commentaar,
//! strings en tekstbestanden (Markdown, platte tekst) worden nagekeken met de
//! spellingcontrole van het systeem:
//! - Windows: de ingebouwde spellingcontrole (`ISpellChecker`) voor elke geïnstalleerde taal
//!   uit `LANGS` (Nederlands en Engels);
//! - macOS: `NSSpellChecker`;
//! - Linux: `hunspell` (of `aspell`) als proces, met de woordenboeken die geïnstalleerd zijn.
//!
//! Een woord is goed als één van de talen het goedkeurt. Eigen woorden staan in
//! `Persist::spell_words`. Woorden in code (`camelCase`) worden in delen gesplitst.

use crate::highlight::{self, Kind, Lang};
use std::collections::{HashMap, HashSet};

/// Talen in volgorde van voorkeur (BCP-47).
#[cfg(windows)]
pub const LANGS: &[&str] = &["nl-NL", "en-US", "en-GB"];

/// Een woord om na te kijken: byte-bereik in de tekst.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Verzamelt de woorden die nagekeken moeten worden.
pub fn words(text: &str, lang: Lang) -> Vec<Word> {
    let prose = matches!(lang, Lang::Markdown | Lang::Plain);
    let mut out = Vec::new();
    if prose {
        // Markdown: niet in codeblokken en `code`
        let mut in_fence = false;
        let mut off = 0;
        for line in text.split_inclusive('\n') {
            let t = line.trim_start();
            if t.starts_with("```") || t.starts_with("~~~") {
                in_fence = !in_fence;
            } else if !in_fence && !(lang == Lang::Markdown && line.starts_with("    ")) {
                let mut in_code = false;
                let mut seg = off;
                for (i, ch) in line.char_indices() {
                    if ch == '`' && lang == Lang::Markdown {
                        if !in_code {
                            scan(text, seg, off + i, &mut out);
                        }
                        in_code = !in_code;
                        seg = off + i + 1;
                    }
                }
                if !in_code {
                    scan(text, seg, off + line.len(), &mut out);
                }
            }
            off += line.len();
        }
        return out;
    }
    for (s, e, k) in highlight::highlight(text, lang) {
        if matches!(k, Kind::Comment | Kind::Str) {
            scan(text, s, e, &mut out);
        }
    }
    out
}

/// Zoekt woorden in `text[s..e]` en splitst `camelCase`.
fn scan(text: &str, s: usize, e: usize, out: &mut Vec<Word>) {
    let seg = &text[s..e];
    let b = seg.as_bytes();
    let mut i = 0;
    while i < seg.len() {
        let ch = seg[i..].chars().next().unwrap();
        if !ch.is_alphabetic() {
            i += ch.len_utf8();
            continue;
        }
        // token: letters, cijfers, _, en ' of - tussen letters
        let start = i;
        let mut j = i;
        while j < seg.len() {
            let c = seg[j..].chars().next().unwrap();
            let next_alpha = seg[j + c.len_utf8()..].chars().next().map(|n| n.is_alphabetic()).unwrap_or(false);
            if c.is_alphanumeric() || c == '_' || ((c == '\'' || c == '’') && next_alpha && j > start) {
                j += c.len_utf8();
            } else {
                break;
            }
        }
        let tok = &seg[start..j];
        i = j;
        // paden, URL's, e-mail, variabelen, escapes en bestandsnamen overslaan
        let before = seg[..start].chars().next_back();
        let after = seg[j..].chars().next();
        let after2 = seg[j..].chars().nth(1);
        let glued = |c: Option<char>| matches!(c, Some('/' | '\\' | '@' | '$' | '%' | '#' | '&' | '='));
        if glued(before) || glued(after) || matches!(after, Some(':')) && matches!(after2, Some('/')) {
            continue;
        }
        if matches!(before, Some('.')) && start >= 2 && b.get(start - 2).map(|c| c.is_ascii_alphanumeric()).unwrap_or(false) {
            continue; // bestand.ext, object.eigenschap
        }
        if matches!(after, Some('.')) && after2.map(|c| c.is_ascii_alphanumeric()).unwrap_or(false) {
            continue;
        }
        if tok.chars().any(|c| c.is_ascii_digit() || c == '_') {
            continue;
        }
        for (ps, pe) in camel_parts(tok) {
            let w = &tok[ps..pe];
            if w.chars().count() < 3 || w.chars().all(|c| c.is_uppercase()) {
                continue;
            }
            out.push(Word { start: s + start + ps, end: s + start + pe, text: w.to_string() });
        }
    }
}

/// `getUserName` → get, User, Name; `HTTPServer` → HTTP, Server.
fn camel_parts(tok: &str) -> Vec<(usize, usize)> {
    let cs: Vec<(usize, char)> = tok.char_indices().collect();
    let mut parts = Vec::new();
    let mut st = 0;
    for k in 1..cs.len() {
        let (prev, cur) = (cs[k - 1].1, cs[k].1);
        let next = cs.get(k + 1).map(|x| x.1);
        let boundary = (prev.is_lowercase() && cur.is_uppercase())
            || (prev.is_uppercase() && cur.is_uppercase() && next.map(|n| n.is_lowercase()).unwrap_or(false));
        if boundary {
            parts.push((cs[st].0, cs[k].0));
            st = k;
        }
    }
    parts.push((cs[st].0, tok.len()));
    parts
}

/// Spellingcontrole met cache. `check` kijkt alleen woorden na die nog niet bekend zijn.
pub struct Speller {
    backend: Option<Backend>,
    cache: HashMap<String, bool>,
    /// talen die het systeem kan nakijken
    pub langs: Vec<String>,
    /// waarom er geen controle is (als `backend` ontbreekt)
    pub missing: String,
}

impl Speller {
    pub fn new() -> Self {
        match Backend::new() {
            Ok((b, langs)) => Speller { backend: Some(b), cache: HashMap::new(), langs, missing: String::new() },
            Err(e) => Speller { backend: None, cache: HashMap::new(), langs: Vec::new(), missing: e },
        }
    }

    /// Zonder systeemcontrole (tests): alles is goed behalve woorden uit `wrong`.
    #[cfg(test)]
    pub fn fake(wrong: &[&str]) -> Self {
        Speller { backend: Some(Backend::Fake(wrong.iter().map(|s| s.to_lowercase()).collect())), cache: HashMap::new(), langs: vec!["test".into()], missing: String::new() }
    }

    pub fn available(&self) -> bool {
        self.backend.is_some()
    }

    /// Geeft per woord of het goed is; `None` als het (nog) niet is nagekeken omdat het
    /// budget op is. `user` zijn eigen woorden (kleine letters).
    pub fn check(&mut self, words: &[&str], user: &HashSet<String>, budget: &mut usize) -> Vec<Option<bool>> {
        let Some(b) = &mut self.backend else { return vec![Some(true); words.len()] };
        let mut todo: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for w in words {
            if !self.cache.contains_key(*w) && !user.contains(&w.to_lowercase()) && seen.insert(*w) {
                todo.push(w.to_string());
            }
        }
        todo.truncate(*budget);
        *budget -= todo.len();
        if !todo.is_empty() {
            let res = b.check(&todo);
            for (w, ok) in todo.into_iter().zip(res) {
                self.cache.insert(w, ok);
            }
        }
        words
            .iter()
            .map(|w| if user.contains(&w.to_lowercase()) { Some(true) } else { self.cache.get(*w).copied() })
            .collect()
    }

    pub fn suggest(&mut self, word: &str) -> Vec<String> {
        let Some(b) = &mut self.backend else { return Vec::new() };
        let mut v = b.suggest(word);
        let mut seen = HashSet::new();
        v.retain(|s| s != word && seen.insert(s.clone()));
        v.truncate(8);
        v
    }
}

// ───────────── systeemcontrole ─────────────

enum Backend {
    #[cfg(windows)]
    Win(Vec<windows::Win32::Globalization::ISpellChecker>),
    #[cfg(target_os = "macos")]
    Mac(MacSpell),
    #[cfg(all(unix, not(target_os = "macos")))]
    Ispell(IspellProc),
    #[cfg(test)]
    Fake(HashSet<String>),
}

impl Backend {
    fn new() -> Result<(Backend, Vec<String>), String> {
        #[cfg(windows)]
        return win::new();
        #[cfg(target_os = "macos")]
        return MacSpell::new().map(|(m, l)| (Backend::Mac(m), l));
        #[cfg(all(unix, not(target_os = "macos")))]
        return IspellProc::new().map(|(p, l)| (Backend::Ispell(p), l));
        #[allow(unreachable_code)]
        Err("Geen spellingcontrole op dit systeem.".into())
    }

    fn check(&mut self, words: &[String]) -> Vec<bool> {
        match self {
            #[cfg(windows)]
            Backend::Win(cs) => words.iter().map(|w| cs.iter().any(|c| win::ok(c, w))).collect(),
            #[cfg(target_os = "macos")]
            Backend::Mac(m) => words.iter().map(|w| m.ok(w)).collect(),
            #[cfg(all(unix, not(target_os = "macos")))]
            Backend::Ispell(p) => p.check(words),
            #[cfg(test)]
            Backend::Fake(wrong) => words.iter().map(|w| !wrong.contains(&w.to_lowercase())).collect(),
        }
    }

    fn suggest(&mut self, word: &str) -> Vec<String> {
        match self {
            #[cfg(windows)]
            Backend::Win(cs) => cs.iter().flat_map(|c| win::suggest(c, word)).collect(),
            #[cfg(target_os = "macos")]
            Backend::Mac(m) => m.suggest(word),
            #[cfg(all(unix, not(target_os = "macos")))]
            Backend::Ispell(p) => p.suggest(word),
            #[cfg(test)]
            Backend::Fake(_) => {
                let _ = word;
                vec!["voorbeeld".into()]
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};

    pub fn new() -> Result<(Backend, Vec<String>), String> {
        unsafe {
            // de UI-draad is al geïnitialiseerd (STA); een tweede keer is onschuldig
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let f: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("Spellingcontrole van Windows niet beschikbaar: {e}"))?;
            let mut cs = Vec::new();
            let mut langs = Vec::new();
            for l in LANGS {
                let tag = HSTRING::from(*l);
                if f.IsSupported(&tag).map(|b| b.as_bool()).unwrap_or(false) {
                    if let Ok(c) = f.CreateSpellChecker(&tag) {
                        cs.push(c);
                        langs.push(l.to_string());
                    }
                }
            }
            if cs.is_empty() {
                return Err("Windows heeft geen spellingcontrole voor Nederlands of Engels (Instellingen → Tijd en taal → Taal).".into());
            }
            Ok((Backend::Win(cs), langs))
        }
    }

    pub fn ok(c: &ISpellChecker, w: &str) -> bool {
        unsafe {
            let Ok(errs) = c.Check(&HSTRING::from(w)) else { return true };
            let mut e: Option<ISpellingError> = None;
            let hr = errs.Next(&mut e);
            !(hr.is_ok() && e.is_some())
        }
    }

    pub fn suggest(c: &ISpellChecker, w: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let Ok(en) = c.Suggest(&HSTRING::from(w)) else { return out };
            loop {
                let mut item = [PWSTR::null()];
                let mut n = 0u32;
                let hr = en.Next(&mut item, Some(&mut n));
                if hr.is_err() || n == 0 || item[0].is_null() {
                    break;
                }
                if let Ok(s) = item[0].to_string() {
                    out.push(s);
                }
                CoTaskMemFree(Some(item[0].0 as *const _));
                if out.len() >= 8 {
                    break;
                }
            }
        }
        out
    }
}

#[cfg(target_os = "macos")]
struct MacSpell {
    checker: objc2::rc::Retained<objc2_app_kit::NSSpellChecker>,
    langs: Vec<objc2::rc::Retained<objc2_foundation::NSString>>,
    tag: isize,
}

#[cfg(target_os = "macos")]
impl MacSpell {
    fn new() -> Result<(MacSpell, Vec<String>), String> {
        use objc2_app_kit::NSSpellChecker;
        use objc2_foundation::NSString;
        unsafe {
            let checker = NSSpellChecker::sharedSpellChecker();
            let avail: Vec<String> = checker.availableLanguages().iter().map(|s| s.to_string()).collect();
            let mut langs = Vec::new();
            let mut names = Vec::new();
            for want in ["nl", "en"] {
                if let Some(a) = avail.iter().find(|a| a.as_str() == want || a.starts_with(&format!("{want}_"))) {
                    langs.push(NSString::from_str(a));
                    names.push(a.clone());
                }
            }
            if langs.is_empty() {
                return Err("macOS heeft geen spellingcontrole voor Nederlands of Engels.".into());
            }
            let tag = NSSpellChecker::uniqueSpellDocumentTag();
            Ok((MacSpell { checker, langs, tag }, names))
        }
    }

    fn ok(&self, w: &str) -> bool {
        use objc2_foundation::NSString;
        let s = NSString::from_str(w);
        self.langs.iter().any(|l| unsafe {
            let r = self
                .checker
                .checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(&s, 0, Some(l), false, self.tag, std::ptr::null_mut());
            r.length == 0
        })
    }

    fn suggest(&self, w: &str) -> Vec<String> {
        use objc2_foundation::{NSRange, NSString};
        let s = NSString::from_str(w);
        let range = NSRange::new(0, s.length());
        let mut out = Vec::new();
        for l in &self.langs {
            if let Some(g) = unsafe { self.checker.guessesForWordRange_inString_language_inSpellDocumentWithTag(range, &s, Some(l), self.tag) } {
                out.extend(g.iter().map(|x| x.to_string()));
            }
        }
        out
    }
}

/// `hunspell -a` / `aspell -a` (ispell-protocol) als langlopend proces.
#[cfg(all(unix, not(target_os = "macos")))]
struct IspellProc {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

#[cfg(all(unix, not(target_os = "macos")))]
impl IspellProc {
    fn new() -> Result<(IspellProc, Vec<String>), String> {
        use std::process::{Command, Stdio};
        // geïnstalleerde hunspell-woordenboeken
        let mut dicts = Vec::new();
        for d in ["nl_NL", "nl", "en_US", "en_GB"] {
            for dir in ["/usr/share/hunspell", "/usr/share/myspell", "/usr/share/myspell/dicts"] {
                if std::path::Path::new(&format!("{dir}/{d}.dic")).exists() && !dicts.contains(&d.to_string()) {
                    dicts.push(d.to_string());
                }
            }
        }
        let attempts: Vec<(Command, Vec<String>)> = {
            let mut v = Vec::new();
            if !dicts.is_empty() {
                let mut c = Command::new("hunspell");
                c.args(["-a", "-i", "utf-8", "-d", &dicts.join(",")]);
                v.push((c, dicts.clone()));
            }
            let mut c = Command::new("aspell");
            c.args(["-a", "--encoding=utf-8", "--lang=en"]);
            v.push((c, vec!["en".to_string()]));
            v
        };
        for (mut c, langs) in attempts {
            let Ok(mut child) = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { continue };
            let stdin = child.stdin.take().unwrap();
            let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
            let mut banner = String::new();
            use std::io::BufRead;
            if stdout.read_line(&mut banner).map(|n| n > 0).unwrap_or(false) && banner.starts_with('@') {
                return Ok((IspellProc { child, stdin, stdout }, langs));
            }
            let _ = child.kill();
        }
        Err("Installeer hunspell en een woordenboek voor spellingcontrole: sudo apt install hunspell hunspell-nl hunspell-en-us".into())
    }

    /// Antwoordregels per woord (tot de lege regel).
    fn ask(&mut self, words: &[String]) -> Vec<Vec<String>> {
        use std::io::{BufRead, Write};
        let mut q = String::new();
        for w in words {
            q.push('^');
            q.push_str(w);
            q.push('\n');
        }
        if self.stdin.write_all(q.as_bytes()).and_then(|_| self.stdin.flush()).is_err() {
            return vec![Vec::new(); words.len()];
        }
        let mut out = Vec::with_capacity(words.len());
        for _ in words {
            let mut lines = Vec::new();
            loop {
                let mut l = String::new();
                match self.stdout.read_line(&mut l) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let l = l.trim_end().to_string();
                        if l.is_empty() {
                            break;
                        }
                        lines.push(l);
                    }
                }
            }
            out.push(lines);
        }
        out
    }

    fn check(&mut self, words: &[String]) -> Vec<bool> {
        self.ask(words).into_iter().map(|ls| !ls.iter().any(|l| l.starts_with('&') || l.starts_with('#'))).collect()
    }

    fn suggest(&mut self, word: &str) -> Vec<String> {
        let ls = self.ask(&[word.to_string()]);
        ls.into_iter()
            .flatten()
            .filter_map(|l| l.strip_prefix('&').and_then(|r| r.split_once(": ").map(|(_, s)| s.to_string())))
            .flat_map(|s| s.split(", ").map(String::from).collect::<Vec<_>>())
            .collect()
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Drop for IspellProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(v: &[Word]) -> Vec<&str> {
        v.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn words_in_code() {
        let src = "<?php\n// Haal de gebruikersnaam op via getUserName en https://x.nl/pad\n$naam = \"Hallo wereld, schrijf naar a@b.nl of /tmp/bestand.txt\";\nfunction fout() {}\n";
        let w = words(src, Lang::Php);
        let t = texts(&w);
        assert!(t.contains(&"Haal") && t.contains(&"gebruikersnaam") && t.contains(&"User") && t.contains(&"Name"), "{t:?}");
        assert!(t.contains(&"Hallo") && t.contains(&"wereld") && t.contains(&"schrijf"), "{t:?}");
        // code zelf, URL's, e-mail en paden niet
        for x in ["function", "fout", "naam", "https", "tmp", "bestand", "txt", "nl"] {
            assert!(!t.contains(&x), "{x} in {t:?}");
        }
        // bereik klopt
        for x in &w {
            assert_eq!(&src[x.start..x.end], x.text);
        }
    }

    #[test]
    fn words_in_markdown() {
        let md = "# Titel\nGewone tekst met `codeWoord` erin.\n\n```rust\nfn nietDit() {}\n```\nHTTPServer en isn't.\n";
        let t: Vec<String> = words(md, Lang::Markdown).into_iter().map(|w| w.text).collect();
        assert!(t.contains(&"Titel".to_string()) && t.contains(&"Gewone".to_string()) && t.contains(&"Server".to_string()), "{t:?}");
        assert!(t.contains(&"isn't".to_string()), "{t:?}");
        assert!(!t.iter().any(|w| w == "code" || w == "Woord" || w == "niet" || w == "HTTP"), "{t:?}");
    }

    #[test]
    fn checking_with_cache_and_budget() {
        let mut s = Speller::fake(&["fuot"]);
        let user: HashSet<String> = ["eigenwoord".to_string()].into();
        let mut budget = 2;
        let r = s.check(&["goed", "fuot", "derde"], &user, &mut budget);
        assert_eq!(r, vec![Some(true), Some(false), None]);
        let mut budget = 10;
        let r = s.check(&["derde", "Eigenwoord", "fuot"], &user, &mut budget);
        assert_eq!(r, vec![Some(true), Some(true), Some(false)]);
        assert_eq!(budget, 9);
        assert_eq!(s.suggest("fuot"), vec!["voorbeeld".to_string()]);
    }

    /// Met de echte spellingcontrole van Windows (als Engels of Nederlands geïnstalleerd is).
    #[test]
    #[cfg(windows)]
    fn windows_checker() {
        let mut s = Speller::new();
        if !s.available() {
            eprintln!("geen spellingcontrole: {}", s.missing);
            return;
        }
        let mut b = 100;
        let r = s.check(&["house", "hosue"], &HashSet::new(), &mut b);
        assert_eq!(r, vec![Some(true), Some(false)], "talen: {:?}", s.langs);
        assert!(s.suggest("hosue").iter().any(|x| x == "house"));
    }
}
