//! Paneel *Claude Code*: chatten met Claude Code over het open project.
//! UI-deel van `SuosStorm`; de logica (proces, stream-json, gesprek) zit in `claude.rs`.

use super::*;
use crate::claude::{self, Chat, Item, Mode};
use crate::markdown::Block;
use crate::viewer::MdRender;

/// Selectie uit de editor die met de volgende vraag meegaat.
#[derive(Clone)]
pub struct Snippet {
    pub path: Option<PathBuf>,
    /// regels, 1-gebaseerd (van, tot)
    pub lines: (usize, usize),
    pub text: String,
    pub lang: String,
}

#[derive(Default)]
pub struct ClaudeState {
    pub chat: Chat,
    run: Option<claude::Run>,
    pub input: String,
    /// invoerveld focus geven (volgende frame)
    pub focus: bool,
    pub snippet: Option<Snippet>,
    started: Option<Instant>,
    /// uitgeklapte tools (id)
    open: HashSet<String>,
    /// geparste Markdown per gespreksregel: (tekstlengte, blokken)
    md: HashMap<usize, (usize, Arc<Vec<Block>>)>,
    /// laatste vraag (voor "Toestaan en doorgaan")
    last_prompt: String,
    /// de lopende beurt heeft tools gebruikt (project vernieuwen na afloop)
    touched: bool,
}

impl ClaudeState {
    pub fn running(&self) -> bool {
        self.run.is_some()
    }
}

pub const INPUT_ID: &str = "claude_input";

const MODELS: &[(&str, &str)] = &[("", "Standaard"), ("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")];

impl SuosStorm {
    fn claude_key(&self) -> String {
        self.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default()
    }

    /// Paneel tonen en het invoerveld focus geven (of verbergen als het al focus heeft).
    pub(crate) fn toggle_claude(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|m| m.has_focus(Id::new(INPUT_ID)));
        if self.persist.show_claude && focused {
            self.persist.show_claude = false;
            self.focus_editor = true;
        } else {
            self.persist.show_claude = true;
            self.claude.focus = true;
        }
    }

    /// De selectie (of de regel onder de cursor) van de actieve tab als context meesturen.
    pub(crate) fn ask_claude(&mut self) {
        if let Some(t) = self.tabs.get(self.active).filter(|t| t.image.is_none()) {
            let (a, b) = (t.sel.0.min(t.sel.1), t.sel.0.max(t.sel.1));
            let n = t.text.chars().count();
            let (a, b) = (a.min(n), b.min(n));
            let line_of = |c: usize| t.text.chars().take(c).filter(|&ch| ch == '\n').count() + 1;
            let (la, mut lb) = (line_of(a), line_of(b));
            let text: String = if a == b {
                t.text.lines().nth(la - 1).unwrap_or("").to_string()
            } else {
                // selectie tot aan het begin van een regel telt die regel niet mee
                if b > a && t.text.chars().nth(b - 1) == Some('\n') {
                    lb = lb.saturating_sub(1).max(la);
                }
                t.text.chars().skip(a).take(b - a).collect()
            };
            let lang = t
                .path
                .as_deref()
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            self.claude.snippet = Some(Snippet { path: t.path.clone(), lines: (la, lb), text, lang });
        }
        self.persist.show_claude = true;
        self.claude.focus = true;
    }

    fn rel(&self, p: &Path) -> String {
        self.root
            .as_ref()
            .and_then(|r| p.strip_prefix(r).ok())
            .map(|x| x.display().to_string())
            .unwrap_or_else(|| p.display().to_string())
    }

    /// Bouwt de prompt: vraag + context uit de editor.
    fn claude_prompt(&self, question: &str) -> String {
        let mut p = question.trim().to_string();
        let mut ctx = Vec::new();
        if let Some(s) = &self.claude.snippet {
            let name = s.path.as_deref().map(|x| self.rel(x)).unwrap_or_else(|| "naamloos bestand".into());
            let fence = if s.text.contains("```") { "````" } else { "```" };
            ctx.push(format!(
                "Selectie uit `{name}` (regels {}–{}):\n{fence}{}\n{}\n{fence}",
                s.lines.0, s.lines.1, s.lang, s.text.trim_end_matches('\n')
            ));
        } else if self.persist.claude_file_ctx {
            if let Some(t) = self.tabs.get(self.active) {
                if let Some(path) = &t.path {
                    let line = t.text.chars().take(t.sel.1).filter(|&c| c == '\n').count() + 1;
                    let dirty = if t.dirty { " (met niet-opgeslagen wijzigingen in de editor)" } else { "" };
                    ctx.push(format!("Het actieve bestand in de editor is `{}`, cursor op regel {line}{dirty}.", self.rel(path)));
                }
            }
        }
        if !ctx.is_empty() {
            p.push_str("\n\n---\nContext uit de IDE (SuosStorm):\n");
            p.push_str(&ctx.join("\n\n"));
        }
        p
    }

    pub(crate) fn claude_send(&mut self, ctx: &egui::Context, question: String, mode: Mode) {
        if let Some(cmd) = crate::buddy::parse_cmd(&question) {
            self.buddy_cmd(ctx, cmd, &question);
            return;
        }
        if self.claude.running() || question.trim().is_empty() {
            return;
        }
        if !self.project_trusted() {
            // Claude Code leest .claude/settings.json (hooks, toestemmingen) uit de projectmap
            self.claude.chat.user(&question);
            self.claude.chat.items.push(Item::Error(
                "Beperkte modus: vertrouw eerst dit project (balk bovenaan), want Claude Code gebruikt de instellingen en hooks uit .claude/ van het project.".into(),
            ));
            return;
        }
        let Some(program) = claude::find_claude(&self.persist.claude_program) else {
            self.claude.chat.user(&question);
            self.claude.chat.items.push(Item::Error(
                "Claude Code is niet gevonden. Installeer het (zie claude.com/claude-code) en log één keer in met `claude` in een terminal, of stel het pad in bij Instellingen → Claude Code.".into(),
            ));
            return;
        };
        let cwd = self.root.clone().unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let prompt = self.claude_prompt(&question);
        let mut shown = question.trim().to_string();
        if let Some(s) = self.claude.snippet.take() {
            let name = s.path.as_deref().map(|x| self.rel(x)).unwrap_or_else(|| "naamloos".into());
            shown.push_str(&format!("\n↳ selectie: {name}:{}–{}", s.lines.0, s.lines.1));
        }
        // eerste vraag na een herstart: vorige sessie van dit project voortzetten
        if self.claude.chat.session.is_none() {
            self.claude.chat.session = self.persist.claude_sessions.get(&self.claude_key()).cloned();
        }
        let req = claude::Request {
            cwd,
            prompt,
            session: self.claude.chat.session.clone(),
            mode,
            model: self.persist.claude_model.clone(),
            system: self.buddy_system(),
        };
        let c = ctx.clone();
        let repaint: terminal::Repaint = Arc::new(move || c.request_repaint());
        self.claude.chat.user(&shown);
        match claude::start(&program, &req, repaint) {
            Ok(r) => {
                self.claude.run = Some(r);
                self.claude.started = Some(Instant::now());
                self.claude.last_prompt = question;
                self.claude.touched = false;
            }
            Err(e) => self.claude.chat.items.push(Item::Error(format!("Kan {} niet starten: {e}", program.display()))),
        }
    }

    /// Gebeurtenissen van de lopende beurt verwerken (elk frame).
    pub(crate) fn poll_claude(&mut self, ctx: &egui::Context) {
        self.poll_buddy();
        let Some(run) = &self.claude.run else { return };
        let mut events = Vec::new();
        while let Ok(e) = run.rx.try_recv() {
            events.push(e);
        }
        let mut disk = false;
        let mut ended = false;
        for e in events {
            ended |= matches!(e, claude::Event::Exit { .. });
            if matches!(e, claude::Event::ToolResult { .. }) {
                self.claude.touched = true;
            }
            disk |= self.claude.chat.apply(e);
        }
        if disk {
            self.check_disk_changes();
        }
        if ended {
            self.claude.run = None;
            self.claude.started = None;
            if let Some(s) = self.claude.chat.session.clone() {
                let k = self.claude_key();
                self.persist.claude_sessions.insert(k, s);
            }
            if self.claude.touched {
                self.tree_cache.clear();
                self.reindex(ctx);
                self.git_refresh(ctx);
            }
            self.buddy_after_turn(ctx);
        } else {
            ctx.request_repaint_after(Duration::from_millis(500)); // looptijd bijwerken
        }
    }

    pub(crate) fn claude_stop(&mut self) {
        if let Some(r) = &self.claude.run {
            r.kill();
        }
    }

    fn claude_new(&mut self) {
        self.claude_stop();
        self.claude.run = None;
        self.claude.started = None;
        self.claude.chat.clear();
        self.claude.md.clear();
        self.claude.open.clear();
        let k = self.claude_key();
        self.persist.claude_sessions.remove(&k);
    }

    pub(crate) fn claude_ui(&mut self, ctx: &egui::Context) {
        if !self.persist.show_claude {
            return;
        }
        egui::SidePanel::right("claude")
            .resizable(true)
            .default_width(400.0)
            .width_range(260.0..=900.0)
            .frame(egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(0.0, 4.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Claude Code").strong().color(th().heading));
                    if !self.claude.chat.model.is_empty() {
                        ui.label(RichText::new(&self.claude.chat.model).small().color(th().text_dim));
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        if ui.small_button("×").on_hover_text("Verbergen").clicked() {
                            self.persist.show_claude = false;
                        }
                        let can_new = !self.claude.chat.items.is_empty() || self.claude.chat.session.is_some()
                            || self.persist.claude_sessions.contains_key(&self.claude_key());
                        if ui.add_enabled(can_new, egui::Button::new("Nieuw gesprek").small()).clicked() {
                            self.claude_new();
                        }
                    });
                });
                egui::TopBottomPanel::bottom("claude_input")
                    .frame(egui::Frame::none().inner_margin(Margin::symmetric(8.0, 6.0)))
                    .show_inside(ui, |ui| self.claude_input_ui(ui, ctx));
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(th().editor_bg))
                    .show_inside(ui, |ui| self.claude_chat_ui(ui, ctx));
            });
    }

    fn claude_input_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut send = false;
        let mut drop_snippet = false;
        if let Some(s) = &self.claude.snippet {
            let name = s.path.as_deref().map(|x| self.rel(x)).unwrap_or_else(|| "naamloos".into());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("↳ selectie: {name}:{}–{}", s.lines.0, s.lines.1)).small().color(th().info))
                    .on_hover_text(s.text.chars().take(600).collect::<String>());
                if ui.small_button("×").on_hover_text("Niet meesturen").clicked() {
                    drop_snippet = true;
                }
            });
        }
        if drop_snippet {
            self.claude.snippet = None;
        }
        let id = Id::new(INPUT_ID);
        let has_focus = ui.memory(|m| m.has_focus(id));
        // Enter verstuurt, Shift+Enter is een nieuwe regel
        if has_focus && !self.claude.running() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            send = true;
        }
        let hint = if self.claude.running() { "Claude is bezig…" } else { "Vraag Claude iets over dit project (Enter = versturen, Shift+Enter = nieuwe regel)" };
        // het /buddy-maatje rechts naast de invoer
        let narrow = ui.available_width() < 300.0;
        let bw = self.buddy_width(ui, narrow);
        let mut r = None;
        ui.horizontal_top(|ui| {
            let w = (ui.available_width() - bw).max(80.0);
            let h = ui.available_height();
            ui.allocate_ui_with_layout(vec2(w, h), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_width(w);
                let te = egui::TextEdit::multiline(&mut self.claude.input)
                    .id(id)
                    .hint_text(hint)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .lock_focus(true);
                r = Some(egui::ScrollArea::vertical().max_height(200.0).id_source("claude_input_scroll").show(ui, |ui| ui.add(te)).inner);
            });
            if bw > 0.0 {
                self.buddy_ui(ui, ctx, narrow);
            }
        });
        let Some(r) = r else { return };
        if self.claude.focus {
            r.request_focus();
            self.claude.focus = false;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mode = self.persist.claude_mode;
            egui::ComboBox::from_id_source("claude_mode")
                .selected_text(RichText::new(mode.label()).small())
                .width(170.0)
                .show_ui(ui, |ui| {
                    for m in claude::MODES {
                        ui.selectable_value(&mut self.persist.claude_mode, *m, m.label());
                    }
                })
                .response
                .on_hover_text("Wat Claude zonder te vragen mag doen (--permission-mode). Toestemming per actie kan in dit paneel niet.");
            let cur = MODELS.iter().find(|m| m.0 == self.persist.claude_model).map(|m| m.1.to_string()).unwrap_or_else(|| self.persist.claude_model.clone());
            egui::ComboBox::from_id_source("claude_model")
                .selected_text(RichText::new(cur).small())
                .width(90.0)
                .show_ui(ui, |ui| {
                    for (k, l) in MODELS {
                        ui.selectable_value(&mut self.persist.claude_model, k.to_string(), *l);
                    }
                })
                .response
                .on_hover_text("Model (--model); 'Standaard' volgt de instelling van Claude Code");
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if self.claude.running() {
                    if ui.button("Stop").clicked() {
                        self.claude_stop();
                    }
                } else if ui.add_enabled(!self.claude.input.trim().is_empty(), egui::Button::new("Versturen")).clicked() {
                    send = true;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.persist.claude_file_ctx, RichText::new("Actief bestand meesturen").small())
                .on_hover_text("Vertelt Claude welk bestand open staat en op welke regel de cursor staat");
        });
        if send {
            let q = std::mem::take(&mut self.claude.input);
            let mode = self.persist.claude_mode;
            self.claude_send(ctx, q, mode);
            self.claude.focus = true;
        }
    }

    fn claude_chat_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let root = self.root.clone();
        let mut open_file: Option<PathBuf> = None;
        let mut clicked_link: Option<String> = None;
        let mut toggle: Option<String> = None;
        let mut retry: Option<Mode> = None;
        let running = self.claude.running();
        let elapsed = self.claude.started.map(|s| s.elapsed().as_secs()).unwrap_or(0);

        egui::ScrollArea::vertical()
            .id_source("claude_chat")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                egui::Frame::none().inner_margin(Margin::symmetric(10.0, 8.0)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    if self.claude.chat.items.is_empty() {
                        self.claude_empty_ui(ui);
                    }
                    let ClaudeState { chat, md, open, .. } = &mut self.claude;
                    let (bones, soul, hatching) = (self.buddy.bones(), self.persist.buddy.as_ref(), self.buddy.hatching());
                    let last_summary = chat.items.iter().rposition(|i| matches!(i, Item::Summary(_)));
                    for (k, it) in chat.items.iter().enumerate() {
                        ui.push_id(k, |ui| match it {
                            Item::User(t) => {
                                ui.add_space(6.0);
                                egui::Frame::none().fill(th().widget).rounding(6.0).inner_margin(Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(egui::Label::new(RichText::new(t).color(th().text)).selectable(true));
                                });
                                ui.add_space(2.0);
                            }
                            Item::Assistant { text, .. } => {
                                let e = md.entry(k).or_insert_with(|| (usize::MAX, Arc::new(Vec::new())));
                                if e.0 != text.len() {
                                    *e = (text.len(), Arc::new(markdown::parse(text)));
                                }
                                let blocks = e.1.clone();
                                let mut r = MdRender { imgs: &mut self.md_images, dir: root.as_deref(), clicked: &mut clicked_link, ctx };
                                r.blocks(ui, &blocks, th().text);
                            }
                            Item::Tool(t) => {
                                let is_open = open.contains(&t.id);
                                let (mark, col) = match &t.result {
                                    None => ("…", th().info),
                                    Some((_, false)) => ("✓", th().ok),
                                    Some((_, true)) => ("✗", th().err),
                                };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(mark).color(col).monospace());
                                    let head = RichText::new(format!("{} {}", if is_open { "▾" } else { "▸" }, t.name)).strong().color(th().function);
                                    if ui.add(egui::Label::new(head).sense(Sense::click())).on_hover_text("Details tonen").clicked() {
                                        toggle = Some(t.id.clone());
                                    }
                                    let sum = t.summary(root.as_deref());
                                    if let Some(f) = t.file() {
                                        if ui.link(RichText::new(sum).small()).on_hover_text("Openen in de editor").clicked() {
                                            open_file = Some(f);
                                        }
                                    } else if !sum.is_empty() {
                                        ui.add(egui::Label::new(RichText::new(sum).small().monospace().color(th().text_dim)).truncate());
                                    }
                                });
                                if is_open {
                                    tool_details_ui(ui, t);
                                }
                            }
                            Item::Buddy => crate::buddyui::card_ui(ui, bones, soul, hatching),
                            Item::Error(e) => {
                                egui::Frame::none().fill(alpha(th().err, 30)).rounding(4.0).inner_margin(Margin::same(6.0)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(egui::Label::new(RichText::new(e).color(th().err)).selectable(true));
                                });
                            }
                            Item::Summary(s) => {
                                let mut parts = Vec::new();
                                if s.turns > 0 {
                                    parts.push(format!("{} {}", s.turns, if s.turns == 1 { "stap" } else { "stappen" }));
                                }
                                if s.ms > 0 {
                                    parts.push(format!("{:.1} s", s.ms as f64 / 1000.0).replace('.', ","));
                                }
                                if s.cost > 0.0 {
                                    parts.push(format!("${:.4}", s.cost).replace('.', ","));
                                }
                                let head = if s.error { "✗ gestopt" } else { "✓ klaar" };
                                let line = if parts.is_empty() { head.to_string() } else { format!("{head} · {}", parts.join(" · ")) };
                                ui.label(RichText::new(line).small().color(th().text_dim));
                                if !s.denials.is_empty() {
                                    ui.label(
                                        RichText::new(format!("Niet toegestaan in deze modus: {}", s.denials.join(", ")))
                                            .small()
                                            .color(th().warn),
                                    );
                                    if Some(k) == last_summary && !running {
                                        let wider = self.persist.claude_mode.wider();
                                        if ui
                                            .button(format!("Doorgaan met ‘{}’", wider.label()))
                                            .on_hover_text("Zet de modus ruimer en laat Claude verdergaan")
                                            .clicked()
                                        {
                                            retry = Some(wider);
                                        }
                                    }
                                }
                                ui.add_space(4.0);
                                ui.separator();
                            }
                        });
                    }
                    if running {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(format!("Claude werkt… {elapsed} s")).color(th().text_dim));
                        });
                    }
                    let changed = &self.claude.chat.changed;
                    if !changed.is_empty() && !running {
                        ui.add_space(6.0);
                        ui.label(RichText::new("Gewijzigd in dit gesprek").small().strong().color(th().heading));
                        for p in changed {
                            let rel = root.as_ref().and_then(|r| p.strip_prefix(r).ok()).map(|x| x.display().to_string()).unwrap_or_else(|| p.display().to_string());
                            if ui.link(RichText::new(rel).small()).clicked() {
                                open_file = Some(p.clone());
                            }
                        }
                    }
                });
            });

        if let Some(id) = toggle {
            if !self.claude.open.remove(&id) {
                self.claude.open.insert(id);
            }
        }
        if let Some(p) = open_file {
            if p.is_file() {
                self.open_file(&p, None);
            } else {
                self.set_status(format!("Niet gevonden: {}", p.display()), true);
            }
        }
        if let Some(url) = clicked_link {
            self.open_link(ctx, root.as_deref(), &url);
        }
        if let Some(m) = retry {
            // "Alles toestaan" geldt alleen voor deze ene beurt, niet blijvend voor alle projecten
            if m != Mode::Bypass {
                self.persist.claude_mode = m;
            }
            self.claude_send(ctx, "Ga verder met de vorige opdracht; wat eerst niet mocht, mag nu wel.".into(), m);
        }
    }

    fn claude_empty_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(RichText::new("Stel Claude Code een vraag of geef een opdracht over dit project.").color(th().text));
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Claude leest en zoekt zelf in het project; wat het mag wijzigen kies je met de modus onder het invoerveld. \
                 Gewijzigde bestanden worden in de editor herladen. Selecteer code en kies ‘Vraag Claude over selectie’ \
                 (rechtermuisknop) om die mee te sturen.",
            )
            .small()
            .color(th().text_dim),
        );
        if self.persist.claude_sessions.contains_key(&self.claude_key()) {
            ui.add_space(4.0);
            ui.label(RichText::new("De volgende vraag gaat verder in het vorige gesprek van dit project; ‘Nieuw gesprek’ begint opnieuw.").small().color(th().info));
        }
        if claude::find_claude(&self.persist.claude_program).is_none() {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Claude Code is niet gevonden. Installeer het (claude.com/claude-code), log één keer in met `claude` in een terminal, of stel het pad in bij Instellingen.")
                    .small()
                    .color(th().warn),
            );
        }
    }
}

/// Details van een tool: diff voor bewerkingen, anders invoer en uitvoer.
fn tool_details_ui(ui: &mut egui::Ui, t: &claude::Tool) {
    egui::Frame::none().fill(th().panel_dark).rounding(4.0).inner_margin(Margin::same(6.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let edits = t.edit_texts();
        egui::ScrollArea::both().max_height(320.0).id_source(("claude_tool", &t.id)).auto_shrink([false, true]).show(ui, |ui| {
            let mono = |s: &str| RichText::new(s).monospace().size(12.0);
            if !edits.is_empty() {
                for (k, (old, new)) in edits.iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    for (kind, line) in history::diff_lines(old, new) {
                        let (pre, bg) = match kind {
                            history::Line::Same => (" ", Color32::TRANSPARENT),
                            history::Line::Removed => ("-", th().diff_del_bg),
                            history::Line::Added => ("+", th().diff_add_bg),
                        };
                        egui::Frame::none().fill(bg).show(ui, |ui| {
                            ui.add(egui::Label::new(mono(&format!("{pre} {line}")).color(th().text)).wrap_mode(egui::TextWrapMode::Extend));
                        });
                    }
                }
            } else {
                let input = match &t.input {
                    serde_json::Value::Object(o) if o.is_empty() => String::new(),
                    v => serde_json::to_string_pretty(v).unwrap_or_default(),
                };
                if !input.is_empty() {
                    ui.add(egui::Label::new(mono(&input).color(th().text_dim)).wrap_mode(egui::TextWrapMode::Extend));
                }
            }
            if let Some((out, err)) = &t.result {
                if !out.is_empty() && (edits.is_empty() || *err) {
                    ui.separator();
                    let shown: String = out.lines().take(400).collect::<Vec<_>>().join("\n");
                    let col = if *err { th().err } else { th().text };
                    ui.add(egui::Label::new(mono(&shown).color(col)).wrap_mode(egui::TextWrapMode::Extend).selectable(true));
                }
            }
        });
    });
}
