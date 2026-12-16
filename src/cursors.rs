//! Meerdere cursors in de editor (UI-deel van `SuosStorm`). De logica zit in `multi.rs`.
//!
//! egui's `TextEdit` kent maar één cursor. Die blijft de primaire; de andere staan in
//! `Tab::extra`. Zolang er extra cursors zijn, vangt `multi_keys` tekst en bewerkingstoetsen
//! af vóór de `TextEdit` ze ziet en voert ze uit bij alle cursors.

use super::*;
use crate::multi::{self, Move};

enum Op {
    Insert(String),
    Newline,
    Back,
    Del,
    Move(Move, bool),
    Copy,
    Cut,
    Paste(String),
    Clear,
}

/// (regel, kolom) onder een punt in de editor; de kolom mag voorbij het regeleinde liggen.
pub(super) fn pos_to_line_col(galley: &egui::Galley, gpos: Pos2, p: Pos2, cw: f32) -> (usize, usize) {
    let rel = p - gpos;
    let mut line = galley.rows.len().saturating_sub(1);
    for (i, r) in galley.rows.iter().enumerate() {
        if r.rect.height() < 0.5 {
            continue; // ingeklapt
        }
        if rel.y < r.rect.max.y {
            line = i;
            break;
        }
    }
    let col = (rel.x.max(0.0) / cw.max(1.0)).round() as usize;
    (line, col)
}

/// Selecties en cursors van de extra cursors tekenen.
pub(super) fn paint_extra(ui: &egui::Ui, galley: &egui::Galley, gpos: Pos2, text: &str, extra: &[(usize, usize)], sel_idx: egui::layers::ShapeIdx) {
    if extra.is_empty() {
        return;
    }
    let clip = ui.clip_rect();
    // tekenindex → (regel, kolom) in één doorgang
    let mut pts: Vec<usize> = extra.iter().flat_map(|&(a, b)| [a, b]).collect();
    pts.sort_unstable();
    pts.dedup();
    let mut lc: HashMap<usize, (usize, usize)> = HashMap::new();
    let (mut line, mut col, mut k) = (0, 0, 0);
    for (ci, ch) in text.chars().chain(std::iter::once('\0')).enumerate() {
        while k < pts.len() && pts[k] == ci {
            lc.insert(ci, (line, col));
            k += 1;
        }
        if k >= pts.len() {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    let x_of = |l: usize, c: usize| -> Option<(f32, Rect)> {
        let row = galley.rows.get(l)?;
        let x = row.glyphs.get(c).map(|g| g.pos.x).unwrap_or(row.rect.max.x);
        Some((gpos.x + x, row.rect.translate(gpos.to_vec2())))
    };
    let mut sel_shapes = Vec::new();
    let stroke = ui.visuals().text_cursor.stroke;
    for &(a, b) in extra {
        let (Some(&pa), Some(&pb)) = (lc.get(&a), lc.get(&b)) else { continue };
        let (lo, hi) = if a <= b { (pa, pb) } else { (pb, pa) };
        if a != b {
            for l in lo.0..=hi.0 {
                let Some(row) = galley.rows.get(l) else { break };
                if row.rect.height() < 0.5 {
                    continue;
                }
                let y0 = gpos.y + row.rect.min.y;
                if y0 > clip.bottom() || y0 + row.rect.height() < clip.top() {
                    continue;
                }
                let x0 = if l == lo.0 { x_of(l, lo.1).map(|x| x.0).unwrap_or(0.0) } else { gpos.x + row.rect.min.x };
                let x1 = if l == hi.0 { x_of(l, hi.1).map(|x| x.0).unwrap_or(0.0) } else { gpos.x + row.rect.max.x + 4.0 };
                sel_shapes.push(Shape::rect_filled(Rect::from_min_max(pos2(x0, y0), pos2(x1.max(x0 + 1.0), y0 + row.rect.height())), 0.0, th().selection));
            }
        }
        if let Some((x, r)) = x_of(pb.0, pb.1) {
            if r.height() >= 0.5 && r.bottom() >= clip.top() && r.top() <= clip.bottom() {
                ui.painter().line_segment([pos2(x, r.top()), pos2(x, r.bottom())], stroke);
            }
        }
    }
    ui.painter().set(sel_idx, Shape::Vec(sel_shapes));
}

impl SuosStorm {
    /// Alt+J, Alt+Shift+J en Ctrl+Alt+Shift+J.
    pub(super) fn occurrence_action(&mut self, ctx: &egui::Context, a: Action) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        if t.image.is_some() {
            return;
        }
        let mut c = carets_of(ctx, t);
        match a {
            Action::AddNextOccurrence => {
                if !multi::add_next(&t.text, &mut c) {
                    self.set_status("Geen volgend voorkomen", false);
                    return;
                }
            }
            Action::RemoveOccurrence => multi::remove_primary(&mut c),
            _ => match multi::select_all(&t.text, &c) {
                Some(all) => c = all,
                None => return,
            },
        }
        let t = &mut self.tabs[self.active];
        store_carets(ctx, t, &c);
        let line = edit::line_col(&t.text, c.main().1).0;
        t.scroll_line = Some(line);
        self.close_completion();
        let n = c.list.len();
        if n > 1 {
            self.set_status(format!("{n} cursors — Esc voor één cursor"), false);
        }
    }

    /// Zolang er extra cursors zijn: tekst, Backspace/Delete, Enter, Tab, pijltjes, Home/End,
    /// knippen, kopiëren en plakken bij alle cursors uitvoeren.
    pub(super) fn multi_keys(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if t.extra.is_empty() {
            return;
        }
        let unit = self.indent_unit();
        let read_only = self.tabs[self.active].read_only;
        let mut ops: Vec<Op> = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let (op, consume) = match e {
                    egui::Event::Text(t) if !read_only => (Some(Op::Insert(t.clone())), true),
                    egui::Event::Copy => (Some(Op::Copy), true),
                    egui::Event::Cut if !read_only => (Some(Op::Cut), true),
                    egui::Event::Paste(s) if !read_only => (Some(Op::Paste(s.clone())), true),
                    egui::Event::Key { key, pressed: true, modifiers: m, .. } => {
                        let ctrl = m.command || m.ctrl;
                        let sh = m.shift;
                        let plain = !ctrl && !m.alt;
                        let op = match key {
                            Key::Escape if !m.any() => Some(Op::Clear),
                            Key::Backspace if plain && !read_only => Some(Op::Back),
                            Key::Delete if plain && !read_only => Some(Op::Del),
                            Key::Enter if !m.any() && !read_only => Some(Op::Newline),
                            Key::Tab if !m.any() && !read_only => Some(Op::Insert(unit.clone())),
                            Key::ArrowLeft if !m.alt => Some(Op::Move(if ctrl { Move::WordLeft } else { Move::Left }, sh)),
                            Key::ArrowRight if !m.alt => Some(Op::Move(if ctrl { Move::WordRight } else { Move::Right }, sh)),
                            Key::ArrowUp if plain => Some(Op::Move(Move::Up, sh)),
                            Key::ArrowDown if plain => Some(Op::Move(Move::Down, sh)),
                            Key::Home if plain => Some(Op::Move(Move::Home, sh)),
                            Key::End if plain => Some(Op::Move(Move::End, sh)),
                            _ => None,
                        };
                        match op {
                            Some(o) => (Some(o), true),
                            // ongedaan maken en alles selecteren: terug naar één cursor, egui doet de rest
                            None if ctrl && matches!(key, Key::Z | Key::Y | Key::A) => (Some(Op::Clear), false),
                            None => (None, false),
                        }
                    }
                    _ => (None, false),
                };
                if let Some(o) = op {
                    ops.push(o);
                }
                !consume
            })
        });
        if ops.is_empty() {
            return;
        }
        let mut edited = false;
        for op in ops {
            let t = &mut self.tabs[self.active];
            if t.extra.is_empty() {
                break;
            }
            let c = carets_of(ctx, t);
            let mut lines = Vec::new();
            let e = match op {
                Op::Clear => {
                    t.extra.clear();
                    continue;
                }
                Op::Move(m, sh) => {
                    let nc = multi::move_all(&t.text, &c, m, sh);
                    store_carets(ctx, t, &nc);
                    continue;
                }
                Op::Copy | Op::Cut => {
                    if let Some(s) = multi::copy_text(&t.text, &c) {
                        ctx.output_mut(|o| o.copied_text = s);
                    }
                    if matches!(op, Op::Copy) {
                        continue;
                    }
                    multi::Edit::Insert("")
                }
                Op::Insert(ref s) => multi::Edit::Insert(s),
                Op::Paste(ref s) => multi::paste(s, c.list.len(), &mut lines),
                Op::Newline => multi::Edit::Newline,
                Op::Back => multi::Edit::Backspace,
                Op::Del => multi::Edit::Delete,
            };
            let (nt, nc) = multi::edit(&t.text, &c, &e);
            if nt != t.text {
                t.text = nt;
                t.dirty = true;
                t.rev += 1;
                edited = true;
            }
            store_carets(ctx, t, &nc);
        }
        if edited {
            self.close_completion();
            self.sig = None;
        }
    }

    /// Muis in de editor: Alt+klik zet een extra cursor, Alt+slepen maakt een kolomselectie,
    /// een gewone klik gaat terug naar één cursor. `old` is de selectie van vóór dit frame.
    pub(super) fn multi_mouse(&mut self, ctx: &egui::Context, idx: usize, galley: &egui::Galley, gpos: Pos2, text_rect: Rect, cw: f32, old: (usize, usize)) {
        let (pressed, down, alt, pos) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.alt, i.pointer.interact_pos()));
        let uid = self.tabs[idx].uid;
        if pressed {
            if let Some(p) = pos.filter(|p| text_rect.contains(*p)) {
                if alt {
                    let start = pos_to_line_col(galley, gpos, p, cw);
                    self.col_drag = Some(ColDrag { uid, start, old, extra: self.tabs[idx].extra.clone(), moved: false });
                } else {
                    self.tabs[idx].extra.clear();
                }
            }
        }
        let Some(d) = self.col_drag.as_mut().filter(|d| d.uid == uid) else { return };
        if down {
            let Some(p) = pos else { return };
            let cur = pos_to_line_col(galley, gpos, p, cw);
            if cur != d.start {
                d.moved = true;
            }
            if d.moved {
                let t = &mut self.tabs[idx];
                let c = multi::column(&t.text, d.start, cur);
                store_carets(ctx, t, &c);
            }
        } else {
            // losgelaten: zonder slepen is het een Alt+klik
            let d = self.col_drag.take().unwrap();
            if !d.moved {
                let t = &mut self.tabs[idx];
                let mut c = carets_of(ctx, t);
                c.list.extend(d.extra);
                c.list.push(d.old);
                let nc = multi::normalize(&c);
                store_carets(ctx, t, &nc);
            }
        }
    }
}

/// Alt+slepen of Alt+klik die nog bezig is.
pub(super) struct ColDrag {
    uid: u64,
    start: (usize, usize),
    old: (usize, usize),
    extra: Vec<(usize, usize)>,
    moved: bool,
}

/// Aantal cursors voor de statusbalk (1 als er geen extra zijn).
pub(super) fn count(t: &Tab) -> usize {
    1 + t.extra.len()
}
