//! Eigen sneltoetsen. `Persist::keys` koppelt de naam van een actie (`{:?}`) aan een
//! sneltoets als "Ctrl+Shift+K"; "" betekent geen sneltoets. Een eigen sneltoets gaat voor
//! de ingebouwde, en de standaardtoets van een aangepaste actie doet niets meer.

use super::*;

pub fn name_of(a: Action) -> String {
    format!("{a:?}")
}

/// Sneltoets die nu geldt voor `a`.
pub fn effective(keys: &HashMap<String, String>, a: Action) -> String {
    keys.get(&name_of(a)).cloned().unwrap_or_else(|| a.shortcut().to_string())
}

fn key_from(s: &str) -> Option<Key> {
    let s = s.trim();
    match s.to_ascii_lowercase().as_str() {
        "spatie" | "space" => return Some(Key::Space),
        "esc" | "escape" => return Some(Key::Escape),
        "del" | "delete" => return Some(Key::Delete),
        "↑" | "up" => return Some(Key::ArrowUp),
        "↓" | "down" => return Some(Key::ArrowDown),
        "←" | "left" => return Some(Key::ArrowLeft),
        "→" | "right" => return Some(Key::ArrowRight),
        _ => {}
    }
    Key::from_name(s).or_else(|| Key::from_name(&s.to_ascii_uppercase()))
}

/// "Ctrl+Alt+K" → (modifiers, toets). `None` voor iets als "Shift Shift" of "Ctrl+klik".
pub fn parse(s: &str) -> Option<(Modifiers, Key)> {
    let s = s.trim();
    if s.is_empty() || s.contains(' ') {
        return None;
    }
    // "Ctrl++" : de toets is zelf een plus
    let (mods, key) = if let Some(rest) = s.strip_suffix("++") {
        (rest, "+")
    } else if s == "+" {
        ("", "+")
    } else {
        match s.rsplit_once('+') {
            Some((m, k)) => (m, k),
            None => ("", s),
        }
    };
    let mut m = Modifiers::NONE;
    for part in mods.split('+').filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" => m = m | Modifiers::COMMAND,
            "alt" => m = m | Modifiers::ALT,
            "shift" => m = m | Modifiers::SHIFT,
            _ => return None,
        }
    }
    Some((m, key_from(key)?))
}

/// (modifiers, toets) → "Ctrl+Alt+Shift+K".
pub fn format(m: Modifiers, k: Key) -> String {
    let mut s = String::new();
    if m.ctrl || m.command {
        s.push_str("Ctrl+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    let name = match k {
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => k.name(),
        Key::Minus => "-",
        _ => k.symbol_or_name(),
    };
    s.push_str(name);
    s
}

fn exact(ev: Modifiers, want: Modifiers) -> bool {
    (ev.ctrl || ev.command) == (want.ctrl || want.command) && ev.alt == want.alt && ev.shift == want.shift
}

fn consume_exact(ctx: &egui::Context, m: Modifiers, k: Key) -> bool {
    ctx.input_mut(|i| {
        let pos = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == k && exact(*modifiers, m)));
        match pos {
            Some(p) => {
                i.events.remove(p);
                true
            }
            None => false,
        }
    })
}

/// Eigen sneltoets in dit frame? Blokkeert ook de standaardtoets van aangepaste acties.
pub fn custom_action(ctx: &egui::Context, keys: &HashMap<String, String>) -> Option<Action> {
    if keys.is_empty() {
        return None;
    }
    let mut hit = None;
    for a in ALL_ACTIONS {
        if let Some((m, k)) = keys.get(&name_of(*a)).and_then(|s| parse(s)) {
            if hit.is_none() && consume_exact(ctx, m, k) {
                hit = Some(*a);
            }
        }
    }
    for a in ALL_ACTIONS {
        if keys.contains_key(&name_of(*a)) {
            if let Some((m, k)) = parse(a.shortcut()) {
                // een andere actie die dezelfde toets als eigen sneltoets heeft, is hierboven al geweest
                while consume_exact(ctx, m, k) {}
            }
        }
    }
    hit
}

impl SuosStorm {
    /// Legt de volgende toets vast voor `key_capture`. `true` zolang er vastgelegd wordt.
    pub(super) fn capture_key(&mut self, ctx: &egui::Context) -> bool {
        let Some(a) = self.key_capture else { return false };
        let ev = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))));
        if let Some((k, m)) = ev {
            if k == Key::Escape && !m.any() {
                self.key_capture = None;
            } else {
                self.persist.keys.insert(name_of(a), format(m, k));
                self.key_capture = None;
            }
        }
        true
    }

    /// Venster *Sneltoetsen aanpassen*. `false` = sluiten.
    pub(super) fn keymap_ui(&mut self, ctx: &egui::Context, filter: &mut String) -> bool {
        let mut keep = true;
        // welke acties delen een sneltoets
        let mut by_key: HashMap<String, Vec<Action>> = HashMap::new();
        for a in ALL_ACTIONS {
            let k = effective(&self.persist.keys, *a);
            if !k.is_empty() {
                by_key.entry(k).or_default().push(*a);
            }
        }
        egui::Window::new("Sneltoetsen aanpassen")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(14.0)))
            .show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(filter).hint_text("Zoeken op naam of sneltoets").desired_width(300.0));
                ui.add_space(6.0);
                let f = filter.to_lowercase();
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    egui::Grid::new("keymap").num_columns(3).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                        for a in ALL_ACTIONS {
                            let label = a.label().trim_end_matches('…');
                            let cur = effective(&self.persist.keys, *a);
                            if !f.is_empty() && !label.to_lowercase().contains(&f) && !cur.to_lowercase().contains(&f) {
                                continue;
                            }
                            let custom = self.persist.keys.contains_key(&name_of(*a));
                            ui.label(label);
                            ui.horizontal(|ui| {
                                if self.key_capture == Some(*a) {
                                    ui.label(RichText::new("Druk op een toetscombinatie… (Esc = annuleren)").color(th().warn));
                                } else if cur.is_empty() {
                                    ui.label(RichText::new("geen").color(th().text_dim));
                                } else {
                                    let col = if custom { th().accent2 } else { th().accent };
                                    ui.label(RichText::new(&cur).monospace().color(col));
                                }
                                let others: Vec<&str> = by_key
                                    .get(&cur)
                                    .map(|v| v.iter().filter(|b| *b != a && !matches!((a, b), (Action::DebugStop, Action::StopRun) | (Action::StopRun, Action::DebugStop))).map(|b| b.label()).collect())
                                    .unwrap_or_default();
                                if !others.is_empty() {
                                    ui.label(RichText::new("⚠ dubbel").small().color(th().warn)).on_hover_text(format!("Ook voor: {}", others.join(", ")));
                                }
                                if parse(&cur).is_none() && !cur.is_empty() && !custom {
                                    ui.label(RichText::new("vast").small().color(th().text_dim)).on_hover_text("Deze sneltoets kun je niet vervangen, wel een extra toets geven");
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Wijzigen").clicked() {
                                    self.key_capture = Some(*a);
                                }
                                if ui.add_enabled(!cur.is_empty(), egui::Button::new("Weghalen").small()).clicked() {
                                    self.persist.keys.insert(name_of(*a), String::new());
                                }
                                if ui.add_enabled(custom, egui::Button::new("Standaard").small()).clicked() {
                                    self.persist.keys.remove(&name_of(*a));
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.persist.keys.is_empty(), egui::Button::new("Alles standaard")).clicked() {
                        self.persist.keys.clear();
                    }
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                        self.key_capture = None;
                    }
                });
            });
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        assert_eq!(parse("Ctrl+Alt+Shift+T"), Some((Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::T)));
        assert_eq!(parse("F11"), Some((Modifiers::NONE, Key::F11)));
        assert_eq!(parse("Ctrl+-"), Some((Modifiers::COMMAND, Key::Minus)));
        assert_eq!(parse("Ctrl+="), Some((Modifiers::COMMAND, Key::Equals)));
        assert_eq!(parse("Ctrl+/"), Some((Modifiers::COMMAND, Key::Slash)));
        assert_eq!(parse("Alt+Enter"), Some((Modifiers::ALT, Key::Enter)));
        assert_eq!(parse("Ctrl+Spatie"), Some((Modifiers::COMMAND, Key::Space)));
        assert_eq!(parse("Shift Shift"), None);
        assert_eq!(parse("Hyper+K"), None);
        for s in ["Ctrl+Alt+Shift+T", "F11", "Ctrl+-", "Alt+J", "Ctrl+Shift+F10", "Alt+Shift+Up"] {
            let (m, k) = parse(s).unwrap();
            assert_eq!(format(m, k), s);
        }
    }

    /// Elke standaardsneltoets is te lezen (of bewust geen enkele toets).
    #[test]
    fn default_shortcuts_parse() {
        for a in ALL_ACTIONS {
            let s = a.shortcut();
            if s.is_empty() || s.contains(' ') {
                continue;
            }
            assert!(parse(s).is_some(), "{a:?}: {s}");
        }
    }
}
