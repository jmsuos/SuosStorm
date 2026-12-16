//! Paneel *Deployment*: servers (uploaden/downloaden, automatisch bij opslaan),
//! scripts uit package.json/composer.json en Docker-containers.
//! UI-deel van `SuosStorm`; de logica zit in `deploy.rs`.

use super::*;
use crate::deploy::{self, Container, Protocol, Script, Target};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum View {
    #[default]
    Servers,
    Scripts,
    Docker,
}

pub struct Job {
    rx: Receiver<Result<Vec<String>, String>>,
    what: String,
}

pub struct EditTarget {
    pub idx: Option<usize>,
    pub t: Target,
    pub password: String,
    pub excludes: String,
    test: Option<Receiver<Result<String, String>>>,
    pub test_result: Option<Result<String, String>>,
}

#[derive(Default)]
pub struct DeployState {
    pub view: View,
    pub jobs: Vec<Job>,
    pub log: Vec<(String, bool)>,
    /// FTP-wachtwoorden per servernaam, alleen in het geheugen
    passwords: HashMap<String, String>,
    pub edit: Option<EditTarget>,
    /// wachtwoord vragen: (server, invoer, wat daarna)
    pub ask_pw: Option<(String, String, Vec<PathBuf>)>,
    pub scripts: Option<Vec<Script>>,
    pub containers: Option<Result<Vec<Container>, String>>,
    docker_rx: Option<Receiver<Result<Vec<Container>, String>>>,
    docker_at: Option<Instant>,
    /// net opgeslagen bestanden (voor automatisch uploaden)
    pub saved: Vec<PathBuf>,
}

impl SuosStorm {
    fn project_key(&self) -> String {
        self.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default()
    }

    /// De servers van het open project.
    pub(crate) fn targets(&self) -> Vec<Target> {
        self.persist.deploy.get(&self.project_key()).cloned().unwrap_or_default()
    }

    fn targets_mut(&mut self) -> &mut Vec<Target> {
        let k = self.project_key();
        self.persist.deploy.entry(k).or_default()
    }

    fn deploy_log(&mut self, s: impl Into<String>, err: bool) {
        self.deploy.log.push((s.into(), err));
        let n = self.deploy.log.len();
        if n > 500 {
            self.deploy.log.drain(..n - 500);
        }
    }

    /// Uploadt bestanden/mappen naar een server (op de achtergrond).
    pub(crate) fn deploy_upload(&mut self, ctx: &egui::Context, target: &str, paths: Vec<PathBuf>) {
        let Some(root) = self.root.clone() else { return };
        let Some(t) = self.targets().into_iter().find(|t| t.name == target) else { return };
        let pw = if t.protocol.needs_password() {
            match self.deploy.passwords.get(&t.name) {
                Some(p) => p.clone(),
                None => {
                    self.deploy.ask_pw = Some((t.name.clone(), String::new(), paths));
                    return;
                }
            }
        } else {
            String::new()
        };
        let what = if paths.len() == 1 {
            paths[0].strip_prefix(&root).unwrap_or(&paths[0]).display().to_string()
        } else {
            format!("{} items", paths.len())
        };
        let what = format!("{what} → {}", t.name);
        self.deploy_log(format!("Uploaden: {what}…"), false);
        let rx = bg(ctx, move || {
            let mut pairs = Vec::new();
            for p in &paths {
                for f in deploy::collect_files(&t, &root, p) {
                    if let Some(r) = t.remote_path(&root, &f) {
                        pairs.push((f, r));
                    }
                }
            }
            if pairs.is_empty() {
                return Err("Niets te uploaden (buiten de gekoppelde map of uitgesloten).".into());
            }
            deploy::upload(&t, &pw, &pairs)
        });
        self.deploy.jobs.push(Job { rx, what });
    }

    /// Haalt het bestand van de server en zet het in de plaats van het lokale bestand.
    pub(crate) fn deploy_download(&mut self, ctx: &egui::Context, target: &str, path: PathBuf) {
        let Some(root) = self.root.clone() else { return };
        let Some(t) = self.targets().into_iter().find(|t| t.name == target) else { return };
        let Some(remote) = t.remote_path(&root, &path) else {
            self.set_status("Dit bestand valt buiten de gekoppelde map van de server", true);
            return;
        };
        let Some(pw) = (if t.protocol.needs_password() { self.deploy.passwords.get(&t.name).cloned() } else { Some(String::new()) }) else {
            self.set_status("Upload eerst iets naar deze server (dan vraagt SuosStorm het wachtwoord)", true);
            return;
        };
        let what = format!("{} ← {}", path.strip_prefix(&root).unwrap_or(&path).display(), t.name);
        self.deploy_log(format!("Downloaden: {what}…"), false);
        let rx = bg(ctx, move || deploy::download(&t, &pw, &remote, &path).map(|_| vec![remote]));
        self.deploy.jobs.push(Job { rx, what: format!("download {what}") });
    }

    /// Na opslaan: uploaden naar servers met "automatisch bij opslaan".
    fn deploy_on_save(&mut self, ctx: &egui::Context, path: &Path) {
        let Some(root) = self.root.clone() else { return };
        for t in self.targets() {
            if t.on_save && t.remote_path(&root, path).is_some() {
                self.deploy_upload(ctx, &t.name, vec![path.to_path_buf()]);
            }
        }
    }

    pub(crate) fn poll_deploy(&mut self, ctx: &egui::Context) {
        for p in std::mem::take(&mut self.deploy.saved) {
            self.deploy_on_save(ctx, &p);
        }
        let mut done = Vec::new();
        self.deploy.jobs.retain(|j| match j.rx.try_recv() {
            Ok(r) => {
                done.push((j.what.clone(), r));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (what, r) in done {
            match r {
                Ok(files) => {
                    let download = what.starts_with("download ");
                    let msg = if download { format!("Gedownload: {}", what.trim_start_matches("download ")) } else { format!("Geüpload ({}): {what}", files.len()) };
                    self.set_status(msg.clone(), false);
                    self.deploy_log(msg, false);
                    if download {
                        // open tabbladen opnieuw inlezen
                        let idxs: Vec<usize> = (0..self.tabs.len()).filter(|&i| !self.tabs[i].dirty).collect();
                        for i in idxs {
                            self.reload_tab(i);
                        }
                    }
                }
                Err(e) => {
                    if e.contains("530") || e.contains("Login") || e.contains("denied") {
                        // verkeerd wachtwoord: de volgende keer opnieuw vragen
                        if let Some(name) = what.rsplit("→ ").next() {
                            self.deploy.passwords.remove(name.trim());
                        }
                    }
                    let msg = format!("Mislukt: {what}: {e}");
                    self.set_status(msg.clone(), true);
                    self.deploy_log(msg, true);
                }
            }
        }
        if let Some(e) = &mut self.deploy.edit {
            if let Some(rx) = &e.test {
                if let Ok(r) = rx.try_recv() {
                    e.test_result = Some(r);
                    e.test = None;
                }
            }
        }
        if let Some(rx) = &self.deploy.docker_rx {
            if let Ok(r) = rx.try_recv() {
                self.deploy.containers = Some(r);
                self.deploy.docker_rx = None;
            }
        }
        // Docker-overzicht elke 5 s bijwerken zolang het zichtbaar is
        if self.persist.show_bottom && self.bottom == Bottom::Deploy && self.deploy.view == View::Docker {
            let due = self.deploy.docker_at.map(|t| t.elapsed() > Duration::from_secs(5)).unwrap_or(true);
            if due && self.deploy.docker_rx.is_none() {
                self.deploy.docker_at = Some(Instant::now());
                self.deploy.docker_rx = Some(bg(ctx, deploy::docker_ps));
            }
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }

    /// Menu-items voor de projectboom (bestand of map).
    pub(crate) fn deploy_tree_menu(targets: &[Target], ui: &mut egui::Ui, path: &Path, is_dir: bool, acts: &mut Vec<TreeAct>) {
        if targets.is_empty() {
            return;
        }
        ui.separator();
        for t in targets {
            if ui.button(format!("Uploaden naar {}", t.name)).clicked() {
                acts.push(TreeAct::Upload(t.name.clone(), path.to_path_buf()));
                ui.close_menu();
            }
        }
        if !is_dir {
            for t in targets {
                if ui.button(format!("Downloaden van {}", t.name)).clicked() {
                    acts.push(TreeAct::Download(t.name.clone(), path.to_path_buf()));
                    ui.close_menu();
                }
            }
        }
    }

    /// Het actieve bestand uploaden naar de eerste server (of de enige).
    pub(crate) fn upload_current(&mut self, ctx: &egui::Context) {
        let Some(path) = self.tabs.get(self.active).and_then(|t| t.path.clone()) else { return };
        let ts = self.targets();
        let Some(root) = self.root.clone() else { return };
        let Some(t) = ts.iter().find(|t| t.remote_path(&root, &path).is_some()) else {
            self.set_status("Geen server voor dit bestand. Voeg er een toe in het paneel Deployment.", true);
            self.persist.show_bottom = true;
            self.bottom = Bottom::Deploy;
            return;
        };
        if self.tabs[self.active].dirty {
            self.save_tab(self.active, false);
            if t.on_save {
                return; // is al geüpload door het opslaan
            }
        }
        let name = t.name.clone();
        self.deploy_upload(ctx, &name, vec![path]);
    }

    // ─────────── paneel ───────────

    pub(crate) fn deploy_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.deploy.view, View::Servers, "Servers");
            if ui.selectable_value(&mut self.deploy.view, View::Scripts, "Scripts").clicked() {
                self.deploy.scripts = None;
            }
            if ui.selectable_value(&mut self.deploy.view, View::Docker, "Docker").clicked() {
                self.deploy.docker_at = None;
            }
            if !self.deploy.jobs.is_empty() {
                ui.spinner();
                ui.label(RichText::new(format!("{} bezig", self.deploy.jobs.len())).small().color(th().text_dim));
            }
        });
        ui.separator();
        if self.root.is_none() {
            ui.label(RichText::new("Open eerst een projectmap.").color(th().text_dim));
            return;
        }
        match self.deploy.view {
            View::Servers => self.deploy_servers_ui(ui, &ctx),
            View::Scripts => self.deploy_scripts_ui(ui, &ctx),
            View::Docker => self.deploy_docker_ui(ui, &ctx),
        }
    }

    fn deploy_servers_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let targets = self.targets();
        let mut upload_all: Option<String> = None;
        let mut edit: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut toggle: Option<usize> = None;
        let avail = ui.available_size();
        ui.horizontal_top(|ui| {
            let w = (avail.x * 0.45).clamp(260.0, 560.0);
            ui.allocate_ui_with_layout(vec2(w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_min_size(vec2(w, avail.y));
                if ui.button("+ Server").clicked() {
                    let mut t = Target::default();
                    let mut n = 1;
                    while targets.iter().any(|x| x.name == t.name) {
                        n += 1;
                        t.name = format!("Server {n}");
                    }
                    self.deploy.edit = Some(EditTarget { idx: None, excludes: t.excludes.join("\n"), t, password: String::new(), test: None, test_result: None });
                }
                if targets.is_empty() {
                    ui.label(RichText::new("Nog geen servers. Upload via SFTP (met je SSH-sleutel), FTP/FTPS of naar een (gedeelde) map.").color(th().text_dim));
                }
                egui::ScrollArea::vertical().id_source("deploy_targets").auto_shrink([false, false]).show(ui, |ui| {
                    for (i, t) in targets.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&t.name).strong());
                            ui.label(RichText::new(t.protocol.name()).small().color(th().text_dim));
                        });
                        ui.label(RichText::new(t.summary()).small().color(th().text_dim));
                        ui.horizontal(|ui| {
                            if ui.small_button("⬆ Project uploaden").clicked() {
                                upload_all = Some(t.name.clone());
                            }
                            let mut on = t.on_save;
                            if ui.checkbox(&mut on, "Bij opslaan").on_hover_text("Elk opgeslagen bestand automatisch uploaden").changed() {
                                toggle = Some(i);
                            }
                            if ui.small_button("Bewerken…").clicked() {
                                edit = Some(i);
                            }
                            if ui.small_button("🗑").on_hover_text("Verwijderen").clicked() {
                                remove = Some(i);
                            }
                        });
                        ui.separator();
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Logboek").strong());
                    if ui.small_button("Wissen").clicked() {
                        self.deploy.log.clear();
                    }
                });
                egui::ScrollArea::vertical().id_source("deploy_log").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for (l, err) in &self.deploy.log {
                        ui.label(RichText::new(l).monospace().color(if *err { th().err } else { th().text }));
                    }
                });
            });
        });
        if let Some(n) = upload_all {
            if let Some(r) = self.root.clone() {
                self.deploy_upload(ctx, &n, vec![r]);
            }
        }
        if let Some(i) = toggle {
            if let Some(t) = self.targets_mut().get_mut(i) {
                t.on_save = !t.on_save;
            }
        }
        if let Some(i) = edit {
            if let Some(t) = targets.get(i).cloned() {
                let password = self.deploy.passwords.get(&t.name).cloned().unwrap_or_default();
                self.deploy.edit = Some(EditTarget { idx: Some(i), excludes: t.excludes.join("\n"), t, password, test: None, test_result: None });
            }
        }
        if let Some(i) = remove {
            let v = self.targets_mut();
            if i < v.len() {
                v.remove(i);
            }
        }
    }

    fn deploy_scripts_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.deploy.scripts.is_none() {
            self.deploy.scripts = Some(self.root.as_deref().map(deploy::scripts).unwrap_or_default());
        }
        let scripts = self.deploy.scripts.clone().unwrap_or_default();
        let mut run: Option<String> = None;
        let root = self.root.clone().unwrap_or_default();
        ui.horizontal(|ui| {
            if ui.small_button("⟳ Vernieuwen").clicked() {
                self.deploy.scripts = None;
            }
            if root.join("package.json").exists() {
                let tool = deploy::js_tool(&root);
                if ui.small_button(format!("{tool} install")).clicked() {
                    run = Some(format!("{tool} install"));
                }
            }
            if root.join("composer.json").exists() {
                if ui.small_button("composer install").clicked() {
                    run = Some("composer install".into());
                }
                if ui.small_button("composer update").clicked() {
                    run = Some("composer update".into());
                }
            }
        });
        if scripts.is_empty() {
            ui.label(RichText::new("Geen scripts gevonden in package.json of composer.json.").color(th().text_dim));
        }
        egui::ScrollArea::vertical().id_source("deploy_scripts").auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("scripts_grid").num_columns(3).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                for s in &scripts {
                    if ui.button(RichText::new("▶").color(th().ok)).on_hover_text(s.command()).clicked() {
                        run = Some(s.command());
                    }
                    ui.label(RichText::new(&s.name).strong());
                    ui.label(RichText::new(format!("{}  {}", s.tool, s.body)).monospace().small().color(th().text_dim));
                    ui.end_row();
                }
            });
        });
        if let Some(cmd) = run {
            self.term.cwd = root;
            self.persist.show_bottom = true;
            self.bottom = Bottom::Terminal;
            self.term_run(cmd, ctx);
        }
    }

    fn deploy_docker_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let root = self.root.clone().unwrap_or_default();
        let mut run: Option<String> = None;
        ui.horizontal(|ui| {
            if ui.small_button("⟳ Vernieuwen").clicked() {
                self.deploy.docker_at = None;
            }
            if let Some(f) = deploy::compose_file(&root) {
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(name).small().color(th().text_dim));
                if ui.small_button("compose up -d").clicked() {
                    run = Some("docker compose up -d".into());
                }
                if ui.small_button("compose down").clicked() {
                    run = Some("docker compose down".into());
                }
                if ui.small_button("compose build").clicked() {
                    run = Some("docker compose build".into());
                }
                if ui.small_button("compose logs").clicked() {
                    run = Some("docker compose logs --tail 200".into());
                }
            }
        });
        match &self.deploy.containers {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(th().err));
            }
            Some(Ok(cs)) if cs.is_empty() => {
                ui.label(RichText::new("Geen containers.").color(th().text_dim));
            }
            Some(Ok(cs)) => {
                egui::ScrollArea::vertical().id_source("deploy_docker").auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("docker_grid").num_columns(5).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                        for c in cs {
                            let (dot, col) = if c.running() { ("●", th().ok) } else { ("○", th().text_dim) };
                            ui.label(RichText::new(dot).color(col));
                            let title = if c.project.is_empty() { c.name.clone() } else { format!("{} / {}", c.project, c.service) };
                            ui.label(RichText::new(title).strong()).on_hover_text(&c.name);
                            ui.label(RichText::new(&c.image).small().color(th().text_dim));
                            ui.label(RichText::new(if c.ports.is_empty() { c.status.clone() } else { format!("{} · {}", c.status, c.ports) }).small().color(th().text_dim));
                            ui.horizontal(|ui| {
                                if c.running() {
                                    if ui.small_button("Stop").clicked() {
                                        run = Some(format!("docker stop {}", c.name));
                                    }
                                    if ui.small_button("Herstart").clicked() {
                                        run = Some(format!("docker restart {}", c.name));
                                    }
                                    if ui.small_button("Logs").clicked() {
                                        run = Some(format!("docker logs --tail 200 {}", c.name));
                                    }
                                    if ui.small_button("Opdracht…").on_hover_text("Een opdracht in de container uitvoeren (typ hem in de terminal)").clicked() {
                                        self.term.input = format!("docker exec {} ", c.name);
                                        self.term.focus = true;
                                        self.persist.show_bottom = true;
                                        self.bottom = Bottom::Terminal;
                                    }
                                } else if ui.small_button("Start").clicked() {
                                    run = Some(format!("docker start {}", c.name));
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
            }
        }
        if let Some(cmd) = run {
            self.term.cwd = root;
            self.persist.show_bottom = true;
            self.bottom = Bottom::Terminal;
            self.term_run(cmd, ctx);
            self.deploy.docker_at = Some(Instant::now() - Duration::from_secs(3));
        }
    }

    // ─────────── vensters ───────────

    pub(crate) fn deploy_windows_ui(&mut self, ctx: &egui::Context) {
        self.deploy_password_ui(ctx);
        let Some(e) = &mut self.deploy.edit else { return };
        let mut open = true;
        let mut save = false;
        let mut test = false;
        let mut pick = false;
        egui::Window::new(if e.idx.is_some() { "Server bewerken" } else { "Nieuwe server" })
            .id(Id::new("deploy_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                egui::Grid::new("deploy_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Naam");
                    ui.add(egui::TextEdit::singleline(&mut e.t.name).desired_width(280.0));
                    ui.end_row();
                    ui.label("Soort");
                    let before = e.t.protocol;
                    egui::ComboBox::from_id_source("deploy_proto").selected_text(e.t.protocol.name()).show_ui(ui, |ui| {
                        for p in Protocol::ALL {
                            ui.selectable_value(&mut e.t.protocol, p, p.name());
                        }
                    });
                    if before != e.t.protocol && e.t.port == before.default_port() {
                        e.t.port = e.t.protocol.default_port();
                    }
                    ui.end_row();
                    if e.t.protocol != Protocol::Local {
                        ui.label("Host");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut e.t.host).desired_width(180.0).hint_text("server.example.nl"));
                            ui.label("Poort");
                            ui.add(egui::DragValue::new(&mut e.t.port).range(1..=65535));
                        });
                        ui.end_row();
                        ui.label("Gebruiker");
                        ui.add(egui::TextEdit::singleline(&mut e.t.user).desired_width(280.0));
                        ui.end_row();
                        if e.t.protocol.needs_password() {
                            ui.label("Wachtwoord");
                            ui.add(egui::TextEdit::singleline(&mut e.password).password(true).desired_width(280.0))
                                .on_hover_text("Wordt niet opgeslagen; alleen bewaard zolang SuosStorm open is.");
                            ui.end_row();
                        } else {
                            ui.label("");
                            ui.label(RichText::new("Inloggen met je SSH-sleutel of ssh-agent (zoals `ssh gebruiker@host`).").small().color(th().text_dim));
                            ui.end_row();
                        }
                    }
                    ui.label(if e.t.protocol == Protocol::Local { "Doelmap" } else { "Map op de server" });
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut e.t.remote_root).desired_width(240.0));
                        if e.t.protocol == Protocol::Local && ui.button("…").clicked() {
                            pick = true;
                        }
                    });
                    ui.end_row();
                    ui.label("Map in het project");
                    ui.add(egui::TextEdit::singleline(&mut e.t.local_root).desired_width(280.0).hint_text("(hele project)"));
                    ui.end_row();
                    ui.label("Uitsluiten");
                    ui.add(egui::TextEdit::multiline(&mut e.excludes).desired_rows(3).desired_width(280.0)).on_hover_text("Eén patroon per regel, bijv. *.log of storage/logs");
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut e.t.on_save, "Automatisch uploaden bij opslaan");
                    ui.end_row();
                });
                match &e.test_result {
                    Some(Ok(v)) => {
                        ui.label(RichText::new(format!("✔ {v}")).color(th().ok));
                    }
                    Some(Err(err)) => {
                        ui.label(RichText::new(format!("✖ {err}")).color(th().err));
                    }
                    None if e.test.is_some() => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Verbinden…");
                        });
                    }
                    None => {}
                }
                ui.horizontal(|ui| {
                    if ui.button("Verbinding testen").clicked() {
                        test = true;
                    }
                    if ui.add_enabled(!e.t.name.trim().is_empty(), egui::Button::new(RichText::new("Opslaan").strong())).clicked() {
                        save = true;
                    }
                });
            });
        if pick {
            if let Some(p) = self.file_dialog().and_then(|d| d.pick_folder()) {
                if let Some(e) = &mut self.deploy.edit {
                    e.t.remote_root = p.display().to_string();
                }
            }
        }
        let Some(e) = &mut self.deploy.edit else { return };
        e.t.excludes = e.excludes.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if test {
            let (t, pw) = (e.t.clone(), e.password.clone());
            e.test_result = None;
            e.test = Some(bg(ctx, move || deploy::test(&t, &pw)));
        }
        if save {
            let mut t = e.t.clone();
            t.name = t.name.trim().to_string();
            let idx = e.idx;
            let pw = e.password.clone();
            let ts = self.targets();
            if ts.iter().enumerate().any(|(i, x)| x.name == t.name && Some(i) != idx) {
                if let Some(e) = &mut self.deploy.edit {
                    e.test_result = Some(Err(format!("Er is al een server met de naam ‘{}’", t.name)));
                }
                return;
            }
            if t.protocol.needs_password() && !pw.is_empty() {
                self.deploy.passwords.insert(t.name.clone(), pw);
            }
            let v = self.targets_mut();
            match idx {
                Some(i) if i < v.len() => v[i] = t,
                _ => v.push(t),
            }
            self.deploy.edit = None;
            return;
        }
        if !open {
            self.deploy.edit = None;
        }
    }

    fn deploy_password_ui(&mut self, ctx: &egui::Context) {
        let Some((name, pw, _)) = &mut self.deploy.ask_pw else { return };
        let mut open = true;
        let mut go = false;
        egui::Window::new(format!("Wachtwoord voor {name}"))
            .id(Id::new("deploy_pw"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(pw).password(true).desired_width(260.0));
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = true;
                }
                ui.label(RichText::new("Wordt niet opgeslagen; alleen bewaard zolang SuosStorm open is.").small().color(th().text_dim));
                if ui.button("Uploaden").clicked() {
                    go = true;
                }
            });
        if go {
            let (name, pw, paths) = self.deploy.ask_pw.take().unwrap();
            self.deploy.passwords.insert(name.clone(), pw);
            self.deploy_upload(ctx, &name, paths);
        } else if !open {
            self.deploy.ask_pw = None;
        }
    }
}
