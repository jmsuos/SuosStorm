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
            let _ = tx.send(Msg::Checked(u.latest(), manual));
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

    pub(crate) fn poll_updates(&mut self) {
        let Some(rx) = &self.upd.rx else { return };
        let Ok(m) = rx.try_recv() else { return };
        self.upd.rx = None;
        match m {
            Msg::Checked(Ok(r), manual) => {
                self.persist.update_checked = now_secs();
                let newer = self.upd.updater.as_ref().map(|u| u.newer(&r)).unwrap_or(false);
                if newer {
                    if !manual {
                        self.set_status(format!("SuosStorm {} is beschikbaar — klik rechtsonder op ⬆ om bij te werken", r.version()), false);
                    }
                    self.upd.phase = Phase::Available(r);
                } else {
                    self.upd.phase = Phase::UpToDate;
                }
            }
            Msg::Checked(Err(e), manual) => {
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
        self.poll_updates();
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
