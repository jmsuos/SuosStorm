//! Bijwerken vanuit de app: controleren op een nieuwe release, downloaden en
//! opnieuw starten. UI-deel van `SuosStorm`; de logica zit in `update.rs`.

use super::*;
use crate::update::{Kind, Pending, Release, Updater};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrd};

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release),
    Ready(Pending),
    Error(String),
}

enum Msg {
    Checked(Result<Release, String>, bool),
    Prepared(Result<Pending, String>),
}

#[derive(Default)]
pub struct UpdState {
    pub updater: Option<Updater>,
    pub phase: Phase,
    /// venster *Bijwerken* open
    pub open: bool,
    rx: Option<Receiver<Msg>>,
    /// zoekopdracht gestart vanuit *Over SuosStorm*: een gevonden update meteen downloaden (zoals Chrome)
    auto_download: bool,
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl SuosStorm {
    /// Bij het starten: resten opruimen en (hooguit eens per dag) stil controleren.
    pub(crate) fn update_start(&mut self, ctx: &egui::Context, after_update: bool) {
        let work = eframe::storage_dir(APP_NAME).unwrap_or_else(std::env::temp_dir).join("updates");
        let u = Updater::new(VERSION, work);
        u.cleanup();
        let dev = u.is_dev();
        self.upd.updater = Some(u);
        if after_update {
            self.set_status(format!("SuosStorm is bijgewerkt naar {VERSION}"), false);
        }
        if self.persist.auto_update && !dev && now_secs().saturating_sub(self.persist.update_checked) > 24 * 3600 {
            self.check_updates(ctx, false);
        }
    }

    /// Zoekt naar een nieuwe versie; `manual` opent het venster ook als er niets is.
    pub(crate) fn check_updates(&mut self, ctx: &egui::Context, manual: bool) {
        if manual {
            self.upd.open = true;
        }
        self.begin_check(ctx, manual);
    }

    /// Bij het openen van *Over SuosStorm*: opnieuw controleren en een gevonden
    /// update meteen downloaden, net als in Chrome/Brave.
    pub(crate) fn about_check(&mut self, ctx: &egui::Context) {
        if self.upd.updater.is_none() {
            return;
        }
        match &self.upd.phase {
            Phase::Idle | Phase::UpToDate | Phase::Error(_) => {
                self.upd.phase = Phase::Idle;
                self.upd.auto_download = true;
                self.begin_check(ctx, true);
            }
            Phase::Available(r) if self.can_auto_update() => {
                let r = r.clone();
                self.start_download(ctx, r);
            }
            _ => {}
        }
    }

    /// Kan deze installatie zichzelf bijwerken (geen ontwikkelbuild, bekende installatiewijze)?
    fn can_auto_update(&self) -> bool {
        self.upd.updater.as_ref().map(|u| u.kind != Kind::Manual && !u.is_dev()).unwrap_or(false)
    }

    /// `report`: fouten tonen in plaats van stil terug naar `Idle`.
    fn begin_check(&mut self, ctx: &egui::Context, report: bool) {
        if matches!(self.upd.phase, Phase::Checking | Phase::Downloading(_) | Phase::Ready(_)) {
            return;
        }
        let Some(u) = self.upd.updater.clone() else {
            self.upd.phase = Phase::Error("Bijwerken is in deze omgeving niet beschikbaar.".into());
            return;
        };
        self.upd.phase = Phase::Checking;
        let (tx, rx) = channel();
        self.upd.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Checked(u.latest(), report));
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, ctx: &egui::Context, r: Release) {
        let Some(u) = self.upd.updater.clone() else { return };
        self.upd.done.store(0, AtomicOrd::Relaxed);
        self.upd.total.store(0, AtomicOrd::Relaxed);
        let (done, total) = (self.upd.done.clone(), self.upd.total.clone());
        let (tx, rx) = channel();
        self.upd.rx = Some(rx);
        self.upd.phase = Phase::Downloading(r.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let rp = ctx.clone();
            let res = u.prepare(&r, &move |d, t| {
                done.store(d, AtomicOrd::Relaxed);
                total.store(t, AtomicOrd::Relaxed);
                rp.request_repaint();
            });
            let _ = tx.send(Msg::Prepared(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn poll_updates(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.upd.rx else { return };
        let Ok(m) = rx.try_recv() else { return };
        self.upd.rx = None;
        match m {
            Msg::Checked(Ok(r), manual) => {
                self.persist.update_checked = now_secs();
                let newer = self.upd.updater.as_ref().map(|u| u.newer(&r)).unwrap_or(false);
                let auto = std::mem::take(&mut self.upd.auto_download);
                if newer && auto && self.can_auto_update() {
                    self.start_download(ctx, r);
                } else if newer {
                    if !manual {
                        self.set_status(format!("SuosStorm {} is beschikbaar — klik rechtsonder op ⬆ om bij te werken", r.version()), false);
                    }
                    self.upd.phase = Phase::Available(r);
                } else {
                    self.upd.phase = Phase::UpToDate;
                }
            }
            Msg::Checked(Err(e), manual) => {
                self.upd.auto_download = false;
                self.upd.phase = if manual { Phase::Error(e) } else { Phase::Idle };
            }
            Msg::Prepared(Ok(p)) => self.upd.phase = Phase::Ready(p),
            Msg::Prepared(Err(e)) => self.upd.phase = Phase::Error(e),
        }
    }

    /// Knop in de statusbalk zodra er een update klaarstaat.
    pub(crate) fn update_badge(&mut self, ui: &mut egui::Ui) {
        let label = match &self.upd.phase {
            Phase::Available(r) => format!("⬆ {}", r.version()),
            Phase::Downloading(_) => "⬆ downloaden…".to_string(),
            Phase::Ready(p) => format!("⬆ {} — herstarten", p.version),
            _ => return,
        };
        let b = ui.add(egui::Button::new(RichText::new(label).small().color(th().accent)).frame(false));
        if b.on_hover_text("Nieuwe versie van SuosStorm").clicked() {
            self.upd.open = true;
        }
    }

    /// Slaat alles op, start de update en sluit SuosStorm.
    fn restart_for_update(&mut self, ctx: &egui::Context) {
        let Phase::Ready(p) = &self.upd.phase else { return };
        let p = p.clone();
        if self.tabs.iter().any(|t| t.dirty) && !self.save_all() {
            self.set_status("Opslaan mislukt; de update wacht tot alles is opgeslagen", true);
            return;
        }
        let args: Vec<String> = self.root.iter().map(|r| r.display().to_string()).collect();
        match p.finish(&args) {
            Ok(()) => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.upd.phase = Phase::Error(e),
        }
    }

    pub(crate) fn update_ui(&mut self, ctx: &egui::Context) {
        if !self.upd.open {
            return;
        }
        self.poll_updates(ctx);
        let mut open = true;
        let mut download: Option<Release> = None;
        let mut restart = false;
        let mut check = false;
        let kind = self.upd.updater.as_ref().map(|u| (u.kind, u.reason.clone(), u.is_dev()));
        egui::Window::new("Bijwerken")
            .id(Id::new("update_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                ui.label(format!("Je gebruikt SuosStorm {VERSION}."));
                if let Some((k, _, _)) = &kind {
                    if *k != Kind::Manual {
                        ui.label(RichText::new(format!("Geïnstalleerd als: {}", k.name())).small().color(th().text_dim));
                    }
                }
                ui.add_space(6.0);
                match &self.upd.phase {
                    Phase::Idle => {
                        if ui.button("Controleren op updates").clicked() {
                            check = true;
                        }
                    }
                    Phase::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Zoeken naar een nieuwe versie…");
                        });
                    }
                    Phase::UpToDate => {
                        ui.label(RichText::new("✔ Je hebt de nieuwste versie.").color(th().ok));
                        if kind.as_ref().map(|k| k.2).unwrap_or(false) {
                            ui.label(RichText::new("(Dit is een ontwikkelbuild; die wordt niet automatisch bijgewerkt.)").small().color(th().text_dim));
                        }
                        if ui.button("Opnieuw controleren").clicked() {
                            check = true;
                        }
                    }
                    Phase::Available(r) => {
                        ui.label(RichText::new(format!("SuosStorm {} is beschikbaar.", r.version())).strong().color(th().heading));
                        notes(ui, r);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            match &kind {
                                Some((Kind::Manual, reason, _)) => {
                                    ui.label(RichText::new(reason).color(th().warn));
                                }
                                Some(_) => {
                                    if ui.button("Bijwerken").clicked() {
                                        download = Some(r.clone());
                                    }
                                }
                                None => {}
                            }
                            if ui.button("Downloadpagina").clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(&r.url));
                            }
                        });
                    }
                    Phase::Downloading(r) => {
                        let d = self.upd.done.load(AtomicOrd::Relaxed);
                        let t = self.upd.total.load(AtomicOrd::Relaxed).max(1);
                        ui.label(format!("SuosStorm {} downloaden en controleren…", r.version()));
                        ui.add(egui::ProgressBar::new(d as f32 / t as f32).show_percentage());
                    }
                    Phase::Ready(p) => {
                        ui.label(RichText::new(format!("SuosStorm {} staat klaar.", p.version)).strong().color(th().ok));
                        ui.label("Bij het herstarten wordt alles opgeslagen; je project gaat daarna weer open.");
                        if ui.button("Nu herstarten").clicked() {
                            restart = true;
                        }
                    }
                    Phase::Error(e) => {
                        ui.label(RichText::new(e).color(th().err));
                        if ui.button("Opnieuw proberen").clicked() {
                            check = true;
                        }
                    }
                }
                ui.add_space(8.0);
                ui.separator();
                ui.checkbox(&mut self.persist.auto_update, "Elke dag automatisch controleren");
            });
        if !open {
            self.upd.open = false;
        }
        if check {
            self.upd.phase = Phase::Idle;
            self.check_updates(ctx, true);
        }
        if let Some(r) = download {
            self.start_download(ctx, r);
        }
        if restart {
            self.restart_for_update(ctx);
        }
    }
}

impl SuosStorm {
    /// Inhoud van *Over SuosStorm*: een kaart met naam, updatestatus en versie,
    /// naar het voorbeeld van de Over-pagina van Chrome/Brave.
    pub(crate) fn about_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut restart = false;
        let mut check = false;
        let mut download: Option<Release> = None;
        let info = self.upd.updater.as_ref().map(|u| (u.kind, u.reason.clone(), u.is_dev()));
        let auto = self.can_auto_update();
        let dev = info.as_ref().map(|i| i.2).unwrap_or(VERSION.contains("-dev"));
        let icon = self.brand.icon.clone();
        let width = 440.0;
        let row_margin = Margin::symmetric(16.0, 14.0);

        egui::Frame::none()
            .fill(th().panel_dark)
            .stroke(Stroke::new(1.0_f32, th().border))
            .rounding(10.0)
            .show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                // kop: logo en naam
                egui::Frame::none().inner_margin(Margin::symmetric(16.0, 16.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(t) = &icon {
                            ui.add(egui::Image::new(t).fit_to_exact_size(vec2(44.0, 44.0)));
                            ui.add_space(8.0);
                        }
                        ui.label(RichText::new("SuosStorm").size(26.0).color(th().heading));
                    });
                });
                ui.separator();
                // status
                egui::Frame::none().inner_margin(row_margin).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let (glyph, color) = match &self.upd.phase {
                            _ if info.is_none() => (Some("i"), th().text_dim),
                            Phase::Checking | Phase::Downloading(_) => (None, th().accent),
                            Phase::Idle | Phase::UpToDate => (Some("✔"), th().ok),
                            Phase::Available(_) | Phase::Ready(_) => (Some("⬆"), th().accent),
                            Phase::Error(_) => (Some("!"), th().err),
                        };
                        status_icon(ui, glyph, color);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let title = |ui: &mut egui::Ui, t: String| {
                                ui.label(RichText::new(t).size(15.0).color(th().text));
                            };
                            match &self.upd.phase {
                                _ if info.is_none() => title(ui, "Automatisch bijwerken is hier niet beschikbaar".into()),
                                Phase::Idle => title(ui, "SuosStorm".into()),
                                Phase::Checking => title(ui, "Controleren op updates…".into()),
                                Phase::UpToDate => title(ui, "SuosStorm is up-to-date".into()),
                                Phase::Available(r) => {
                                    title(ui, format!("SuosStorm {} is beschikbaar", r.version()));
                                    if !auto {
                                        let why = match &info {
                                            Some((Kind::Manual, reason, _)) if !reason.is_empty() => reason.clone(),
                                            _ if dev => "Dit is een ontwikkelbuild; die wordt niet automatisch bijgewerkt.".into(),
                                            _ => String::new(),
                                        };
                                        if !why.is_empty() {
                                            ui.label(RichText::new(why).small().color(th().warn));
                                        }
                                    }
                                }
                                Phase::Downloading(r) => {
                                    let d = self.upd.done.load(AtomicOrd::Relaxed);
                                    let t = self.upd.total.load(AtomicOrd::Relaxed);
                                    let pct = if t > 0 { format!(" ({}%)", d * 100 / t) } else { String::new() };
                                    title(ui, format!("SuosStorm wordt bijgewerkt naar {}{pct}", r.version()));
                                }
                                Phase::Ready(p) => {
                                    title(ui, "Bijna up-to-date!".into());
                                    ui.label(
                                        RichText::new(format!("Start SuosStorm opnieuw om de update naar {} te voltooien.", p.version))
                                            .color(th().text_dim),
                                    );
                                }
                                Phase::Error(e) => {
                                    title(ui, "Er is een fout opgetreden bij het controleren op updates".into());
                                    ui.label(RichText::new(e).small().color(th().err));
                                }
                            }
                            let build = if dev { "Ontwikkelbuild" } else { "Officiële build" };
                            let bits = if cfg!(target_pointer_width = "64") { "64-bits" } else { "32-bits" };
                            ui.label(RichText::new(format!("Versie {VERSION} ({build}) ({bits})")).color(th().accent));
                            let mut sys = format!("{} {}", os_name(), std::env::consts::ARCH);
                            if let Some((k, _, _)) = &info {
                                if *k != Kind::Manual {
                                    sys.push_str(&format!(" · {}", k.name()));
                                }
                            }
                            ui.label(RichText::new(sys).small().color(th().text_dim));
                        });
                    });
                    match &self.upd.phase {
                        Phase::Downloading(_) => {
                            let d = self.upd.done.load(AtomicOrd::Relaxed);
                            let t = self.upd.total.load(AtomicOrd::Relaxed).max(1);
                            ui.add_space(10.0);
                            ui.add(egui::ProgressBar::new(d as f32 / t as f32).desired_height(6.0));
                        }
                        Phase::Ready(_) => {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_space(36.0);
                                if ui.button(RichText::new("Opnieuw starten").strong()).clicked() {
                                    restart = true;
                                }
                            });
                        }
                        Phase::Available(r) => {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_space(36.0);
                                if auto && ui.button("Bijwerken").clicked() {
                                    download = Some(r.clone());
                                }
                                if ui.button("Downloadpagina").clicked() {
                                    ctx.open_url(egui::OpenUrl::new_tab(&r.url));
                                }
                            });
                        }
                        Phase::Error(_) | Phase::UpToDate | Phase::Idle if info.is_some() => {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_space(36.0);
                                let t = if matches!(self.upd.phase, Phase::Error(_)) { "Opnieuw proberen" } else { "Controleren op updates" };
                                if ui.button(t).clicked() {
                                    check = true;
                                }
                            });
                        }
                        _ => {}
                    }
                });
                ui.separator();
                // links
                let notes_url = match &self.upd.phase {
                    Phase::Available(r) | Phase::Downloading(r) if !r.url.is_empty() => r.url.clone(),
                    _ => format!("https://github.com/{}/releases", crate::update::REPO),
                };
                link_row(ui, ctx, "Wat is er nieuw in SuosStorm", &notes_url, row_margin);
                ui.separator();
                link_row(ui, ctx, "Hulp bij SuosStorm", &format!("https://github.com/{}", crate::update::REPO), row_margin);
            });
        ui.add_space(8.0);
        ui.checkbox(&mut self.persist.auto_update, "Elke dag automatisch controleren op updates");

        if check {
            self.upd.phase = Phase::Idle;
            self.about_check(ctx);
        }
        if let Some(r) = download {
            self.start_download(ctx, r);
        }
        if restart {
            self.restart_for_update(ctx);
        }
    }
}

/// Rond statuspictogram links in de kaart; zonder teken: draaiende spinner.
fn status_icon(ui: &mut egui::Ui, glyph: Option<&str>, color: Color32) {
    let size = vec2(26.0, 26.0);
    match glyph {
        None => {
            ui.add_sized(size, egui::Spinner::new().size(20.0).color(color));
        }
        Some(g) => {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let p = ui.painter();
            p.circle_stroke(rect.center(), 11.0, Stroke::new(1.6_f32, color));
            p.text(rect.center(), Align2::CENTER_CENTER, g, egui::FontId::proportional(13.0), color);
        }
    }
}

/// Klikbare rij over de volle breedte met ↗ rechts, die een webpagina opent.
fn link_row(ui: &mut egui::Ui, ctx: &egui::Context, text: &str, url: &str, margin: Margin) {
    let bg = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::none()
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).color(th().text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("↗").color(th().text_dim));
                });
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_text(url)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().set(bg, egui::Shape::rect_filled(resp.rect, 0.0, th().hover));
    }
    if resp.clicked() {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        o => o,
    }
}

fn notes(ui: &mut egui::Ui, r: &Release) {
    let text = r.notes.clone().unwrap_or_default();
    if text.trim().is_empty() {
        return;
    }
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for line in text.lines() {
            let l = line.trim_end();
            if let Some(h) = l.strip_prefix("## ").or_else(|| l.strip_prefix("# ")) {
                ui.label(RichText::new(h).strong().color(th().heading));
            } else if let Some(item) = l.strip_prefix("* ").or_else(|| l.strip_prefix("- ")) {
                ui.label(format!("• {item}"));
            } else if !l.is_empty() {
                ui.label(l);
            }
        }
    });
}
