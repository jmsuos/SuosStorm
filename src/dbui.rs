//! Databasevenster, zoals in PhpStorm: verbindingen met hun tabellen en kolommen,
//! SQL uitvoeren vanuit een .sql-bestand (Ctrl+Enter) en het resultaat als tabel.
//! UI-deel van `SuosStorm`; de verbindingen zelf zitten in `db.rs`.

use super::*;
use crate::db::{self, ConnCfg, Driver, Req, Resp};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

/// Zoveel rijen haalt een opdracht hooguit op.
pub const ROW_LIMIT: usize = 1000;

#[derive(Default, PartialEq)]
pub enum LiveState {
    #[default]
    Off,
    Connecting,
    Connected(String),
    Failed(String),
}

/// Een (mogelijk open) verbinding in deze sessie.
#[derive(Default)]
pub struct Live {
    session: Option<db::Session>,
    pub state: LiveState,
    pub tables: Option<Result<Vec<db::TableInfo>, String>>,
    pub columns: HashMap<String, Result<Vec<db::ColumnInfo>, String>>,
    pub expanded: bool,
    pub open_tables: HashSet<String>,
    /// alleen in het geheugen
    password: Option<String>,
    busy: bool,
    queue: VecDeque<String>,
}

pub struct EditConn {
    /// index in `persist.db_conns`, of None voor een nieuwe
    pub idx: Option<usize>,
    pub cfg: ConnCfg,
    pub password: String,
    test: Option<db::Session>,
    pub test_result: Option<Result<String, String>>,
}

#[derive(Default)]
pub struct DbState {
    pub live: HashMap<String, Live>,
    pub result: Option<Result<db::QueryResult, String>>,
    /// verbinding van het laatste resultaat
    pub result_conn: String,
    /// geselecteerde cel (rij, kolom)
    pub cell: Option<(usize, usize)>,
    pub edit: Option<EditConn>,
    /// wachtwoord vragen: (verbinding, invoer)
    pub ask_pw: Option<(String, String)>,
    /// drivers die nu gedownload worden
    pub downloads: HashMap<Driver, Download>,
    /// laatste downloadfout per driver
    pub dl_error: HashMap<Driver, String>,
}

/// Een driver die gedownload wordt (op een eigen draad).
pub struct Download {
    rx: std::sync::mpsc::Receiver<Result<PathBuf, String>>,
    /// (gedaan, totaal) in bytes
    progress: Arc<(AtomicU64, AtomicU64)>,
    ctx: egui::Context,
}

/// Wat het driverregeltje toont.
#[derive(Clone)]
enum DriverRow {
    Ready,
    Missing(Option<String>),
    Busy(u64, u64),
}

fn mb(b: u64) -> String {
    format!("{:.1}", b as f64 / 1_048_576.0).replace('.', ",")
}

/// Regel met de status van de driver en de knop "Driver downloaden"; `true` als erop geklikt is.
fn driver_row_ui(ui: &mut egui::Ui, d: Driver, row: DriverRow) -> bool {
    let mut clicked = false;
    match row {
        DriverRow::Ready => {}
        DriverRow::Busy(done, total) => {
            ui.horizontal(|ui| {
                ui.spinner();
                let size = if total > 0 { format!(" {} / {} MB", mb(done), mb(total)) } else { String::new() };
                ui.label(RichText::new(format!("Driver voor {} downloaden…{size}", d.name())).color(th().text_dim));
            });
        }
        DriverRow::Missing(err) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("⚠ {}", db::missing_text(d))).color(th().warn));
                clicked = ui
                    .button("⬇ Driver downloaden")
                    .on_hover_text("Eenmalig downloaden van GitHub (gecontroleerd zoals een update); daarna direct te gebruiken, zonder herstart.")
                    .clicked();
            });
            if let Some(e) = err {
                ui.label(RichText::new(format!("✖ {e}")).small().color(th().err));
            }
        }
    }
    clicked
}

fn is_sql_tab(t: &Tab) -> bool {
    t.lang == Lang::Sql
}

#[cfg(all(test, feature = "database"))]
impl Live {
    /// bezig met een opdracht of nog opdrachten in de rij
    pub fn busy_or_queued(&self) -> bool {
        self.busy || !self.queue.is_empty()
    }
}

impl SuosStorm {
    fn driver_row(&self, d: Driver) -> DriverRow {
        if let Some(dl) = self.db.downloads.get(&d) {
            return DriverRow::Busy(dl.progress.0.load(Ordering::Relaxed), dl.progress.1.load(Ordering::Relaxed));
        }
        if db::driver_missing(d) {
            return DriverRow::Missing(self.db.dl_error.get(&d).cloned());
        }
        DriverRow::Ready
    }

    /// Downloadt de driver op de achtergrond; verbindingen die hem gebruiken worden eerst verbroken.
    pub(crate) fn db_download_driver(&mut self, ctx: &egui::Context, d: Driver) {
        if self.db.downloads.contains_key(&d) {
            return;
        }
        let Some(dir) = db::drivers_dir().cloned() else {
            self.db.dl_error.insert(d, "Geen map voor drivers gevonden.".into());
            return;
        };
        let users: Vec<String> = self.persist.db_conns.iter().filter(|c| c.driver == d).map(|c| c.name.clone()).collect();
        for n in users {
            self.db_disconnect(&n);
        }
        self.db.dl_error.remove(&d);
        let progress = Arc::new((AtomicU64::new(0), AtomicU64::new(0)));
        let (tx, rx) = std::sync::mpsc::channel();
        let (p, rp) = (progress.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = drivers::install(d, &dir, VERSION, &|done, total| {
                p.0.store(done, Ordering::Relaxed);
                p.1.store(total, Ordering::Relaxed);
                rp.request_repaint();
            });
            let _ = tx.send(r);
            rp.request_repaint();
        });
        self.db.downloads.insert(d, Download { rx, progress, ctx: ctx.clone() });
    }

    /// Afgeronde downloads verwerken; daarna opnieuw verbinden waar dat mislukt was.
    fn poll_downloads(&mut self) {
        let done: Vec<(Driver, Result<PathBuf, String>, egui::Context)> = self
            .db
            .downloads
            .iter()
            .filter_map(|(d, dl)| dl.rx.try_recv().ok().map(|r| (*d, r, dl.ctx.clone())))
            .collect();
        for (d, r, ctx) in done {
            self.db.downloads.remove(&d);
            match r {
                Ok(_) => {
                    let retry: Vec<String> = self
                        .persist
                        .db_conns
                        .iter()
                        .filter(|c| c.driver == d && matches!(self.db.live.get(&c.name).map(|l| &l.state), Some(LiveState::Failed(_))))
                        .map(|c| c.name.clone())
                        .collect();
                    for n in retry {
                        if let Some(l) = self.db.live.get_mut(&n) {
                            l.state = LiveState::Off;
                        }
                        self.db_connect(&ctx, &n);
                    }
                    self.set_status(format!("Driver voor {} geïnstalleerd", d.name()), false);
                }
                Err(e) => {
                    self.db.dl_error.insert(d, e);
                }
            }
        }
    }

    fn db_cfg(&self, name: &str) -> Option<ConnCfg> {
        self.persist.db_conns.iter().find(|c| c.name == name).cloned()
    }

    /// De verbinding voor .sql-bestanden: de gekozen, anders de eerste.
    pub(crate) fn db_active_conn(&self) -> Option<String> {
        let a = self.persist.db_active.clone().filter(|n| self.persist.db_conns.iter().any(|c| &c.name == n));
        a.or_else(|| self.persist.db_conns.first().map(|c| c.name.clone()))
    }

    /// Maakt verbinding (vraagt eerst het wachtwoord als dat nodig is).
    pub(crate) fn db_connect(&mut self, ctx: &egui::Context, name: &str) {
        let Some(cfg) = self.db_cfg(name) else { return };
        let live = self.db.live.entry(name.to_string()).or_default();
        if matches!(live.state, LiveState::Connecting | LiveState::Connected(_)) {
            return;
        }
        if db::driver_missing(cfg.driver) {
            // eerst de driver downloaden (knop in de lijst)
            live.state = LiveState::Failed(db::missing_text(cfg.driver));
            live.queue.clear();
            live.expanded = true;
            return;
        }
        let pw = match (&live.password, cfg.needs_password()) {
            (Some(p), _) => p.clone(),
            (None, false) => String::new(),
            (None, true) => {
                self.db.ask_pw = Some((name.to_string(), String::new()));
                return;
            }
        };
        let rp = ctx.clone();
        live.session = Some(db::connect(&cfg, &pw, Arc::new(move || rp.request_repaint())));
        live.state = LiveState::Connecting;
        live.expanded = true;
    }

    pub(crate) fn db_disconnect(&mut self, name: &str) {
        if let Some(l) = self.db.live.get_mut(name) {
            l.session = None;
            l.state = LiveState::Off;
            l.tables = None;
            l.columns.clear();
            l.busy = false;
            l.queue.clear();
        }
    }

    /// Zet opdrachten in de rij van een verbinding en maakt zo nodig verbinding.
    pub(crate) fn db_run(&mut self, ctx: &egui::Context, name: &str, stmts: Vec<String>) {
        if stmts.is_empty() {
            return;
        }
        self.persist.show_bottom = true;
        self.bottom = Bottom::Database;
        let live = self.db.live.entry(name.to_string()).or_default();
        live.queue.extend(stmts);
        self.db.result_conn = name.to_string();
        if matches!(live.state, LiveState::Connected(_)) {
            self.db_pump(name);
        } else {
            self.db_connect(ctx, name);
        }
    }

    /// Stuurt de volgende opdracht als de verbinding vrij is.
    fn db_pump(&mut self, name: &str) {
        let Some(l) = self.db.live.get_mut(name) else { return };
        if l.busy || !matches!(l.state, LiveState::Connected(_)) {
            return;
        }
        if let Some(sql) = l.queue.pop_front() {
            if let Some(s) = &l.session {
                l.busy = s.send(Req::Query(sql, ROW_LIMIT));
            }
        }
    }

    /// Verwerkt antwoorden van alle verbindingen (elk frame).
    pub(crate) fn poll_db(&mut self) {
        self.poll_downloads();
        let names: Vec<String> = self.db.live.keys().cloned().collect();
        for name in names {
            loop {
                let Some(l) = self.db.live.get_mut(&name) else { break };
                let Some(s) = &l.session else { break };
                let Ok(r) = s.rx.try_recv() else { break };
                match r {
                    Resp::Connected(v) => {
                        l.state = LiveState::Connected(v);
                        if let Some(s) = &l.session {
                            s.send(Req::Tables);
                        }
                        self.db_pump(&name);
                    }
                    Resp::Failed(e) => {
                        // fout wachtwoord? dan de volgende keer opnieuw vragen
                        if e.to_lowercase().contains("password") || e.contains("auth") || e.contains("Access denied") {
                            l.password = None;
                        }
                        l.state = LiveState::Failed(e.clone());
                        l.session = None;
                        let had_queue = !l.queue.is_empty();
                        l.queue.clear();
                        if had_queue {
                            self.db.result = Some(Err(format!("Verbinding met {name} mislukt: {e}")));
                        }
                    }
                    Resp::Result(r) => {
                        l.busy = false;
                        let failed = r.is_err();
                        if failed {
                            l.queue.clear();
                        }
                        // na een wijziging aan de structuur de tabellen opnieuw ophalen
                        if let Ok(q) = &r {
                            let up = q.sql.trim_start().to_ascii_uppercase();
                            if ["CREATE", "DROP", "ALTER", "RENAME"].iter().any(|k| up.starts_with(k)) {
                                l.columns.clear();
                                if let Some(s) = &l.session {
                                    s.send(Req::Tables);
                                }
                            }
                        }
                        self.db.result = Some(r);
                        self.db.result_conn = name.clone();
                        self.db.cell = None;
                        self.db_pump(&name);
                    }
                    Resp::Tables(t) => l.tables = Some(t),
                    Resp::Columns(t, c) => {
                        l.columns.insert(t, c);
                    }
                }
            }
        }
        // test in het verbindingsvenster
        if let Some(e) = &mut self.db.edit {
            if let Some(s) = &e.test {
                if let Ok(r) = s.rx.try_recv() {
                    e.test_result = Some(match r {
                        Resp::Connected(v) => Ok(v),
                        Resp::Failed(err) => Err(err),
                        _ => Err("Onverwacht antwoord".into()),
                    });
                    e.test = None;
                }
            }
        }
    }

    /// Ctrl+Enter in een .sql-bestand: de selectie, of de opdracht onder de cursor.
    pub(crate) fn run_sql(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if !is_sql_tab(t) {
            self.set_status("SQL uitvoeren kan in een .sql-bestand", true);
            return;
        }
        let Some(conn) = self.db_active_conn() else {
            self.set_status("Maak eerst een databaseverbinding", false);
            self.db_new_conn(Driver::MySql);
            return;
        };
        let (a, c) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        let (lo, hi) = (a.min(c), a.max(c));
        let text = &t.text;
        let stmts: Vec<String> = if lo != hi {
            let (b0, b1) = (edit::byte_at(text, lo), edit::byte_at(text, hi));
            let sel = &text[b0..b1];
            db::split_statements(sel).into_iter().map(|(s, e)| sel[s..e].to_string()).collect()
        } else {
            let b = edit::byte_at(text, c);
            db::statement_at(text, b).map(|(s, e)| vec![text[s..e].to_string()]).unwrap_or_default()
        };
        if stmts.is_empty() {
            self.set_status("Geen SQL op deze plek", false);
            return;
        }
        self.db_run(ctx, &conn, stmts);
    }

    pub(crate) fn db_new_conn(&mut self, driver: Driver) {
        let mut cfg = ConnCfg::new(driver);
        let mut n = 1;
        loop {
            let name = if n == 1 { driver.name().split(' ').next().unwrap_or("db").to_string() } else { format!("{} {n}", driver.name().split(' ').next().unwrap_or("db")) };
            if !self.persist.db_conns.iter().any(|c| c.name == name) {
                cfg.name = name;
                break;
            }
            n += 1;
        }
        self.db.edit = Some(EditConn { idx: None, cfg, password: String::new(), test: None, test_result: None });
    }

    /// Tabel- en kolomnamen van de actieve verbinding (voor aanvullen in .sql).
    pub(crate) fn db_words(&self) -> Vec<(String, &'static str)> {
        let Some(name) = self.db_active_conn() else { return Vec::new() };
        let Some(l) = self.db.live.get(&name) else { return Vec::new() };
        let mut v = Vec::new();
        if let Some(Ok(ts)) = &l.tables {
            for t in ts {
                v.push((t.name.clone(), "tabel"));
            }
        }
        for cols in l.columns.values().flatten() {
            for c in cols {
                v.push((c.name.clone(), "kolom"));
            }
        }
        v
    }

    // ─────────── balk boven een .sql-bestand ───────────

    pub(crate) fn sql_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut run = false;
        let mut new = false;
        let mut pick: Option<String> = None;
        let active = self.db_active_conn();
        egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(RichText::new("▶ Uitvoeren").color(th().ok)).on_hover_text("Ctrl+Enter: selectie of opdracht onder de cursor").clicked() {
                    run = true;
                }
                ui.label(RichText::new("Verbinding:").color(th().text_dim));
                let label = active.clone().unwrap_or_else(|| "(geen)".into());
                egui::ComboBox::from_id_source("sql_conn").selected_text(label).show_ui(ui, |ui| {
                    for c in &self.persist.db_conns {
                        if ui.selectable_label(active.as_deref() == Some(c.name.as_str()), format!("{}  ({})", c.name, c.driver.name())).clicked() {
                            pick = Some(c.name.clone());
                        }
                    }
                    ui.separator();
                    if ui.button("Nieuwe verbinding…").clicked() {
                        new = true;
                    }
                });
                if let Some(n) = &active {
                    let st = self.db.live.get(n).map(|l| &l.state);
                    let (txt, col) = match st {
                        Some(LiveState::Connected(_)) => ("● verbonden", th().ok),
                        Some(LiveState::Connecting) => ("● verbinden…", th().info),
                        Some(LiveState::Failed(_)) => ("● mislukt", th().err),
                        _ => ("○ niet verbonden", th().text_dim),
                    };
                    ui.label(RichText::new(txt).small().color(col));
                    if self.db.live.get(n).map(|l| l.busy).unwrap_or(false) {
                        ui.spinner();
                    }
                }
            });
        });
        if let Some(p) = pick {
            self.persist.db_active = Some(p);
        }
        if new {
            self.db_new_conn(Driver::MySql);
        }
        if run {
            self.run_sql(ctx);
        }
    }

    // ─────────── paneel ───────────

    pub(crate) fn database_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let avail = ui.available_size();
        let tree_w = (avail.x * 0.28).clamp(200.0, 380.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(tree_w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_min_size(vec2(tree_w, avail.y));
                self.db_tree_ui(ui, &ctx);
            });
            ui.separator();
            ui.allocate_ui_with_layout(vec2(ui.available_width(), avail.y), egui::Layout::top_down(Align::Min), |ui| {
                self.db_result_ui(ui);
            });
        });
    }

    fn db_tree_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.menu_button("+ Verbinding", |ui| {
                for d in Driver::ALL {
                    if ui.button(d.name()).clicked() {
                        self.db_new_conn(d);
                        ui.close_menu();
                    }
                }
            });
        });
        if self.persist.db_conns.is_empty() {
            ui.label(RichText::new("Nog geen verbindingen. Voeg er een toe voor MySQL/MariaDB, PostgreSQL of SQLite.").color(th().text_dim));
            return;
        }
        let mut connect: Option<String> = None;
        let mut disconnect: Option<String> = None;
        let mut edit: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut refresh: Option<String> = None;
        let mut browse: Option<(String, String)> = None;
        let mut want_cols: Option<(String, String)> = None;
        let mut set_active: Option<String> = None;
        let mut download: Option<Driver> = None;
        let rows: HashMap<Driver, DriverRow> = Driver::ALL.into_iter().map(|d| (d, self.driver_row(d))).collect();
        let active = self.db_active_conn();
        egui::ScrollArea::vertical().id_source("db_tree").auto_shrink([false, false]).show(ui, |ui| {
            for (i, c) in self.persist.db_conns.iter().enumerate() {
                let live = self.db.live.get(&c.name);
                let st = live.map(|l| &l.state).unwrap_or(&LiveState::Off);
                let dot = match st {
                    LiveState::Connected(_) => RichText::new("●").color(th().ok),
                    LiveState::Connecting => RichText::new("●").color(th().info),
                    LiveState::Failed(_) => RichText::new("●").color(th().err),
                    LiveState::Off => RichText::new("○").color(th().text_dim),
                };
                let expanded = live.map(|l| l.expanded).unwrap_or(false);
                ui.horizontal(|ui| {
                    let arrow = if expanded { "▾" } else { "▸" };
                    if ui.add(egui::Button::new(arrow).frame(false)).clicked() {
                        if expanded {
                            // lege tabelnaam: de verbinding inklappen (hieronder)
                            want_cols = Some((c.name.clone(), String::new()));
                        } else {
                            connect = Some(c.name.clone());
                        }
                    }
                    ui.label(dot);
                    let name = if active.as_deref() == Some(c.name.as_str()) { RichText::new(&c.name).strong() } else { RichText::new(&c.name) };
                    let r = ui.add(egui::Label::new(name).sense(egui::Sense::click())).on_hover_text(format!("{} — {}", c.driver.name(), c.summary()));
                    if r.double_clicked() {
                        connect = Some(c.name.clone());
                    }
                    r.context_menu(|ui| {
                        if matches!(st, LiveState::Connected(_) | LiveState::Connecting) {
                            if ui.button("Verbreken").clicked() {
                                disconnect = Some(c.name.clone());
                                ui.close_menu();
                            }
                            if ui.button("Vernieuwen").clicked() {
                                refresh = Some(c.name.clone());
                                ui.close_menu();
                            }
                        } else if ui.button("Verbinden").clicked() {
                            connect = Some(c.name.clone());
                            ui.close_menu();
                        }
                        if ui.button("Gebruiken voor .sql-bestanden").clicked() {
                            set_active = Some(c.name.clone());
                            ui.close_menu();
                        }
                        if ui.button("Bewerken…").clicked() {
                            edit = Some(i);
                            ui.close_menu();
                        }
                        if ui.button("Verwijderen").clicked() {
                            remove = Some(i);
                            ui.close_menu();
                        }
                    });
                    ui.label(RichText::new(c.driver.name()).small().color(th().text_dim));
                });
                let row = &rows[&c.driver];
                if !matches!(row, DriverRow::Ready) {
                    ui.horizontal(|ui| {
                        ui.add_space(18.0);
                        ui.vertical(|ui| {
                            if driver_row_ui(ui, c.driver, row.clone()) {
                                download = Some(c.driver);
                            }
                        });
                    });
                } else if let LiveState::Failed(e) = st {
                    ui.label(RichText::new(format!("    {e}")).small().color(th().err));
                }
                if !expanded {
                    continue;
                }
                let Some(l) = live else { continue };
                match &l.tables {
                    None if matches!(st, LiveState::Connected(_) | LiveState::Connecting) => {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.spinner();
                        });
                    }
                    None => {}
                    Some(Err(e)) => {
                        ui.label(RichText::new(format!("    {e}")).small().color(th().err));
                    }
                    Some(Ok(ts)) => {
                        if ts.is_empty() {
                            ui.label(RichText::new("    (geen tabellen)").small().color(th().text_dim));
                        }
                        for t in ts {
                            let open = l.open_tables.contains(&t.name);
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                if ui.add(egui::Button::new(if open { "▾" } else { "▸" }).frame(false)).clicked() {
                                    want_cols = Some((c.name.clone(), t.name.clone()));
                                }
                                let icon = if t.view { "👁" } else { "▦" };
                                let r = ui
                                    .add(egui::Label::new(RichText::new(format!("{icon} {}", t.name)).color(th().text)).sense(egui::Sense::click()))
                                    .on_hover_text("Dubbelklik: inhoud tonen");
                                if r.double_clicked() {
                                    browse = Some((c.name.clone(), t.name.clone()));
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Inhoud tonen").clicked() {
                                        browse = Some((c.name.clone(), t.name.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Naam kopiëren").clicked() {
                                        ui.ctx().copy_text(t.name.clone());
                                        ui.close_menu();
                                    }
                                });
                            });
                            if open {
                                match l.columns.get(&t.name) {
                                    None => {
                                        ui.horizontal(|ui| {
                                            ui.add_space(40.0);
                                            ui.spinner();
                                        });
                                    }
                                    Some(Err(e)) => {
                                        ui.label(RichText::new(format!("        {e}")).small().color(th().err));
                                    }
                                    Some(Ok(cols)) => {
                                        for col in cols {
                                            ui.horizontal(|ui| {
                                                ui.add_space(40.0);
                                                let key = if col.key { "🔑 " } else { "" };
                                                ui.label(RichText::new(format!("{key}{}", col.name)).color(th().variable));
                                                let null = if col.nullable { "" } else { " not null" };
                                                ui.label(RichText::new(format!("{}{null}", col.typ.to_lowercase())).small().color(th().text_dim));
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        // inklappen/uitklappen van tabellen (lege tabelnaam = verbinding inklappen)
        if let Some((conn, table)) = want_cols {
            if let Some(l) = self.db.live.get_mut(&conn) {
                if table.is_empty() {
                    l.expanded = false;
                } else if !l.open_tables.remove(&table) {
                    l.open_tables.insert(table.clone());
                    if !l.columns.contains_key(&table) {
                        if let Some(s) = &l.session {
                            s.send(Req::Columns(table));
                        }
                    }
                }
            }
        }
        if let Some(d) = download {
            self.db_download_driver(ctx, d);
        }
        if let Some(n) = connect {
            let st = self.db.live.get(&n).map(|l| matches!(l.state, LiveState::Connected(_)));
            if st == Some(true) {
                if let Some(l) = self.db.live.get_mut(&n) {
                    l.expanded = true;
                }
            } else {
                self.db_connect(ctx, &n);
            }
        }
        if let Some(n) = disconnect {
            self.db_disconnect(&n);
        }
        if let Some(n) = refresh {
            if let Some(l) = self.db.live.get_mut(&n) {
                l.tables = None;
                l.columns.clear();
                if let Some(s) = &l.session {
                    s.send(Req::Tables);
                }
            }
        }
        if let Some(n) = set_active {
            self.persist.db_active = Some(n);
        }
        if let Some((conn, table)) = browse {
            if let Some(cfg) = self.db_cfg(&conn) {
                let sql = format!("SELECT * FROM {} LIMIT 200", db::quote_ident(cfg.driver, &table).replace("\".\"", "."));
                let sql = if cfg.driver == Driver::Postgres && table.contains('.') {
                    let (s, t) = table.split_once('.').unwrap();
                    format!("SELECT * FROM {}.{} LIMIT 200", db::quote_ident(cfg.driver, s), db::quote_ident(cfg.driver, t))
                } else {
                    sql
                };
                self.db_run(ctx, &conn, vec![sql]);
            }
        }
        if let Some(i) = edit {
            if let Some(cfg) = self.persist.db_conns.get(i).cloned() {
                let password = self.db.live.get(&cfg.name).and_then(|l| l.password.clone()).unwrap_or_default();
                self.db.edit = Some(EditConn { idx: Some(i), cfg, password, test: None, test_result: None });
            }
        }
        if let Some(i) = remove {
            if i < self.persist.db_conns.len() {
                let c = self.persist.db_conns.remove(i);
                self.db.live.remove(&c.name);
                if self.persist.db_active.as_deref() == Some(c.name.as_str()) {
                    self.persist.db_active = None;
                }
            }
        }
    }

    fn db_result_ui(&mut self, ui: &mut egui::Ui) {
        let font = FontId::monospace((self.persist.font_size - 1.5).max(9.0));
        let Some(res) = &self.db.result else {
            ui.label(RichText::new("Voer SQL uit met Ctrl+Enter in een .sql-bestand, of dubbelklik op een tabel.").color(th().text_dim));
            return;
        };
        let r = match res {
            Err(e) => {
                ui.label(RichText::new(format!("✖ {e}")).color(th().err));
                return;
            }
            Ok(r) => r,
        };
        let mut save_csv = false;
        ui.horizontal(|ui| {
            let first = r.sql.lines().next().unwrap_or("");
            let first: String = first.chars().take(80).collect();
            ui.label(RichText::new(format!("{}: {first}", self.db.result_conn)).small().color(th().text_dim));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if !r.columns.is_empty() {
                    if ui.small_button("CSV opslaan…").clicked() {
                        save_csv = true;
                    }
                    if ui.small_button("Kopiëren").on_hover_text("Als tab-gescheiden tekst (plakken in een spreadsheet)").clicked() {
                        ui.ctx().copy_text(db::to_tsv(r));
                    }
                }
                let more = if r.truncated { format!(" (eerste {ROW_LIMIT})") } else { String::new() };
                let info = match r.affected {
                    Some(n) if r.columns.is_empty() => format!("{n} rij(en) gewijzigd · {} ms", r.ms),
                    _ => format!("{} rij(en){more} · {} ms", r.rows.len(), r.ms),
                };
                ui.label(RichText::new(info).small().color(th().ok));
            });
        });
        if r.columns.is_empty() {
            return;
        }
        // kolombreedtes uit de kop en de eerste rijen
        let cw = ui.fonts(|f| f.glyph_width(&font, '0'));
        let row_h = ui.fonts(|f| f.row_height(&font)) + 4.0;
        let widths: Vec<f32> = (0..r.columns.len())
            .map(|i| {
                let n = r.rows.iter().take(200).map(|row| row.get(i).and_then(|v| v.as_ref()).map(|s| s.chars().take(60).count()).unwrap_or(4)).max().unwrap_or(4);
                ((n.max(r.columns[i].chars().count()) as f32) * cw + 14.0).clamp(40.0, 420.0)
            })
            .collect();
        let total_w: f32 = widths.iter().sum::<f32>() + 48.0;
        let mut clicked: Option<(usize, usize)> = None;
        let sel = self.db.cell;
        egui::ScrollArea::horizontal().id_source("db_res_h").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_min_width(total_w);
            // kop (blijft staan bij verticaal scrollen)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_sized(vec2(48.0, row_h), egui::Label::new(RichText::new("#").font(font.clone()).color(th().text_dim)));
                for (i, c) in r.columns.iter().enumerate() {
                    ui.add_sized(vec2(widths[i], row_h), egui::Label::new(RichText::new(c).font(font.clone()).strong().color(th().heading)).truncate());
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_source("db_res_v").auto_shrink([false, false]).show_rows(ui, row_h, r.rows.len(), |ui, range| {
                for ri in range {
                    let row = &r.rows[ri];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_sized(vec2(48.0, row_h), egui::Label::new(RichText::new((ri + 1).to_string()).font(font.clone()).color(th().gutter_text)));
                        for (ci, v) in row.iter().enumerate() {
                            let w = widths.get(ci).copied().unwrap_or(80.0);
                            let text = match v {
                                None => RichText::new("NULL").font(font.clone()).italics().color(th().text_dim),
                                Some(s) => {
                                    let one: String = s.chars().take(200).map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).collect();
                                    RichText::new(one).font(font.clone()).color(th().text)
                                }
                            };
                            let selected = sel == Some((ri, ci));
                            let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), egui::Sense::click());
                            if selected {
                                ui.painter().rect_filled(rect, 0.0, th().selection);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rect, 0.0, th().hover);
                            }
                            let mut child = ui.child_ui(rect.shrink2(vec2(6.0, 2.0)), egui::Layout::left_to_right(Align::Center), None);
                            child.add(egui::Label::new(text).truncate().selectable(false));
                            if resp.clicked() {
                                clicked = Some((ri, ci));
                            }
                            let full = v.clone();
                            resp.context_menu(|ui| {
                                if ui.button("Waarde kopiëren").clicked() {
                                    ui.ctx().copy_text(full.clone().unwrap_or_else(|| "NULL".into()));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                }
            });
        });
        if let Some(c) = clicked {
            self.db.cell = Some(c);
        }
        // Ctrl+C op een geselecteerde cel
        if let Some((ri, ci)) = self.db.cell {
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) && !ui.ctx().wants_keyboard_input() {
                if let Some(Ok(r)) = &self.db.result {
                    if let Some(v) = r.rows.get(ri).and_then(|row| row.get(ci)) {
                        ui.ctx().copy_text(v.clone().unwrap_or_else(|| "NULL".into()));
                    }
                }
            }
        }
        if save_csv {
            if let Some(Ok(r)) = &self.db.result {
                let csv = db::to_csv(r);
                if let Some(p) = self.file_dialog().and_then(|d| d.add_filter("CSV", &["csv"]).set_file_name("resultaat.csv").save_file()) {
                    match std::fs::write(&p, csv) {
                        Ok(()) => self.set_status(format!("Opgeslagen: {}", p.display()), false),
                        Err(e) => self.set_status(format!("Opslaan mislukt: {e}"), true),
                    }
                }
            }
        }
    }

    // ─────────── vensters: verbinding bewerken en wachtwoord ───────────

    pub(crate) fn db_windows_ui(&mut self, ctx: &egui::Context) {
        self.db_password_ui(ctx);
        let Some(row) = self.db.edit.as_ref().map(|e| self.driver_row(e.cfg.driver)) else { return };
        let Some(e) = &mut self.db.edit else { return };
        let mut open = true;
        let mut save = false;
        let mut test = false;
        let mut pick_file = false;
        let mut download = false;
        let title = if e.idx.is_some() { "Verbinding bewerken" } else { "Nieuwe verbinding" };
        egui::Window::new(title)
            .id(Id::new("db_conn_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                egui::Grid::new("db_conn_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Naam");
                    ui.add(egui::TextEdit::singleline(&mut e.cfg.name).desired_width(260.0));
                    ui.end_row();
                    ui.label("Soort");
                    let before = e.cfg.driver;
                    egui::ComboBox::from_id_source("db_driver").selected_text(e.cfg.driver.name()).show_ui(ui, |ui| {
                        for d in Driver::ALL {
                            ui.selectable_value(&mut e.cfg.driver, d, d.name());
                        }
                    });
                    if before != e.cfg.driver {
                        let name = std::mem::take(&mut e.cfg.name);
                        e.cfg = ConnCfg { name, ..ConnCfg::new(e.cfg.driver) };
                    }
                    ui.end_row();
                    if before == e.cfg.driver && !matches!(row, DriverRow::Ready) {
                        ui.label("Driver");
                        ui.vertical(|ui| {
                            ui.set_max_width(300.0);
                            download = driver_row_ui(ui, e.cfg.driver, row.clone());
                        });
                        ui.end_row();
                    }
                    if e.cfg.driver == Driver::Sqlite {
                        ui.label("Bestand");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut e.cfg.file).desired_width(200.0).hint_text("database.sqlite"));
                            if ui.button("…").clicked() {
                                pick_file = true;
                            }
                        });
                        ui.end_row();
                    } else {
                        ui.label("Host");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut e.cfg.host).desired_width(170.0));
                            ui.label("Poort");
                            ui.add(egui::DragValue::new(&mut e.cfg.port).range(1..=65535));
                        });
                        ui.end_row();
                        ui.label("Gebruiker");
                        ui.add(egui::TextEdit::singleline(&mut e.cfg.user).desired_width(260.0));
                        ui.end_row();
                        ui.label("Wachtwoord");
                        ui.add(egui::TextEdit::singleline(&mut e.password).password(true).desired_width(260.0))
                            .on_hover_text("Wordt niet opgeslagen; alleen bewaard zolang SuosStorm open is.");
                        ui.end_row();
                        ui.label("Database");
                        ui.add(egui::TextEdit::singleline(&mut e.cfg.database).desired_width(260.0).hint_text("(optioneel)"));
                        ui.end_row();
                        if e.cfg.driver != Driver::Sqlite {
                            ui.label("");
                            ui.checkbox(&mut e.cfg.tls, "Versleutelde verbinding (TLS)");
                            ui.end_row();
                            if !e.cfg.tls && !db::is_local_host(&e.cfg.host) {
                                ui.label("");
                                ui.label(
                                    RichText::new("⚠ Zonder TLS gaan wachtwoord en gegevens onversleuteld over het netwerk.")
                                        .color(th().warn)
                                        .small(),
                                );
                                ui.end_row();
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                match &e.test_result {
                    Some(Ok(v)) => {
                        ui.label(RichText::new(format!("✔ Verbonden: {v}")).color(th().ok));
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
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Verbinding testen").clicked() {
                        test = true;
                    }
                    let name_ok = !e.cfg.name.trim().is_empty();
                    if ui.add_enabled(name_ok, egui::Button::new(RichText::new("Opslaan").strong())).clicked() {
                        save = true;
                    }
                });
            });
        if pick_file {
            if let Some(p) = self.file_dialog().and_then(|d| d.add_filter("SQLite", &["sqlite", "sqlite3", "db", "db3"]).pick_file()) {
                if let Some(e) = &mut self.db.edit {
                    e.cfg.file = p.display().to_string();
                }
            }
        }
        if download {
            if let Some(d) = self.db.edit.as_ref().map(|e| e.cfg.driver) {
                self.db_download_driver(ctx, d);
            }
        }
        let Some(e) = &mut self.db.edit else { return };
        if test {
            let rp = ctx.clone();
            e.test_result = None;
            e.test = Some(db::connect(&e.cfg, &e.password, Arc::new(move || rp.request_repaint())));
        }
        if save {
            let mut cfg = e.cfg.clone();
            cfg.name = cfg.name.trim().to_string();
            let clash = self.persist.db_conns.iter().enumerate().any(|(i, c)| c.name == cfg.name && Some(i) != e.idx);
            if clash {
                e.test_result = Some(Err(format!("Er is al een verbinding met de naam ‘{}’", cfg.name)));
                return;
            }
            let pw = e.password.clone();
            let old_name = e.idx.and_then(|i| self.persist.db_conns.get(i)).map(|c| c.name.clone());
            match e.idx {
                Some(i) if i < self.persist.db_conns.len() => self.persist.db_conns[i] = cfg.clone(),
                _ => self.persist.db_conns.push(cfg.clone()),
            }
            if let Some(o) = old_name {
                self.db.live.remove(&o);
                if self.persist.db_active.as_deref() == Some(o.as_str()) {
                    self.persist.db_active = Some(cfg.name.clone());
                }
            }
            let live = self.db.live.entry(cfg.name.clone()).or_default();
            *live = Live { password: (cfg.needs_password()).then_some(pw), ..Default::default() };
            if self.persist.db_active.is_none() {
                self.persist.db_active = Some(cfg.name.clone());
            }
            self.db.edit = None;
            self.persist.show_bottom = true;
            self.bottom = Bottom::Database;
            self.db_connect(ctx, &cfg.name);
            return;
        }
        if !open {
            self.db.edit = None;
        }
    }

    fn db_password_ui(&mut self, ctx: &egui::Context) {
        let Some((name, pw)) = &mut self.db.ask_pw else { return };
        let mut open = true;
        let mut go = false;
        let user = self.persist.db_conns.iter().find(|c| &c.name == name).map(|c| c.summary()).unwrap_or_default();
        egui::Window::new(format!("Wachtwoord voor {name}"))
            .id(Id::new("db_pw_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                ui.label(RichText::new(user).color(th().text_dim));
                let r = ui.add(egui::TextEdit::singleline(pw).password(true).desired_width(260.0));
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = true;
                }
                ui.label(RichText::new("Wordt niet opgeslagen; alleen bewaard zolang SuosStorm open is.").small().color(th().text_dim));
                if ui.button("Verbinden").clicked() {
                    go = true;
                }
            });
        if go {
            let (name, pw) = self.db.ask_pw.take().unwrap();
            self.db.live.entry(name.clone()).or_default().password = Some(pw);
            self.db_connect(ctx, &name);
        } else if !open {
            if let Some((name, _)) = self.db.ask_pw.take() {
                if let Some(l) = self.db.live.get_mut(&name) {
                    l.queue.clear();
                }
            }
        }
    }
}
