//! `/buddy` in het Claude-paneel: het maatje naast de invoer, de tekstballon, aaien en de
//! kaart. De logica (uiterlijk, sprites, prompts) zit in `buddy.rs`.

use super::*;
use crate::buddy::{self, Bones, Cmd, Rarity, Soul};
use crate::claude::Item;

pub struct BuddyState {
    /// gelezen uit `~/.claude.json` (eenmalig)
    loaded: bool,
    bones: Option<Bones>,
    /// het ei komt uit: model bedenkt naam en persoonlijkheid
    hatching: Option<Receiver<Soul>>,
    /// reactie op de laatste beurt
    react: Option<Receiver<Option<String>>>,
    /// tekstballon en wanneer die begon
    bubble: Option<(String, Instant)>,
    pet_at: Option<Instant>,
    epoch: Instant,
}

impl Default for BuddyState {
    fn default() -> Self {
        BuddyState { loaded: false, bones: None, hatching: None, react: None, bubble: None, pet_at: None, epoch: Instant::now() }
    }
}

impl BuddyState {
    pub fn hatching(&self) -> bool {
        self.hatching.is_some()
    }

    pub fn bones(&self) -> Option<&Bones> {
        self.bones.as_ref()
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn rarity_color(r: Rarity) -> Color32 {
    match r {
        Rarity::Common => th().text_dim,
        Rarity::Uncommon => th().ok,
        Rarity::Rare => th().info,
        Rarity::Epic => th().brand_purple,
        Rarity::Legendary => th().warn,
    }
}

const MODEL: &str = "haiku";

impl SuosStorm {
    /// Uiterlijk afleiden (en een in Claude Code uitgekomen maatje overnemen).
    fn buddy_load(&mut self) {
        if self.buddy.loaded {
            return;
        }
        self.buddy.loaded = true;
        // de test-harnas leest niet de echte config van de gebruiker
        let cfg = if self.headless { buddy::ClaudeConfig { user_id: "anon".into(), ..Default::default() } } else { buddy::read_config() };
        let program = claude::find_claude(&self.persist.claude_program);
        self.buddy.bones = Some(buddy::roll(&cfg.user_id, buddy::Runtime::of(program.as_deref())));
        if self.persist.buddy.is_none() {
            if let Some(s) = cfg.soul {
                self.persist.buddy = Some(s);
                self.persist.buddy_muted = cfg.muted;
            }
        }
    }

    fn buddy_note(&mut self, text: String) {
        self.claude.chat.items.push(Item::Assistant { text, done: true });
    }

    /// Een `/buddy`-opdracht uit de invoer van het Claude-paneel.
    pub(crate) fn buddy_cmd(&mut self, ctx: &egui::Context, cmd: Cmd, typed: &str) {
        self.buddy_load();
        self.claude.chat.items.push(Item::User(typed.trim().to_string()));
        let name = self.persist.buddy.as_ref().map(|s| s.name.clone());
        match (cmd, name) {
            (Cmd::Show, None) => {
                self.buddy_hatch(ctx);
                self.claude.chat.items.push(Item::Buddy);
            }
            (Cmd::Show, Some(n)) => {
                self.claude.chat.items.push(Item::Buddy);
                if self.persist.buddy_muted {
                    self.buddy_note(format!("{n} is stil. Typ `/buddy on` om het terug te halen."));
                }
            }
            (Cmd::Pet, Some(n)) => {
                if self.persist.buddy_muted {
                    self.persist.buddy_muted = false;
                    self.buddy_note(format!("{n} is terug."));
                }
                self.buddy.pet_at = Some(Instant::now());
            }
            (Cmd::Off, Some(n)) => {
                self.persist.buddy_muted = true;
                self.buddy.bubble = None;
                self.buddy_note(format!("{n} is stil. Typ `/buddy on` om het terug te halen."));
            }
            (Cmd::On, Some(n)) => {
                self.persist.buddy_muted = false;
                self.buddy_note(format!("{n} is terug."));
            }
            (Cmd::Pet | Cmd::Off | Cmd::On, None) => self.buddy_note("Je hebt nog geen maatje. Typ `/buddy` om er een te laten uitkomen.".into()),
            (Cmd::Help, _) => self.buddy_note(
                "`/buddy` laat je maatje uitkomen of toont de kaart · `/buddy pet` aaien · `/buddy off` stil · `/buddy on` terug.\n\n\
                 Je maatje zit naast de invoer en reageert af en toe op het gesprek. Spreek het aan met zijn naam."
                    .into(),
            ),
        }
        self.claude.focus = true;
    }

    fn buddy_hatch(&mut self, ctx: &egui::Context) {
        if self.buddy.hatching.is_some() {
            return;
        }
        let Some(b) = self.buddy.bones.clone() else { return };
        let program = if self.headless { None } else { claude::find_claude(&self.persist.claude_program) };
        // het ei wiebelt minstens even (niet in tests)
        let wobble = Duration::from_millis(if program.is_some() { 2000 } else { 0 });
        self.buddy.hatching = Some(bg(ctx, move || {
            let t = now_ms();
            let started = Instant::now();
            let soul = program
                .and_then(|p| buddy::ask(&p, MODEL, &buddy::soul_prompt(&b)).ok())
                .and_then(|out| buddy::parse_soul(&out, t))
                .unwrap_or_else(|| buddy::fallback_soul(&b, t));
            if let Some(rest) = wobble.checked_sub(started.elapsed()) {
                std::thread::sleep(rest);
            }
            soul
        }));
    }

    /// Tekst voor `--append-system-prompt`: Claude weet dat het maatje meekijkt.
    pub(crate) fn buddy_system(&mut self) -> Option<String> {
        if self.persist.buddy_muted {
            return None;
        }
        self.persist.buddy.as_ref()?;
        self.buddy_load();
        Some(buddy::intro(self.buddy.bones.as_ref()?, self.persist.buddy.as_ref()?))
    }

    /// Na een beurt: het maatje mag reageren.
    pub(crate) fn buddy_after_turn(&mut self, ctx: &egui::Context) {
        if self.headless || self.persist.buddy_muted || self.buddy.react.is_some() {
            return;
        }
        let Some(soul) = self.persist.buddy.clone() else { return };
        self.buddy_load();
        let Some(b) = self.buddy.bones.clone() else { return };
        let Some(program) = claude::find_claude(&self.persist.claude_program) else { return };
        let items = &self.claude.chat.items;
        let Some(u) = items.iter().rposition(|i| matches!(i, Item::User(_))) else { return };
        let Item::User(user) = &items[u] else { return };
        let answer: Vec<&str> = items[u..].iter().filter_map(|i| if let Item::Assistant { text, .. } = i { Some(text.as_str()) } else { None }).collect();
        let prompt = buddy::reaction_prompt(&b, &soul, user, &answer.join("\n\n"));
        self.buddy.react = Some(bg(ctx, move || buddy::ask(&program, MODEL, &prompt).ok().and_then(|t| buddy::parse_reaction(&t))));
    }

    /// Achtergrondresultaten ophalen (elk frame).
    pub(crate) fn poll_buddy(&mut self) {
        if let Some(rx) = &self.buddy.hatching {
            if let Ok(soul) = rx.try_recv() {
                self.buddy.hatching = None;
                self.persist.buddy = Some(soul);
                self.persist.buddy_muted = false;
                self.buddy.pet_at = Some(Instant::now());
            }
        }
        if let Some(rx) = &self.buddy.react {
            match rx.try_recv() {
                Ok(r) => {
                    self.buddy.react = None;
                    if let Some(t) = r {
                        self.buddy.bubble = Some((t, Instant::now()));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.buddy.react = None,
                Err(_) => {}
            }
        }
    }

    fn buddy_visible(&self) -> bool {
        !self.persist.buddy_muted && (self.persist.buddy.is_some() || self.buddy.hatching.is_some())
    }

    /// Breedte die het maatje naast de invoer inneemt (0 = niet zichtbaar), inclusief tussenruimte.
    pub(crate) fn buddy_width(&self, ui: &egui::Ui, narrow: bool) -> f32 {
        if !self.buddy_visible() {
            return 0.0;
        }
        let cw = ui.fonts(|f| f.glyph_width(&FontId::monospace(12.0), 'M'));
        let chars = if narrow && self.buddy.hatching.is_none() { 9.0 } else { 12.0 };
        cw * chars + 2.0 * ui.spacing().item_spacing.x
    }

    /// Het maatje rechts naast de invoer; tekst in een ballon erboven.
    pub(crate) fn buddy_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, narrow: bool) {
        if !self.buddy_visible() {
            return;
        }
        self.buddy_load();
        let Some(b) = self.buddy.bones.clone() else { return };
        let tick_ms = self.buddy.epoch.elapsed().as_millis() as u64;
        let tick = tick_ms / buddy::TICK_MS;
        let col = rarity_color(b.rarity);
        let petting = self.buddy.pet_at.map(|t| t.elapsed().as_millis() as u64).filter(|&ms| ms < buddy::PET_MS);
        if petting.is_none() {
            self.buddy.pet_at = None;
        }
        let bubble_age = self.buddy.bubble.as_ref().map(|(_, t)| t.elapsed().as_millis() as u64 / buddy::TICK_MS);
        if bubble_age.is_some_and(|a| a >= buddy::BUBBLE_TICKS) {
            self.buddy.bubble = None;
        }
        let lines: Vec<String> = if self.buddy.hatching.is_some() {
            buddy::egg(tick as usize).iter().map(|s| s.to_string()).collect()
        } else if narrow {
            vec![buddy::face(&b)]
        } else {
            let excited = petting.is_some() || self.buddy.bubble.is_some();
            let (frame, blink) = if excited {
                ((tick as usize) % buddy::FRAMES, false)
            } else {
                let s = buddy::IDLE[(tick as usize) % buddy::IDLE.len()];
                (s.max(0) as usize, s < 0)
            };
            let mut l = buddy::render(&b, frame, blink);
            if let Some(ms) = petting {
                let h = buddy::hearts((ms / buddy::TICK_MS) as usize);
                if l.len() == 5 {
                    l[0] = h;
                } else {
                    l.insert(0, h);
                }
            }
            l
        };
        let name = self.persist.buddy.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| "…".into());
        let font = FontId::monospace(12.0);
        let max_w = ui.available_width();
        let r = ui
            .vertical(|ui| {
                ui.set_max_width(max_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (k, l) in lines.iter().enumerate() {
                    let c = if petting.is_some() && k == 0 && !narrow { th().err } else { col };
                    ui.add(egui::Label::new(RichText::new(l).font(font.clone()).color(c)).wrap_mode(egui::TextWrapMode::Extend).selectable(false));
                }
                let label = if b.shiny && self.buddy.hatching.is_none() { format!("✨ {name}") } else { name.clone() };
                ui.add(egui::Label::new(RichText::new(label).small().italics().color(col)).truncate().selectable(false));
            })
            .response;
        let r = ui.interact(r.rect, Id::new("buddy_sprite"), Sense::click());
        let rect = r.rect;
        if self.persist.buddy.is_some() && r.on_hover_text(format!("{name} aaien (/buddy pet)")).clicked() {
            self.buddy.pet_at = Some(Instant::now());
        }

        if let (Some((text, _)), Some(age)) = (&self.buddy.bubble, bubble_age) {
            let fade = age + buddy::FADE_TICKS >= buddy::BUBBLE_TICKS;
            let tc = if fade { th().text_dim } else { th().text };
            let bc = if fade { alpha(col, 90) } else { col };
            let text = buddy::wrap(text, 30).join("\n");
            let anchor = rect.left_top() + vec2(rect.width() * 0.5, -2.0);
            egui::Area::new(Id::new("buddy_bubble"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor)
                .pivot(Align2::RIGHT_BOTTOM)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(th().popup)
                        .stroke(Stroke::new(1.0_f32, bc))
                        .rounding(8.0)
                        .inner_margin(Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(text).italics().color(tc)).wrap_mode(egui::TextWrapMode::Extend));
                        });
                });
            // staartje naar het maatje
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("buddy_tail")));
            p.line_segment([anchor + vec2(-10.0, -1.0), anchor + vec2(0.0, 6.0)], Stroke::new(1.0_f32, bc));
        }
        // volgende animatiestap
        ctx.request_repaint_after(Duration::from_millis(buddy::TICK_MS - tick_ms % buddy::TICK_MS));
    }
}

/// De kaart van `/buddy` in het gesprek.
pub(crate) fn card_ui(ui: &mut egui::Ui, bones: Option<&Bones>, soul: Option<&Soul>, hatching: bool) {
    let Some(b) = bones else { return };
    let col = rarity_color(b.rarity);
    ui.add_space(4.0);
    egui::Frame::none().fill(th().panel_dark).stroke(Stroke::new(1.0_f32, col)).rounding(6.0).inner_margin(Margin::same(10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(320.0));
        let mono = |s: &str| RichText::new(s).font(FontId::monospace(12.0));
        let Some(s) = soul.filter(|_| !hatching) else {
            for l in buddy::egg(0) {
                ui.add(egui::Label::new(mono(l).color(th().text_dim)).wrap_mode(egui::TextWrapMode::Extend));
            }
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Er komt iets uit het ei…").italics().color(th().text_dim));
            });
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} {}", b.rarity.stars(), b.rarity.name().to_uppercase())).strong().color(col));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(b.species.to_uppercase()).strong().color(col));
            });
        });
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        for l in buddy::render(b, 0, false) {
            ui.add(egui::Label::new(mono(&l).color(col)).wrap_mode(egui::TextWrapMode::Extend));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&s.name).strong().size(15.0).color(th().heading));
            if b.shiny {
                ui.label(RichText::new("✨ SHINY").small().strong().color(th().warn));
            }
        });
        if !s.personality.is_empty() {
            ui.add(egui::Label::new(RichText::new(format!("“{}”", s.personality)).italics().color(th().text_dim)).wrap());
        }
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        for (n, v) in buddy::STATS.iter().zip(b.stats) {
            ui.label(mono(&format!("{n:<10} {} {v:>3}", buddy::bar(v))).color(th().text));
        }
        if s.hatched_at > 0 {
            ui.add_space(6.0);
            let days = now_ms().saturating_sub(s.hatched_at) / 86_400_000;
            let when = match days {
                0 => "vandaag".to_string(),
                1 => "gisteren".to_string(),
                d => format!("{d} dagen geleden"),
            };
            ui.label(RichText::new(format!("uitgekomen {when}")).small().color(th().text_dim));
        }
    });
    ui.add_space(4.0);
}
