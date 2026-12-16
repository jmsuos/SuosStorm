//! Spellingcontrole in de editor: typfouten zoeken na een korte typpauze, een groene
//! golflijn eronder en via Alt+Enter suggesties of "toevoegen aan woordenboek".
//! UI-deel van `SuosStorm`; het nakijken zelf zit in `spell.rs`.

use super::*;
use std::collections::HashSet;

/// Een typfout in een tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Typo {
    pub line: usize,
    /// UTF-16-kolommen (zoals diagnostiek), voor het tekenen
    pub col: usize,
    pub end_col: usize,
    /// tekenindexen, voor vervangen en de cursor
    pub start: usize,
    pub end: usize,
    pub word: String,
}

#[derive(Default)]
pub struct TypoState {
    /// `rev` waarvoor `list` geldt
    pub rev: u64,
    pub list: Vec<Typo>,
    /// alles nagekeken (anders volgt de rest in een volgend frame)
    pub done: bool,
    /// laatst geziene (rev, tijd): pas nakijken na een korte typpauze
    seen: (u64, f64),
}

const PAUSE: f64 = 0.4;
/// zo veel nieuwe woorden per frame naar de systeemcontrole
const BUDGET: usize = 2500;
const MAX_BYTES: usize = 2 << 20;

const KIND_REPLACE: &str = "suos.spell.replace";
const KIND_ADD: &str = "suos.spell.add";

/// Woorden met fouten → posities (één keer door de tekst).
fn locate(text: &str, words: &[&spell::Word]) -> Vec<Typo> {
    let mut out = Vec::with_capacity(words.len());
    let (mut line, mut line_b, mut ch, mut b) = (0usize, 0usize, 0usize, 0usize);
    let advance = |to: usize, line: &mut usize, line_b: &mut usize, ch: &mut usize, b: &mut usize| {
        for (i, c) in text[*b..to].char_indices() {
            if c == '\n' {
                *line += 1;
                *line_b = *b + i + 1;
            }
            *ch += 1;
        }
        *b = to;
    };
    for w in words {
        advance(w.start, &mut line, &mut line_b, &mut ch, &mut b);
        let col = text[line_b..w.start].encode_utf16().count();
        let start = ch;
        let len16 = w.text.encode_utf16().count();
        let n = w.text.chars().count();
        out.push(Typo { line, col, end_col: col + len16, start, end: start + n, word: w.text.clone() });
    }
    out
}

impl SuosStorm {
    fn user_words(&self) -> HashSet<String> {
        self.persist.spell_words.iter().map(|w| w.to_lowercase()).collect()
    }

    /// Kijkt de zichtbare tabs na (actief en naast elkaar), na een korte typpauze.
    pub(crate) fn update_typos(&mut self, ctx: &egui::Context) {
        if !self.persist.spell_check || self.tabs.is_empty() {
            return;
        }
        let mut idxs = vec![self.active];
        if let Some(uid) = self.split {
            if let Some(i) = self.tabs.iter().position(|t| t.uid == uid) {
                idxs.push(i);
            }
        }
        let now = ctx.input(|i| i.time);
        let user = self.user_words();
        let mut budget = BUDGET;
        for idx in idxs {
            let Some(t) = self.tabs.get_mut(idx) else { continue };
            if t.image.is_some() || t.text.len() > MAX_BYTES || t.lang == Lang::Json {
                continue;
            }
            if t.typos.rev == t.rev && t.typos.done {
                continue;
            }
            if t.typos.seen.0 != t.rev {
                t.typos.seen = (t.rev, now);
            }
            // eerste keer direct; na een wijziging pas na een pauze
            let waited = now - t.typos.seen.1;
            if t.typos.rev != 0 && t.typos.rev != t.rev && waited < PAUSE {
                ctx.request_repaint_after(Duration::from_secs_f64(PAUSE - waited + 0.02));
                continue;
            }
            let speller = self.speller.get_or_insert_with(spell::Speller::new);
            if !speller.available() {
                return;
            }
            let words = spell::words(&t.text, t.lang);
            let refs: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
            let res = speller.check(&refs, &user, &mut budget);
            let done = res.iter().all(|r| r.is_some());
            let wrong: Vec<&spell::Word> = words.iter().zip(&res).filter(|(_, r)| **r == Some(false)).map(|(w, _)| w).collect();
            t.typos.list = locate(&t.text, &wrong);
            t.typos.rev = t.rev;
            t.typos.done = done;
            if !done {
                ctx.request_repaint();
            }
        }
    }

    /// De typfout onder de cursor in de actieve tab.
    pub(crate) fn typo_at_caret(&self, ctx: &egui::Context) -> Option<Typo> {
        let t = self.tabs.get(self.active)?;
        if !self.persist.spell_check || t.typos.rev != t.rev {
            return None;
        }
        let (a, c) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        let (lo, hi) = (a.min(c), a.max(c));
        t.typos.list.iter().find(|x| x.start <= lo && hi <= x.end).cloned()
    }

    /// Acties voor de typfout onder de cursor (voor de Alt+Enter-lijst).
    pub(crate) fn spell_actions(&mut self, ctx: &egui::Context) -> Vec<lsp::CodeAction> {
        let Some(t) = self.typo_at_caret(ctx) else { return Vec::new() };
        let sugg = self.speller.as_mut().map(|s| s.suggest(&t.word)).unwrap_or_default();
        let mut v: Vec<lsp::CodeAction> = sugg
            .into_iter()
            .take(6)
            .map(|s| lsp::CodeAction::local(format!("Typfout: vervangen door ‘{s}’"), format!("{KIND_REPLACE}\t{}\t{}\t{s}", t.start, t.end)))
            .collect();
        v.push(lsp::CodeAction::local(format!("‘{}’ toevoegen aan het woordenboek", t.word), format!("{KIND_ADD}\t{}", t.word)));
        v
    }

    /// Voert een spellingactie uit; `false` als het geen spellingactie is.
    pub(crate) fn run_spell_action(&mut self, kind: &str) -> bool {
        let mut parts = kind.split('\t');
        match parts.next() {
            Some(KIND_REPLACE) => {
                let (Some(a), Some(b), Some(new)) = (parts.next(), parts.next(), parts.next()) else { return true };
                let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) else { return true };
                let Some(t) = self.tabs.get_mut(self.active) else { return true };
                if t.read_only || b > t.text.chars().count() {
                    return true;
                }
                let nc = edit::apply_edits(&mut t.text, &[(a, b, new.to_string())], b);
                t.sel = (nc, nc);
                t.pending_sel = Some((nc, nc));
                t.dirty = true;
                t.rev += 1;
                true
            }
            Some(KIND_ADD) => {
                let w = parts.next().unwrap_or_default().to_string();
                if !w.is_empty() && !self.persist.spell_words.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
                    self.persist.spell_words.push(w.clone());
                    self.persist.spell_words.sort_by_key(|x| x.to_lowercase());
                }
                for t in &mut self.tabs {
                    t.typos.list.retain(|x| !x.word.eq_ignore_ascii_case(&w));
                }
                self.set_status(format!("‘{w}’ staat nu in je woordenboek"), false);
                true
            }
            _ => false,
        }
    }

    /// Eigen woordenboek opnieuw toepassen (na wijzigen in Instellingen).
    pub(crate) fn recheck_spelling(&mut self) {
        for t in &mut self.tabs {
            t.typos = TypoState::default();
        }
    }

    /// Regel in Instellingen.
    pub(crate) fn spell_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            if ui.checkbox(&mut self.persist.spell_check, "Typfouten markeren in commentaar, strings en tekst").changed() {
                self.recheck_spelling();
            }
            if self.persist.spell_check {
                let s = self.speller.get_or_insert_with(spell::Speller::new);
                let info = if s.available() { format!("Talen: {}", s.langs.join(", ")) } else { s.missing.clone() };
                ui.label(RichText::new(info).small().color(th().text_dim));
            }
            if !self.persist.spell_words.is_empty() {
                let mut remove = None;
                egui::CollapsingHeader::new(format!("Eigen woorden ({})", self.persist.spell_words.len())).id_source("spell_words").show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for (i, w) in self.persist.spell_words.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(w);
                                if ui.small_button("✖").on_hover_text("Weghalen").clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                    });
                });
                if let Some(i) = remove {
                    self.persist.spell_words.remove(i);
                    self.recheck_spelling();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions() {
        let text = "é\n// ab fuot\n";
        let ws = spell::words(text, Lang::JavaScript);
        let w: Vec<&spell::Word> = ws.iter().filter(|w| w.text == "fuot").collect();
        let t = locate(text, &w);
        assert_eq!(t, vec![Typo { line: 1, col: 6, end_col: 10, start: 8, end: 12, word: "fuot".into() }]);
    }
}
