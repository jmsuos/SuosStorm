//! Live templates: afkortingen die met Tab uitklappen tot een stuk code.
//!
//! Syntaxis van de tekst: `${naam}` is een invulplek met "naam" als begintekst; dezelfde naam
//! op meer plekken wordt tegelijk ingevuld. `${naam:tekst}` geeft een andere begintekst.
//! `${END}` is waar de cursor eindigt. Een tab aan het begin van een regel is één inspringing.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Template {
    pub abbr: String,
    pub desc: String,
    /// talen (namen uit `Lang::name`, met komma's); leeg = alle talen
    pub langs: String,
    pub body: String,
}

impl Template {
    fn new(abbr: &str, langs: &str, desc: &str, body: &str) -> Template {
        Template { abbr: abbr.into(), desc: desc.into(), langs: langs.into(), body: body.into() }
    }

    pub fn applies(&self, lang: &str) -> bool {
        self.langs.trim().is_empty() || self.langs.split(',').any(|l| l.trim().eq_ignore_ascii_case(lang))
    }
}

/// Standaardtemplates (zoals in PhpStorm).
pub fn defaults() -> Vec<Template> {
    let php = "PHP";
    let js = "JavaScript,TypeScript";
    vec![
        Template::new("fore", php, "foreach (… as …)", "foreach ($${array} as $${value}) {\n\t${END}\n}"),
        Template::new("forek", php, "foreach (… as … => …)", "foreach ($${array} as $${key} => $${value}) {\n\t${END}\n}"),
        Template::new("pubf", php, "public function", "public function ${name}(${params})\n{\n\t${END}\n}"),
        Template::new("prof", php, "protected function", "protected function ${name}(${params})\n{\n\t${END}\n}"),
        Template::new("prif", php, "private function", "private function ${name}(${params})\n{\n\t${END}\n}"),
        Template::new("pubsf", php, "public static function", "public static function ${name}(${params})\n{\n\t${END}\n}"),
        Template::new("con", php, "constructor", "public function __construct(${params})\n{\n\t${END}\n}"),
        Template::new("cls", php, "class", "class ${Name}\n{\n\t${END}\n}"),
        Template::new("try", php, "try/catch", "try {\n\t${END}\n} catch (${Exception:\\Exception} $$e) {\n\t\n}"),
        Template::new("thr", php, "throw new …", "throw new ${Exception:\\Exception}('${END}');"),
        Template::new("vd", php, "var_dump(…)", "var_dump(${END});"),
        Template::new("log", js, "console.log(…)", "console.log(${END});"),
        Template::new("fn", js, "function", "function ${name}(${params}) {\n\t${END}\n}"),
        Template::new("afn", js, "pijlfunctie", "(${params}) => {\n\t${END}\n}"),
        Template::new("for", js, "for-lus met teller", "for (let ${i} = 0; ${i} < ${array}.length; ${i}++) {\n\t${END}\n}"),
        Template::new("fof", js, "for … of", "for (const ${item} of ${items}) {\n\t${END}\n}"),
        Template::new("imp", js, "import", "import ${name} from '${module}';${END}"),
        Template::new("main", "Python", "if __name__ == \"__main__\"", "if __name__ == \"__main__\":\n\t${END}"),
        Template::new("def", "Python", "def", "def ${name}(${params}):\n\t${END}"),
        Template::new("test", "Rust", "#[test]", "#[test]\nfn ${name}() {\n\t${END}\n}"),
        Template::new("pln", "Rust", "println!", "println!(\"${END}\");"),
    ]
}

/// Uitgeklapte tekst met invulplekken (tekenindexen, relatief aan het begin).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Expanded {
    pub text: String,
    /// per invulplek alle bereiken die samen worden ingevuld
    pub stops: Vec<Vec<(usize, usize)>>,
    pub end: Option<usize>,
}

/// Klapt een template uit. `indent` is de inspringing van de huidige regel, `unit` één niveau.
pub fn expand(body: &str, indent: &str, unit: &str) -> Expanded {
    // inspringing: tabs aan het regelbegin worden `unit`, vervolgregels krijgen `indent` ervoor
    let mut src = String::new();
    for (k, line) in body.split('\n').enumerate() {
        if k > 0 {
            src.push('\n');
            src.push_str(indent);
        }
        let tabs = line.chars().take_while(|&c| c == '\t').count();
        for _ in 0..tabs {
            src.push_str(unit);
        }
        src.push_str(&line[tabs..]);
    }
    let mut out = Expanded::default();
    let mut names: Vec<String> = Vec::new();
    let cs: Vec<char> = src.chars().collect();
    let mut pos = 0;
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '$' && cs.get(i + 1) == Some(&'{') {
            if let Some(close) = cs[i + 2..].iter().position(|&c| c == '}') {
                let inner: String = cs[i + 2..i + 2 + close].iter().collect();
                i += close + 3;
                let (name, default) = match inner.split_once(':') {
                    Some((n, d)) => (n.to_string(), d.to_string()),
                    None => (inner.clone(), inner.clone()),
                };
                match name.as_str() {
                    "END" => out.end = Some(pos),
                    "SELECTION" => {}
                    _ => {
                        let g = match names.iter().position(|n| *n == name) {
                            Some(g) => g,
                            None => {
                                names.push(name.clone());
                                out.stops.push(Vec::new());
                                names.len() - 1
                            }
                        };
                        // een herhaling neemt de begintekst van de eerste over
                        let text = match out.stops[g].first() {
                            Some(&(a, b)) => out.text.chars().skip(a).take(b - a).collect(),
                            None => default,
                        };
                        let n = text.chars().count();
                        out.stops[g].push((pos, pos + n));
                        out.text.push_str(&text);
                        pos += n;
                    }
                }
                continue;
            }
        }
        out.text.push(cs[i]);
        pos += 1;
        i += 1;
    }
    out
}

/// Verschuift invulplekken na een bewerking binnen plek `cur`: die groeide in totaal met
/// `delta` tekens, verdeeld over zijn bereiken. Geeft de verschoven latere plekken en het einde.
pub fn shift_after(e: &Expanded, cur: usize, delta: isize) -> (Vec<Vec<(usize, usize)>>, Option<usize>) {
    let mine = &e.stops[cur];
    let per = if mine.is_empty() { 0 } else { delta / mine.len() as isize };
    let shift = |p: usize| -> usize {
        let before = mine.iter().filter(|r| r.0 < p || (r.0 == p && r.1 < p)).count() as isize;
        (p as isize + before * per).max(0) as usize
    };
    let stops = e.stops.iter().map(|g| g.iter().map(|&(a, b)| (shift(a), shift(b))).collect()).collect();
    (stops, e.end.map(shift))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_with_indent_and_mirrors() {
        let t = defaults().into_iter().find(|t| t.abbr == "fore").unwrap();
        assert!(t.applies("PHP") && !t.applies("Python"));
        let e = expand(&t.body, "    ", "    ");
        assert_eq!(e.text, "foreach ($array as $value) {\n        \n    }");
        assert_eq!(e.stops, vec![vec![(10, 15)], vec![(20, 25)]]);
        assert_eq!(e.end, Some(37));
        let f = defaults().into_iter().find(|t| t.abbr == "for").unwrap();
        let e = expand(&f.body, "", "  ");
        assert_eq!(e.stops[0].len(), 3, "i staat drie keer");
        assert!(e.text.starts_with("for (let i = 0; i < array.length; i++) {"));
        let thr = expand("throw new ${E:\\Exception}('${END}');", "", "\t");
        assert_eq!(thr.text, "throw new \\Exception('');");
        assert_eq!(thr.stops, vec![vec![(10, 20)]]);
    }

    #[test]
    fn shifting() {
        let e = expand("${a} ${b} ${a} ${END}", "", "\t");
        assert_eq!(e.text, "a b a ");
        // beide a's worden "xyz": +2 per stuk
        let (stops, end) = shift_after(&e, 0, 4);
        assert_eq!(stops[1], vec![(4, 5)]);
        assert_eq!(end, Some(10));
    }
}
