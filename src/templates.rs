//! Live templates en Emmet in de editor (UI-deel van `SuosStorm`). De logica zit in
//! `snippet.rs` en `emmet.rs`. Na het uitklappen springt Tab langs de invulplekken; een plek
//! die op meer plaatsen staat, wordt met meerdere cursors tegelijk ingevuld.

use super::*;
use crate::multi::{self, Carets};
use crate::snippet::{self, Expanded, Template};

/// Uitgeklapte template met invulplekken (absolute tekenindexen).
pub(super) struct Session {
    uid: u64,
    e: Expanded,
    /// huidige invulplek
    cur: usize,
    /// lengte van de tekst (tekens) toen de huidige plek begon
    len_at: usize,
}

pub(super) fn comp_item(t: &Template) -> CompItem {
    CompItem {
        label: t.abbr.clone(),
        detail: t.desc.clone(),
        badge: "T",
        insert: t.abbr.clone(),
        snippet: false,
        start: None,
        end: None,
        extra: Vec::new(),
        filter: t.abbr.clone(),
        sort: t.abbr.clone(),
        template: true,
    }
}

fn select_group(ctx: &egui::Context, t: &mut Tab, group: &[(usize, usize)]) {
    let list: Vec<(usize, usize)> = group.to_vec();
    let c = multi::normalize(&Carets { list, primary: 0 });
    store_carets(ctx, t, &c);
}

impl SuosStorm {
    /// Tab: live template of Emmet-afkorting vóór de cursor uitklappen. `false` als er niets uit te klappen is.
    pub(super) fn try_expand(&mut self, ctx: &egui::Context) -> bool {
        let unit = self.indent_unit();
        let Some(t) = self.tabs.get(self.active) else { return false };
        if t.read_only || !t.extra.is_empty() || t.image.is_some() {
            return false;
        }
        let (a, b) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        if a != b {
            return false;
        }
        let (line, _) = edit::line_col(&t.text, b);
        let ls = edit::char_of_line_col(&t.text, line, 0);
        let line_text: String = t.text.chars().skip(ls).take_while(|&c| c != '\n').collect();
        let prefix: String = line_text.chars().take(b - ls).collect();
        let indent: String = line_text.chars().take_while(|&c| c == ' ' || c == '\t').collect();
        let pcs: Vec<char> = prefix.chars().collect();

        // 1. live template: woord vóór de cursor (niet na `$`, `->`, `::`, `.`)
        let mut ws = pcs.len();
        while ws > 0 && (pcs[ws - 1].is_alphanumeric() || pcs[ws - 1] == '_') {
            ws -= 1;
        }
        let word: String = pcs[ws..].iter().collect();
        let prev = if ws > 0 { Some(pcs[ws - 1]) } else { None };
        if !word.is_empty() && !matches!(prev, Some('$' | '>' | ':' | '.' | '\\' | '-' | '@')) {
            let lang = t.lang.name();
            if let Some(tpl) = self.persist.templates.iter().find(|x| x.abbr == word && x.applies(lang)) {
                let e = snippet::expand(&tpl.body, &indent, &unit);
                self.insert_expansion(ctx, ls + ws, b, e);
                return true;
            }
        }

        // 2. Emmet
        let lang = t.lang;
        let in_php = || {
            let bb = edit::byte_at(&t.text, b);
            highlight::php_regions(&t.text).iter().any(|r| r.0 <= bb && bb <= r.1)
        };
        let css = lang == Lang::Css;
        let html = lang == Lang::Html || (lang == Lang::Php && !in_php());
        if css {
            let mut s = pcs.len();
            while s > 0 && (pcs[s - 1].is_alphanumeric() || matches!(pcs[s - 1], '-' | '.' | '#' | '!')) {
                s -= 1;
            }
            // alleen aan het begin van een declaratie
            let before: String = pcs[..s].iter().collect();
            let lead = before.trim_end();
            if s < pcs.len() && (lead.is_empty() || lead.ends_with(['{', ';'])) {
                let abbr: String = pcs[s..].iter().collect();
                if let Some(e) = emmet::css(&abbr) {
                    self.insert_expansion(ctx, ls + s, b, e);
                    return true;
                }
            }
        } else if html {
            let s = emmet::abbr_start(&prefix);
            if s < pcs.len() {
                let abbr: String = pcs[s..].iter().collect();
                if let Some(e) = emmet::html(&abbr, &indent, &unit) {
                    self.insert_expansion(ctx, ls + s, b, e);
                    return true;
                }
            }
        }
        false
    }

    /// Template `abbr` invoegen in plaats van [start, end) (vanuit de aanvullijst).
    pub(super) fn expand_template_at(&mut self, ctx: &egui::Context, abbr: &str, start: usize, end: usize) {
        let unit = self.indent_unit();
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(tpl) = self.persist.templates.iter().find(|x| x.abbr == abbr) else { return };
        let line = edit::line_col(&t.text, start).0;
        let ls = edit::char_of_line_col(&t.text, line, 0);
        let indent: String = t.text.chars().skip(ls).take_while(|&c| c == ' ' || c == '\t').collect();
        let e = snippet::expand(&tpl.body, &indent, &unit);
        self.insert_expansion(ctx, start, end, e);
    }

    fn insert_expansion(&mut self, ctx: &egui::Context, start: usize, end: usize, mut e: Expanded) {
        self.close_completion();
        self.focus_editor = true;
        let t = &mut self.tabs[self.active];
        let (a, b) = (edit::byte_at(&t.text, start), edit::byte_at(&t.text, end));
        t.text.replace_range(a..b, &e.text);
        t.dirty = true;
        t.rev += 1;
        t.extra.clear();
        let n = e.text.chars().count();
        for g in &mut e.stops {
            for r in g.iter_mut() {
                *r = (r.0 + start, r.1 + start);
            }
        }
        e.end = Some(start + e.end.unwrap_or(n));
        if e.stops.is_empty() {
            let c = e.end.unwrap_or(start + n);
            store_carets(ctx, t, &Carets { list: vec![(c, c)], primary: 0 });
            self.tpl = None;
            return;
        }
        select_group(ctx, t, &e.stops[0]);
        let len_at = t.text.chars().count();
        self.tpl = Some(Session { uid: t.uid, e, cur: 0, len_at });
    }

    /// Tab binnen een uitgeklapte template: naar de volgende invulplek. `false` als de
    /// cursor niet meer in de template staat (dan stopt de template).
    pub(super) fn template_next(&mut self, ctx: &egui::Context) -> bool {
        let Some(s) = self.tpl.as_mut() else { return false };
        let Some(t) = self.tabs.get_mut(self.active).filter(|t| t.uid == s.uid) else {
            self.tpl = None;
            return false;
        };
        let len = t.text.chars().count();
        let delta = len as isize - s.len_at as isize;
        let caret = get_sel(ctx, t.editor_id()).unwrap_or(t.sel).1;
        let group = &s.e.stops[s.cur];
        let lo = group.iter().map(|r| r.0).min().unwrap_or(0);
        let hi = group.iter().map(|r| r.1).max().unwrap_or(0) as isize + delta;
        if caret < lo || caret as isize > hi {
            self.tpl = None;
            return false;
        }
        let (stops, end) = snippet::shift_after(&s.e, s.cur, delta);
        s.e.stops = stops;
        s.e.end = end;
        s.cur += 1;
        s.len_at = len;
        if s.cur < s.e.stops.len() {
            let g = s.e.stops[s.cur].clone();
            select_group(ctx, t, &g);
        } else {
            let c = s.e.end.unwrap_or(caret).min(len);
            store_carets(ctx, t, &Carets { list: vec![(c, c)], primary: 0 });
            self.tpl = None;
        }
        true
    }

    /// Esc: template beëindigen (één cursor op de huidige plek).
    pub(super) fn end_template(&mut self, _ctx: &egui::Context) {
        self.tpl = None;
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.extra.clear();
        }
    }

    /// Ctrl+J: live templates voor deze taal in de aanvullijst.
    pub(super) fn template_list(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let cursor = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
        let (wstart, prefix) = edit::word_prefix(&t.text, cursor);
        let lang = t.lang.name();
        let mut items: Vec<CompItem> =
            self.persist.templates.iter().filter(|x| x.applies(lang) && x.abbr.starts_with(&prefix)).map(comp_item).collect();
        if items.is_empty() {
            items = self.persist.templates.iter().filter(|x| x.applies(lang)).map(comp_item).collect();
        }
        if items.is_empty() {
            self.set_status(format!("Geen live templates voor {lang} (Bestand → Live templates…)"), false);
            return;
        }
        let start = if items.iter().any(|i| i.label.starts_with(&prefix)) { wstart } else { cursor };
        self.completion = Some(Completion { items, sel: 0, start });
        self.focus_editor = true;
    }

    /// Venster *Live templates*. `false` = sluiten.
    pub(super) fn templates_ui(&mut self, ctx: &egui::Context, sel: &mut usize) -> bool {
        let mut keep = true;
        let lang_now = self.tabs.get(self.active).map(|t| t.lang.name()).unwrap_or("");
        egui::Window::new("Live templates")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(14.0)))
            .show(ctx, |ui| {
                let list = &mut self.persist.templates;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(230.0);
                        egui::ScrollArea::vertical().id_source("tpl_list").max_height(380.0).show(ui, |ui| {
                            for (i, t) in list.iter().enumerate() {
                                let mut job = LayoutJob::default();
                                job.append(&t.abbr, 0.0, TextFormat { font_id: FontId::monospace(13.0), color: th().accent, ..Default::default() });
                                let langs = if t.langs.trim().is_empty() { "alle talen" } else { &t.langs };
                                job.append(&format!("  {}", langs), 0.0, TextFormat { font_id: FontId::proportional(11.5), color: th().text_dim, ..Default::default() });
                                if ui.selectable_label(*sel == i, job).on_hover_text(&t.desc).clicked() {
                                    *sel = i;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Nieuw").clicked() {
                                list.push(Template { abbr: "nieuw".into(), desc: String::new(), langs: lang_now.into(), body: "${END}".into() });
                                *sel = list.len() - 1;
                            }
                            if ui.add_enabled(*sel < list.len(), egui::Button::new("Verwijderen")).clicked() {
                                list.remove(*sel);
                                *sel = sel.saturating_sub(1);
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(460.0);
                        let Some(t) = list.get_mut(*sel) else {
                            ui.label(RichText::new("Geen template gekozen").color(th().text_dim));
                            return;
                        };
                        egui::Grid::new("tpl_edit").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label("Afkorting");
                            ui.add(egui::TextEdit::singleline(&mut t.abbr).font(egui::TextStyle::Monospace).desired_width(160.0));
                            ui.end_row();
                            ui.label("Beschrijving");
                            ui.add(egui::TextEdit::singleline(&mut t.desc).desired_width(320.0));
                            ui.end_row();
                            ui.label("Talen");
                            ui.add(egui::TextEdit::singleline(&mut t.langs).hint_text("bijv. PHP of JavaScript,TypeScript (leeg = alle)").desired_width(320.0));
                            ui.end_row();
                        });
                        ui.add_space(6.0);
                        ui.label("Tekst");
                        ui.add(egui::TextEdit::multiline(&mut t.body).code_editor().lock_focus(true).desired_rows(10).desired_width(460.0));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "${naam} is een invulplek (dezelfde naam vaker = tegelijk invullen), ${naam:tekst} geeft een begintekst, \
                                 ${END} is waar de cursor eindigt. Een tab aan het begin van een regel wordt één inspringing. \
                                 Typ de afkorting in de editor en druk op Tab; Tab springt daarna naar de volgende plek.",
                            )
                            .small()
                            .color(th().text_dim),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Standaard herstellen").on_hover_text("Eigen templates gaan verloren").clicked() {
                        self.persist.templates = snippet::defaults();
                        *sel = 0;
                    }
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                    }
                });
            });
        keep
    }
}
