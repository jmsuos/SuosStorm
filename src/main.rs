// SuosStorm — een lichtgewicht, native code-IDE in Rust (geïnspireerd op PhpStorm).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(deprecated)]

mod edit;
mod highlight;
mod project;
mod structure;
mod terminal;

use eframe::egui;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{
    pos2, vec2, Align, Align2, Color32, FontFamily, FontId, Id, Key, Margin, Modifiers, Pos2,
    Rect, RichText, Sense, Shape, Stroke, TextFormat, TextStyle, Vec2,
};
use highlight::{Kind, Lang};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use structure::Symbol;

// ───────────────────────────── Kleuren (Darcula-achtig) ─────────────────────────────

const EDITOR_BG: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
const PANEL: Color32 = Color32::from_rgb(0x3C, 0x3F, 0x41);
const PANEL_DARK: Color32 = Color32::from_rgb(0x31, 0x33, 0x35);
const BORDER: Color32 = Color32::from_rgb(0x28, 0x28, 0x28);
const GUTTER: Color32 = Color32::from_rgb(0x31, 0x33, 0x35);
const GUTTER_TEXT: Color32 = Color32::from_rgb(0x60, 0x63, 0x66);
const GUTTER_ACTIVE: Color32 = Color32::from_rgb(0xA4, 0xA3, 0xA3);
const CUR_LINE: Color32 = Color32::from_rgb(0x32, 0x32, 0x32);
const TEXT: Color32 = Color32::from_rgb(0xA9, 0xB7, 0xC6);
const TEXT_DIM: Color32 = Color32::from_rgb(0x78, 0x7C, 0x80);
const KEYWORD: Color32 = Color32::from_rgb(0xCC, 0x78, 0x32);
const STRING: Color32 = Color32::from_rgb(0x6A, 0x87, 0x59);
const NUMBER: Color32 = Color32::from_rgb(0x68, 0x97, 0xBB);
const COMMENT: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
const FUNCTION: Color32 = Color32::from_rgb(0xFF, 0xC6, 0x6D);
const VARIABLE: Color32 = Color32::from_rgb(0x98, 0x76, 0xAA);
const TYPE: Color32 = Color32::from_rgb(0x8A, 0xB4, 0xD8);
const TAG: Color32 = Color32::from_rgb(0xE8, 0xBF, 0x6A);
const ATTR: Color32 = Color32::from_rgb(0xBA, 0xBA, 0xBA);
const META: Color32 = Color32::from_rgb(0xBB, 0xB5, 0x29);
const MARK_BG: Color32 = Color32::from_rgb(0x32, 0x59, 0x3D);
const SELECTION: Color32 = Color32::from_rgb(0x21, 0x42, 0x83);
const ACCENT: Color32 = Color32::from_rgb(0x4A, 0x9E, 0xFF);
const ACCENT2: Color32 = Color32::from_rgb(0x9B, 0x6B, 0xFF);
const ERR: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x68);
const OK: Color32 = Color32::from_rgb(0x6A, 0xAB, 0x73);

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Text => TEXT,
        Kind::Keyword => KEYWORD,
        Kind::Str => STRING,
        Kind::Number => NUMBER,
        Kind::Comment => COMMENT,
        Kind::Function => FUNCTION,
        Kind::Variable => VARIABLE,
        Kind::Type => TYPE,
        Kind::Tag => TAG,
        Kind::Attr => ATTR,
        Kind::Punct => TEXT,
        Kind::Meta => META,
    }
}

fn lang_color(l: Lang) -> Color32 {
    match l {
        Lang::Php => Color32::from_rgb(0x8A, 0x7C, 0xD8),
        Lang::JavaScript => Color32::from_rgb(0xE8, 0xD4, 0x4D),
        Lang::TypeScript => Color32::from_rgb(0x31, 0x78, 0xC6),
        Lang::Html => Color32::from_rgb(0xE3, 0x6C, 0x3A),
        Lang::Css => Color32::from_rgb(0x42, 0x9F, 0xD8),
        Lang::Rust => Color32::from_rgb(0xDE, 0x8A, 0x5A),
        Lang::Python => Color32::from_rgb(0x4B, 0x8B, 0xBE),
        Lang::Json => Color32::from_rgb(0x8B, 0xC3, 0x4A),
        Lang::Sql => Color32::from_rgb(0xD8, 0x9F, 0x42),
        Lang::Markdown => Color32::from_rgb(0x9E, 0xA7, 0xB0),
        Lang::Yaml | Lang::Toml => Color32::from_rgb(0xC0, 0x7E, 0x9E),
        Lang::Shell => Color32::from_rgb(0x6A, 0xAB, 0x73),
        Lang::CFamily => Color32::from_rgb(0x5C, 0x9D, 0xD6),
        Lang::Plain => Color32::from_rgb(0x8C, 0x90, 0x94),
    }
}

fn hash_of<T: Hash + ?Sized>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

// ───────────────────────────── Instellingen (persistent) ─────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Persist {
    recent_projects: Vec<PathBuf>,
    recent_files: Vec<PathBuf>,
    last_project: Option<PathBuf>,
    open_files: Vec<PathBuf>,
    font_size: f32,
    indent: usize,
    use_tabs: bool,
    auto_complete: bool,
    restore_session: bool,
    show_project: bool,
    show_structure: bool,
    show_bottom: bool,
}

impl Default for Persist {
    fn default() -> Self {
        Persist {
            recent_projects: Vec::new(),
            recent_files: Vec::new(),
            last_project: None,
            open_files: Vec::new(),
            font_size: 14.0,
            indent: 4,
            use_tabs: false,
            auto_complete: true,
            restore_session: true,
            show_project: true,
            show_structure: true,
            show_bottom: false,
        }
    }
}

fn push_recent(v: &mut Vec<PathBuf>, p: &Path, max: usize) {
    v.retain(|x| x != p);
    v.insert(0, p.to_path_buf());
    v.truncate(max);
}

// ───────────────────────────── Acties ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    NewFile,
    OpenFile,
    OpenFolder,
    CloseProject,
    Save,
    SaveAs,
    SaveAll,
    CloseTab,
    CloseAll,
    Quit,
    Find,
    Replace,
    FindInFiles,
    ReplaceInFiles,
    GotoLine,
    SearchEverywhere,
    FindAction,
    FileStructure,
    RecentFiles,
    DuplicateLine,
    DeleteLine,
    ToggleComment,
    Complete,
    ToggleProject,
    ToggleStructure,
    ToggleTerminal,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    RunFile,
    StopRun,
    PhpServer,
    RefreshProject,
    NextTab,
    PrevTab,
    Settings,
    Shortcuts,
    About,
}

const ALL_ACTIONS: &[Action] = &[
    Action::NewFile, Action::OpenFile, Action::OpenFolder, Action::CloseProject, Action::Save,
    Action::SaveAs, Action::SaveAll, Action::CloseTab, Action::CloseAll, Action::Quit,
    Action::Find, Action::Replace, Action::FindInFiles, Action::ReplaceInFiles, Action::GotoLine,
    Action::SearchEverywhere, Action::FindAction, Action::FileStructure, Action::RecentFiles,
    Action::DuplicateLine, Action::DeleteLine, Action::ToggleComment, Action::Complete,
    Action::ToggleProject, Action::ToggleStructure, Action::ToggleTerminal, Action::ZoomIn,
    Action::ZoomOut, Action::ZoomReset, Action::RunFile, Action::StopRun, Action::PhpServer,
    Action::RefreshProject, Action::NextTab, Action::PrevTab, Action::Settings,
    Action::Shortcuts, Action::About,
];

impl Action {
    fn label(self) -> &'static str {
        match self {
            Action::NewFile => "Nieuw bestand…",
            Action::OpenFile => "Bestand openen…",
            Action::OpenFolder => "Map openen…",
            Action::CloseProject => "Project sluiten",
            Action::Save => "Opslaan",
            Action::SaveAs => "Opslaan als…",
            Action::SaveAll => "Alles opslaan",
            Action::CloseTab => "Tabblad sluiten",
            Action::CloseAll => "Alle tabbladen sluiten",
            Action::Quit => "Afsluiten",
            Action::Find => "Zoeken…",
            Action::Replace => "Vervangen…",
            Action::FindInFiles => "Zoeken in bestanden…",
            Action::ReplaceInFiles => "Vervangen in bestanden…",
            Action::GotoLine => "Ga naar regel…",
            Action::SearchEverywhere => "Overal zoeken",
            Action::FindAction => "Actie zoeken…",
            Action::FileStructure => "Bestandsstructuur…",
            Action::RecentFiles => "Recente bestanden",
            Action::DuplicateLine => "Regel dupliceren",
            Action::DeleteLine => "Regel verwijderen",
            Action::ToggleComment => "Commentaar aan/uit",
            Action::Complete => "Code aanvullen",
            Action::ToggleProject => "Projectpaneel",
            Action::ToggleStructure => "Structuurpaneel",
            Action::ToggleTerminal => "Terminal",
            Action::ZoomIn => "Lettertype groter",
            Action::ZoomOut => "Lettertype kleiner",
            Action::ZoomReset => "Lettertype herstellen",
            Action::RunFile => "Huidig bestand uitvoeren",
            Action::StopRun => "Proces stoppen",
            Action::PhpServer => "PHP-ontwikkelserver starten",
            Action::RefreshProject => "Project vernieuwen",
            Action::NextTab => "Volgend tabblad",
            Action::PrevTab => "Vorig tabblad",
            Action::Settings => "Instellingen…",
            Action::Shortcuts => "Sneltoetsen",
            Action::About => "Over SuosStorm",
        }
    }

    fn shortcut(self) -> &'static str {
        match self {
            Action::NewFile => "Ctrl+Alt+N",
            Action::OpenFile => "Ctrl+O",
            Action::OpenFolder => "Ctrl+Shift+O",
            Action::Save => "Ctrl+S",
            Action::SaveAll => "Ctrl+Shift+S",
            Action::CloseTab => "Ctrl+F4",
            Action::Quit => "Alt+F4",
            Action::Find => "Ctrl+F",
            Action::Replace => "Ctrl+R",
            Action::FindInFiles => "Ctrl+Shift+F",
            Action::ReplaceInFiles => "Ctrl+Shift+R",
            Action::GotoLine => "Ctrl+G",
            Action::SearchEverywhere => "Shift Shift",
            Action::FindAction => "Ctrl+Shift+A",
            Action::FileStructure => "Ctrl+F12",
            Action::RecentFiles => "Ctrl+E",
            Action::DuplicateLine => "Ctrl+D",
            Action::DeleteLine => "Ctrl+Y",
            Action::ToggleComment => "Ctrl+/",
            Action::Complete => "Ctrl+Spatie",
            Action::ToggleProject => "Alt+1",
            Action::ToggleStructure => "Alt+7",
            Action::ToggleTerminal => "Alt+F12",
            Action::ZoomIn => "Ctrl+=",
            Action::ZoomOut => "Ctrl+-",
            Action::ZoomReset => "Ctrl+0",
            Action::RunFile => "Shift+F10",
            Action::StopRun => "Ctrl+F2",
            Action::NextTab => "Alt+→",
            Action::PrevTab => "Alt+←",
            Action::Settings => "Ctrl+Alt+S",
            Action::Shortcuts => "F1",
            _ => "",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Duplicate,
    DeleteLine,
    Comment,
    Indent,
    Outdent,
    Newline,
}

// ───────────────────────────── Datastructuren ─────────────────────────────

struct Tab {
    uid: u64,
    path: Option<PathBuf>,
    text: String,
    lang: Lang,
    dirty: bool,
    crlf: bool,
    bom: bool,
    read_only: bool,
    /// (anker, cursor) als tekenindexen
    sel: (usize, usize),
    pending_sel: Option<(usize, usize)>,
    scroll_line: Option<usize>,
    hl: Option<(u64, LayoutJob)>,
    outline: Option<(u64, Vec<Symbol>)>,
    rev: u64,
}

impl Tab {
    fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "naamloos".to_string())
    }
    fn editor_id(&self) -> Id {
        Id::new("suos_editor").with(self.uid)
    }
}

#[derive(Default)]
struct FindBar {
    open: bool,
    replace: bool,
    query: String,
    rep: String,
    case: bool,
    focus: bool,
}

#[derive(Clone)]
enum PTarget {
    File(PathBuf),
    Action(Action),
    Line(usize, usize),
}

#[derive(Clone)]
struct PItem {
    label: String,
    detail: String,
    badge: &'static str,
    color: Color32,
    target: PTarget,
}

#[derive(Default)]
struct Palette {
    open: bool,
    query: String,
    last_query: Option<String>,
    items: Vec<PItem>,
    sel: usize,
    focus: bool,
    scroll: bool,
}

#[derive(Default)]
struct FindInFiles {
    query: String,
    rep: String,
    case: bool,
    show_replace: bool,
    results: Vec<project::Hit>,
    rx: Option<Receiver<Vec<project::Hit>>>,
    focus: bool,
    searched: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum TLine {
    Cmd,
    Out,
    Err,
    Info,
}

struct Term {
    lines: Vec<(String, TLine)>,
    input: String,
    job: Option<terminal::Job>,
    history: Vec<String>,
    hist: Option<usize>,
    cwd: PathBuf,
    focus: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Bottom {
    Terminal,
    Find,
}

struct Completion {
    items: Vec<String>,
    sel: usize,
    start: usize,
}

enum Dialog {
    NewEntry { dir: PathBuf, name: String, is_dir: bool, focus: bool },
    Rename { path: PathBuf, name: String, focus: bool },
    Delete { path: PathBuf },
    CloseTab { idx: usize },
    Quit,
    GotoLine { input: String, focus: bool },
    Settings,
    Shortcuts,
    About,
}

enum TreeAct {
    Open(PathBuf),
    Toggle(PathBuf),
    NewFile(PathBuf),
    NewDir(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    CopyPath(PathBuf),
    Reveal(PathBuf),
    TermHere(PathBuf),
}

struct SuosStorm {
    persist: Persist,
    root: Option<PathBuf>,
    tree_cache: HashMap<PathBuf, Vec<project::Entry>>,
    expanded: HashSet<PathBuf>,
    tree_sel: Option<PathBuf>,
    tree_refreshed: Instant,
    index: Vec<PathBuf>,
    index_rx: Option<Receiver<Vec<PathBuf>>>,
    tabs: Vec<Tab>,
    active: usize,
    next_uid: u64,
    find: FindBar,
    palette: Palette,
    fif: FindInFiles,
    term: Term,
    bottom: Bottom,
    completion: Option<Completion>,
    dialog: Option<Dialog>,
    pending: Vec<Action>,
    pending_project: Option<PathBuf>,
    status: Option<(String, Instant, bool)>,
    focus_editor: bool,
    allow_close: bool,
    shift_down: bool,
    shift_dirty: bool,
    last_shift_tap: f64,
    title: String,
    structure_filter: String,
}

// ───────────────────────────── Hulpfuncties ─────────────────────────────

fn get_sel(ctx: &egui::Context, id: Id) -> Option<(usize, usize)> {
    egui::text_edit::TextEditState::load(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| (r.secondary.index, r.primary.index))
}

fn set_sel(ctx: &egui::Context, id: Id, anchor: usize, cursor: usize) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    st.cursor
        .set_char_range(Some(CCursorRange::two(CCursor::new(anchor), CCursor::new(cursor))));
    st.store(ctx, id);
}

fn build_job(text: &str, lang: Lang, q: Option<&(String, bool)>, font: &FontId) -> LayoutJob {
    let spans = highlight::highlight(text, lang);
    let marks = q.map(|(s, c)| edit::find_all(text, s, *c)).unwrap_or_default();
    let segs = highlight::segments(&spans, &marks);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (a, b, k, m) in segs {
        job.append(
            &text[a..b],
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: kind_color(k),
                background: if m { MARK_BG } else { Color32::TRANSPARENT },
                italics: k == Kind::Comment,
                ..Default::default()
            },
        );
    }
    if job.sections.is_empty() {
        job.append("", 0.0, TextFormat { font_id: font.clone(), color: TEXT, ..Default::default() });
    }
    job
}

struct Loaded {
    text: String,
    crlf: bool,
    bom: bool,
    read_only: bool,
}

fn load_file(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if project::is_binary(&bytes) {
        return Err("binair bestand, wordt niet geopend".into());
    }
    let (mut text, read_only) = match String::from_utf8(bytes) {
        Ok(s) => (s, false),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
    };
    let bom = text.starts_with('\u{feff}');
    if bom {
        text.remove(0);
    }
    let crlf = text.contains("\r\n");
    if crlf {
        text = text.replace("\r\n", "\n");
    }
    Ok(Loaded { text, crlf, bom, read_only })
}

fn app_icon() -> egui::IconData {
    let n: usize = 64;
    let mut rgba = vec![0u8; n * n * 4];
    let bolt = [
        (38.0, 6.0), (15.0, 37.0), (30.0, 37.0), (24.0, 58.0), (49.0, 25.0), (34.0, 25.0),
        (42.0, 6.0),
    ];
    let inside = |x: f32, y: f32| -> bool {
        let mut c = false;
        let mut j = bolt.len() - 1;
        for i in 0..bolt.len() {
            let (xi, yi) = bolt[i];
            let (xj, yj) = bolt[j];
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                c = !c;
            }
            j = i;
        }
        c
    };
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = 13.0;
            let cx = fx.clamp(r, n as f32 - r);
            let cy = fy.clamp(r, n as f32 - r);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let alpha = (r + 0.5 - d).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let t = (fx + fy) / (2.0 * n as f32);
            let (mut cr, mut cg, mut cb) = (
                0x2E as f32 + (0x8A - 0x2E) as f32 * t,
                0x7B as f32 + (0x3F - 0x7B) as f32 * t,
                0xFF as f32,
            );
            if inside(fx, fy) {
                cr = 255.0;
                cg = 255.0;
                cb = 255.0;
            }
            let o = (y * n + x) * 4;
            rgba[o] = cr as u8;
            rgba[o + 1] = cg as u8;
            rgba[o + 2] = cb as u8;
            rgba[o + 3] = (alpha * 255.0) as u8;
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut mono: Vec<PathBuf> = Vec::new();
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        mono.push(Path::new(&la).join("Microsoft/Windows/Fonts/JetBrainsMono-Regular.ttf"));
    }
    mono.push(PathBuf::from("C:\\Windows\\Fonts\\JetBrainsMono-Regular.ttf"));
    mono.push(PathBuf::from("C:\\Windows\\Fonts\\consola.ttf"));
    for p in mono {
        if let Ok(b) = std::fs::read(&p) {
            fonts.font_data.insert("suos_mono".into(), egui::FontData::from_owned(b));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "suos_mono".into());
            break;
        }
    }
    if let Ok(b) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts.font_data.insert("suos_ui".into(), egui::FontData::from_owned(b));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "suos_ui".into());
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = EDITOR_BG;
    v.faint_bg_color = PANEL_DARK;
    v.code_bg_color = EDITOR_BG;
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(0xDD, 0xE6, 0xF0));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x4C, 0x50, 0x52);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x4C, 0x50, 0x52);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x55, 0x5A, 0x5E);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x55, 0x5A, 0x5E);
    v.widgets.active.bg_fill = Color32::from_rgb(0x36, 0x58, 0x80);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x36, 0x58, 0x80);
    style.visuals = v;
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(8.0, 3.0);
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(20.0));
    ctx.set_style(style);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// Klein driehoekje (uit-/ingeklapt) tekenen.
fn paint_chevron(p: &egui::Painter, c: Pos2, open: bool, col: Color32) {
    let s = 3.5;
    let pts = if open {
        vec![pos2(c.x - s, c.y - s * 0.5), pos2(c.x + s, c.y - s * 0.5), pos2(c.x, c.y + s * 0.6)]
    } else {
        vec![pos2(c.x - s * 0.5, c.y - s), pos2(c.x + s * 0.6, c.y), pos2(c.x - s * 0.5, c.y + s)]
    };
    p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

fn paint_file_icon(p: &egui::Painter, c: Pos2, lang: Lang) {
    let r = Rect::from_center_size(c, vec2(9.0, 11.0));
    p.rect_filled(r, 1.5, lang_color(lang));
    p.line_segment(
        [pos2(r.left() + 2.0, r.center().y), pos2(r.right() - 2.0, r.center().y)],
        Stroke::new(1.0, Color32::from_black_alpha(90)),
    );
}

fn paint_folder_icon(p: &egui::Painter, c: Pos2, dim: bool) {
    let col = if dim { Color32::from_rgb(0x7A, 0x6F, 0x4E) } else { Color32::from_rgb(0xD9, 0xB6, 0x5E) };
    let body = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(13.0, 9.0));
    let tab = Rect::from_min_size(body.min - vec2(0.0, 2.0), vec2(6.0, 3.0));
    p.rect_filled(tab, 1.0, col);
    p.rect_filled(body, 1.5, col);
}

fn paint_cross(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = 3.5;
    let st = Stroke::new(1.3, col);
    p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
    p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
}

fn reveal_in_explorer(p: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(p).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if p.is_dir() { p } else { p.parent().unwrap_or(p) };
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

// ───────────────────────────── App ─────────────────────────────

impl SuosStorm {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let persist: Persist = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut app = SuosStorm {
            persist,
            root: None,
            tree_cache: HashMap::new(),
            expanded: HashSet::new(),
            tree_sel: None,
            tree_refreshed: Instant::now(),
            index: Vec::new(),
            index_rx: None,
            tabs: Vec::new(),
            active: 0,
            next_uid: 1,
            find: FindBar::default(),
            palette: Palette::default(),
            fif: FindInFiles::default(),
            term: Term {
                lines: vec![(
                    "SuosStorm terminal — typ een commando en druk op Enter.".into(),
                    TLine::Info,
                )],
                input: String::new(),
                job: None,
                history: Vec::new(),
                hist: None,
                cwd,
                focus: false,
            },
            bottom: Bottom::Terminal,
            completion: None,
            dialog: None,
            pending: Vec::new(),
            pending_project: None,
            status: None,
            focus_editor: false,
            allow_close: false,
            shift_down: false,
            shift_dirty: false,
            last_shift_tap: -10.0,
            title: String::new(),
            structure_filter: String::new(),
        };

        // Opdrachtregel: suosstorm.exe <map|bestand>…
        let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
        if !args.is_empty() {
            for a in args {
                if a.is_dir() {
                    app.open_project(a, &cc.egui_ctx);
                } else if a.is_file() {
                    app.open_file(&a, None);
                }
            }
        } else if app.persist.restore_session {
            if let Some(p) = app.persist.last_project.clone() {
                if p.is_dir() {
                    app.open_project(p, &cc.egui_ctx);
                }
            }
            for f in app.persist.open_files.clone() {
                if f.is_file() {
                    app.open_file(&f, None);
                }
            }
            if !app.tabs.is_empty() {
                app.active = 0;
            }
        }
        app
    }

    fn set_status(&mut self, s: impl Into<String>, error: bool) {
        self.status = Some((s.into(), Instant::now(), error));
    }

    fn indent_unit(&self) -> String {
        if self.persist.use_tabs {
            "\t".into()
        } else {
            " ".repeat(self.persist.indent.clamp(1, 8))
        }
    }

    fn repaint_fn(ctx: &egui::Context) -> terminal::Repaint {
        let c = ctx.clone();
        Arc::new(move || c.request_repaint())
    }

    // ─────────── Project & bestanden ───────────

    fn open_project(&mut self, root: PathBuf, ctx: &egui::Context) {
        self.root = Some(root.clone());
        self.tree_cache.clear();
        self.expanded.clear();
        self.tree_sel = None;
        self.index.clear();
        self.term.cwd = root.clone();
        push_recent(&mut self.persist.recent_projects, &root, 15);
        self.persist.last_project = Some(root.clone());
        self.persist.show_project = true;
        self.reindex(ctx);
        self.set_status(format!("Project geopend: {}", root.display()), false);
    }

    fn reindex(&mut self, ctx: &egui::Context) {
        if let Some(root) = self.root.clone() {
            let (tx, rx) = channel();
            let rp = Self::repaint_fn(ctx);
            std::thread::spawn(move || {
                let v = project::index_files(&root, 300_000);
                let _ = tx.send(v);
                rp();
            });
            self.index_rx = Some(rx);
        }
    }

    fn open_file(&mut self, path: &Path, at: Option<(usize, usize)>) {
        if let Some(i) = self.tabs.iter().position(|t| t.path.as_deref() == Some(path)) {
            self.active = i;
        } else {
            match load_file(path) {
                Ok(l) => {
                    let uid = self.next_uid;
                    self.next_uid += 1;
                    if l.read_only {
                        self.set_status("Bestand is geen geldige UTF-8 — alleen-lezen geopend", true);
                    }
                    self.tabs.push(Tab {
                        uid,
                        path: Some(path.to_path_buf()),
                        lang: Lang::from_path(path),
                        text: l.text,
                        dirty: false,
                        crlf: l.crlf,
                        bom: l.bom,
                        read_only: l.read_only,
                        sel: (0, 0),
                        pending_sel: None,
                        scroll_line: None,
                        hl: None,
                        outline: None,
                        rev: 1,
                    });
                    self.active = self.tabs.len() - 1;
                }
                Err(e) => {
                    self.set_status(format!("Kan {} niet openen: {e}", path.display()), true);
                    return;
                }
            }
        }
        push_recent(&mut self.persist.recent_files, path, 40);
        self.tree_sel = Some(path.to_path_buf());
        if let Some((l, c)) = at {
            let t = &mut self.tabs[self.active];
            let ci = edit::char_of_line_col(&t.text, l, c);
            t.pending_sel = Some((ci, ci));
            t.scroll_line = Some(l);
        }
        self.completion = None;
        self.focus_editor = true;
    }

    fn new_untitled(&mut self) {
        let uid = self.next_uid;
        self.next_uid += 1;
        self.tabs.push(Tab {
            uid,
            path: None,
            text: String::new(),
            lang: Lang::Plain,
            dirty: false,
            crlf: cfg!(windows),
            bom: false,
            read_only: false,
            sel: (0, 0),
            pending_sel: None,
            scroll_line: None,
            hl: None,
            outline: None,
            rev: 1,
        });
        self.active = self.tabs.len() - 1;
        self.focus_editor = true;
    }

    fn save_tab(&mut self, idx: usize, ask_path: bool) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        let need_path = ask_path || self.tabs[idx].path.is_none();
        if need_path {
            let mut dlg = rfd::FileDialog::new().set_file_name(self.tabs[idx].title());
            if let Some(r) = &self.root {
                dlg = dlg.set_directory(r);
            }
            match dlg.save_file() {
                Some(p) => {
                    let t = &mut self.tabs[idx];
                    t.lang = Lang::from_path(&p);
                    t.path = Some(p);
                    t.read_only = false;
                    t.hl = None;
                    t.rev += 1;
                }
                None => return false,
            }
        }
        let t = &mut self.tabs[idx];
        if t.read_only {
            self.set_status("Dit bestand is alleen-lezen (geen geldige UTF-8)", true);
            return false;
        }
        let path = t.path.clone().unwrap_or_default();
        let mut out = if t.crlf { t.text.replace('\n', "\r\n") } else { t.text.clone() };
        if t.bom {
            out.insert(0, '\u{feff}');
        }
        match std::fs::write(&path, out) {
            Ok(_) => {
                t.dirty = false;
                if let Some(parent) = path.parent() {
                    self.tree_cache.remove(parent);
                }
                if self.root.as_ref().map(|r| path.starts_with(r)).unwrap_or(false)
                    && !self.index.contains(&path)
                {
                    self.index.push(path.clone());
                }
                push_recent(&mut self.persist.recent_files, &path, 40);
                self.set_status(format!("Opgeslagen: {}", path.display()), false);
                true
            }
            Err(e) => {
                self.set_status(format!("Opslaan mislukt: {e}"), true);
                false
            }
        }
    }

    fn save_all(&mut self) -> bool {
        let mut ok = true;
        for i in 0..self.tabs.len() {
            if self.tabs[i].dirty {
                ok &= self.save_tab(i, false);
            }
        }
        ok
    }

    fn close_tab(&mut self, idx: usize, force: bool) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.tabs[idx].dirty && !force {
            self.dialog = Some(Dialog::CloseTab { idx });
            return;
        }
        self.tabs.remove(idx);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        } else if idx < self.active {
            self.active -= 1;
        }
        self.completion = None;
        self.focus_editor = true;
    }

    fn reload_clean_tabs(&mut self) {
        for t in &mut self.tabs {
            if t.dirty {
                continue;
            }
            if let Some(p) = &t.path {
                if let Ok(l) = load_file(p) {
                    if l.text != t.text {
                        t.text = l.text;
                        t.crlf = l.crlf;
                        t.rev += 1;
                    }
                }
            }
        }
    }

    // ─────────── Acties uitvoeren ───────────

    fn run_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::NewFile => {
                if let Some(root) = self.root.clone() {
                    let dir = self
                        .tree_sel
                        .clone()
                        .map(|p| if p.is_dir() { p } else { p.parent().map(|x| x.to_path_buf()).unwrap_or(root.clone()) })
                        .unwrap_or(root);
                    self.dialog = Some(Dialog::NewEntry { dir, name: String::new(), is_dir: false, focus: true });
                } else {
                    self.new_untitled();
                }
            }
            Action::OpenFile => {
                let mut d = rfd::FileDialog::new();
                if let Some(r) = &self.root {
                    d = d.set_directory(r);
                }
                if let Some(files) = d.pick_files() {
                    for f in files {
                        self.open_file(&f, None);
                    }
                }
            }
            Action::OpenFolder => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.open_project(p, ctx);
                }
            }
            Action::CloseProject => {
                self.root = None;
                self.index.clear();
                self.tree_cache.clear();
                self.persist.last_project = None;
            }
            Action::Save => {
                if !self.tabs.is_empty() {
                    self.save_tab(self.active, false);
                }
            }
            Action::SaveAs => {
                if !self.tabs.is_empty() {
                    self.save_tab(self.active, true);
                }
            }
            Action::SaveAll => {
                if self.save_all() {
                    self.set_status("Alle bestanden opgeslagen", false);
                }
            }
            Action::CloseTab => {
                if !self.tabs.is_empty() {
                    self.close_tab(self.active, false);
                }
            }
            Action::CloseAll => {
                if self.tabs.iter().any(|t| t.dirty) {
                    self.set_status("Er zijn niet-opgeslagen wijzigingen — sla eerst op of sluit per tab", true);
                } else {
                    self.tabs.clear();
                    self.active = 0;
                }
            }
            Action::Quit => {
                if self.tabs.iter().any(|t| t.dirty) {
                    self.dialog = Some(Dialog::Quit);
                } else {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Action::Find | Action::Replace => {
                self.find.open = true;
                self.find.replace = a == Action::Replace;
                self.find.focus = true;
                // selectie als zoekterm
                if let Some(t) = self.tabs.get(self.active) {
                    let (x, y) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
                    if x != y {
                        let (lo, hi) = (x.min(y), x.max(y));
                        let s: String = t.text.chars().skip(lo).take(hi - lo).collect();
                        if !s.contains('\n') {
                            self.find.query = s;
                        }
                    }
                }
            }
            Action::FindInFiles | Action::ReplaceInFiles => {
                self.persist.show_bottom = true;
                self.bottom = Bottom::Find;
                self.fif.focus = true;
                self.fif.show_replace = a == Action::ReplaceInFiles;
            }
            Action::GotoLine => {
                if !self.tabs.is_empty() {
                    self.dialog = Some(Dialog::GotoLine { input: String::new(), focus: true });
                }
            }
            Action::SearchEverywhere => self.open_palette(""),
            Action::FindAction => self.open_palette(">"),
            Action::FileStructure => self.open_palette("@"),
            Action::RecentFiles => self.open_palette(""),
            Action::DuplicateLine => self.editor_op(ctx, Op::Duplicate),
            Action::DeleteLine => self.editor_op(ctx, Op::DeleteLine),
            Action::ToggleComment => self.editor_op(ctx, Op::Comment),
            Action::Complete => self.open_completion(ctx),
            Action::ToggleProject => self.persist.show_project = !self.persist.show_project,
            Action::ToggleStructure => self.persist.show_structure = !self.persist.show_structure,
            Action::ToggleTerminal => {
                if self.persist.show_bottom && self.bottom == Bottom::Terminal {
                    self.persist.show_bottom = false;
                    self.focus_editor = true;
                } else {
                    self.persist.show_bottom = true;
                    self.bottom = Bottom::Terminal;
                    self.term.focus = true;
                }
            }
            Action::ZoomIn => self.persist.font_size = (self.persist.font_size + 1.0).min(40.0),
            Action::ZoomOut => self.persist.font_size = (self.persist.font_size - 1.0).max(8.0),
            Action::ZoomReset => self.persist.font_size = 14.0,
            Action::RunFile => self.run_current(ctx),
            Action::StopRun => {
                if let Some(j) = &self.term.job {
                    j.kill();
                    self.term.lines.push(("Proces gestopt.".into(), TLine::Info));
                }
            }
            Action::PhpServer => {
                let root = self.root.clone().unwrap_or_else(|| self.term.cwd.clone());
                let cmd = format!("php -S localhost:8000 -t \"{}\"", root.display());
                self.persist.show_bottom = true;
                self.bottom = Bottom::Terminal;
                self.term_run(cmd, ctx);
                self.term.lines.push(("Open http://localhost:8000 in je browser.".into(), TLine::Info));
            }
            Action::RefreshProject => {
                self.tree_cache.clear();
                self.reindex(ctx);
                self.reload_clean_tabs();
                self.set_status("Project vernieuwd", false);
            }
            Action::NextTab => {
                if !self.tabs.is_empty() {
                    self.active = (self.active + 1) % self.tabs.len();
                    self.focus_editor = true;
                }
            }
            Action::PrevTab => {
                if !self.tabs.is_empty() {
                    self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
                    self.focus_editor = true;
                }
            }
            Action::Settings => self.dialog = Some(Dialog::Settings),
            Action::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Action::About => self.dialog = Some(Dialog::About),
        }
    }

    fn run_current(&mut self, ctx: &egui::Context) {
        if self.tabs.is_empty() {
            self.set_status("Geen bestand om uit te voeren", true);
            return;
        }
        let idx = self.active;
        if self.tabs[idx].dirty && !self.save_tab(idx, false) {
            return;
        }
        let Some(path) = self.tabs[idx].path.clone() else { return };
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let p = path.display().to_string();
        let cmd = match ext.as_str() {
            "php" => format!("php \"{p}\""),
            "js" | "mjs" | "cjs" => format!("node \"{p}\""),
            "ts" => format!("npx --yes tsx \"{p}\""),
            "py" => format!("python \"{p}\""),
            "rs" => "cargo run".to_string(),
            "go" => format!("go run \"{p}\""),
            "sh" => format!("bash \"{p}\""),
            "bat" | "cmd" => format!("\"{p}\""),
            "ps1" => format!("powershell -NoProfile -ExecutionPolicy Bypass -File \"{p}\""),
            "html" | "htm" => {
                if cfg!(windows) {
                    format!("start \"\" \"{p}\"")
                } else {
                    format!("xdg-open \"{p}\"")
                }
            }
            _ => {
                self.set_status(format!("Geen run-configuratie voor .{ext}"), true);
                return;
            }
        };
        if ext == "rs" {
            if let Some(r) = &self.root {
                self.term.cwd = r.clone();
            }
        } else if let Some(parent) = path.parent() {
            self.term.cwd = parent.to_path_buf();
        }
        self.persist.show_bottom = true;
        self.bottom = Bottom::Terminal;
        self.term_run(cmd, ctx);
    }

    fn term_run(&mut self, cmd: String, ctx: &egui::Context) {
        let cmd = cmd.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        self.term.history.retain(|h| h != &cmd);
        self.term.history.push(cmd.clone());
        self.term.hist = None;
        self.term
            .lines
            .push((format!("{}> {}", self.term.cwd.display(), cmd), TLine::Cmd));
        let lower = cmd.to_ascii_lowercase();
        if lower == "cls" || lower == "clear" {
            self.term.lines.clear();
            return;
        }
        if lower == "cd" || lower == "pwd" {
            self.term.lines.push((self.term.cwd.display().to_string(), TLine::Out));
            return;
        }
        if let Some(rest) = cmd.strip_prefix("cd ").or_else(|| cmd.strip_prefix("cd/d ")) {
            let rest = rest.trim().trim_start_matches("/d ").trim().trim_matches('"');
            let target = if Path::new(rest).is_absolute() {
                PathBuf::from(rest)
            } else {
                self.term.cwd.join(rest)
            };
            if target.is_dir() {
                // ".." netjes oplossen zonder \\?\-prefix
                let mut clean = PathBuf::new();
                for c in target.components() {
                    match c {
                        std::path::Component::ParentDir => {
                            clean.pop();
                        }
                        std::path::Component::CurDir => {}
                        other => clean.push(other.as_os_str()),
                    }
                }
                self.term.cwd = clean;
            } else {
                self.term.lines.push((format!("Map bestaat niet: {}", target.display()), TLine::Err));
            }
            return;
        }
        if self.term.job.is_some() {
            self.term.lines.push((
                "Er draait al een proces. Stop het eerst met Ctrl+F2.".into(),
                TLine::Err,
            ));
            return;
        }
        match terminal::spawn(&cmd, &self.term.cwd, Self::repaint_fn(ctx)) {
            Ok(j) => self.term.job = Some(j),
            Err(e) => self.term.lines.push((format!("Kon niet starten: {e}"), TLine::Err)),
        }
    }

    // ─────────── Editor-bewerkingen ───────────

    fn editor_op(&mut self, ctx: &egui::Context, op: Op) {
        if self.tabs.is_empty() {
            return;
        }
        let unit = self.indent_unit();
        let tab = &mut self.tabs[self.active];
        if tab.read_only {
            return;
        }
        let id = tab.editor_id();
        let (a, b) = get_sel(ctx, id).unwrap_or(tab.sel);
        let (lo, hi) = (a.min(b), a.max(b));
        let lang = tab.lang;
        let t = &mut tab.text;
        let new_sel = match op {
            Op::Duplicate => edit::duplicate_lines(t, lo, hi),
            Op::DeleteLine => {
                let c = edit::delete_lines(t, lo, hi);
                (c, c)
            }
            Op::Comment => {
                if lang == Lang::Html || lang == Lang::Markdown {
                    // HTML: <!-- --> rond de regel(s)
                    let ls = edit::byte_at(t, lo);
                    let hb = edit::byte_at(t, hi);
                    let start = t[..ls].rfind('\n').map(|p| p + 1).unwrap_or(0);
                    let end = t[hb..].find('\n').map(|p| p + hb).unwrap_or(t.len());
                    let block = t[start..end].to_string();
                    let trimmed = block.trim();
                    let new = if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
                        block.replacen("<!-- ", "", 1).replacen("<!--", "", 1).replacen(" -->", "", 1).replacen("-->", "", 1)
                    } else {
                        let ws: String = block.chars().take_while(|c| c.is_whitespace()).collect();
                        format!("{ws}<!-- {} -->", block.trim_start())
                    };
                    t.replace_range(start..end, &new);
                    let c = edit::char_at(t, start);
                    (c, c + new.chars().count())
                } else {
                    edit::toggle_comment(t, lo, hi, lang.line_comment())
                }
            }
            Op::Indent => {
                let multi = {
                    let (b0, b1) = (edit::byte_at(t, lo), edit::byte_at(t, hi));
                    t[b0..b1].contains('\n')
                };
                if multi {
                    edit::indent_lines(t, lo, hi, &unit)
                } else {
                    let (b0, b1) = (edit::byte_at(t, lo), edit::byte_at(t, hi));
                    t.replace_range(b0..b1, &unit);
                    let c = lo + unit.chars().count();
                    (c, c)
                }
            }
            Op::Outdent => edit::outdent_lines(t, lo, hi, &unit),
            Op::Newline => {
                let c = edit::smart_newline(t, lo, hi, &unit, matches!(lang, Lang::Python | Lang::Yaml));
                (c, c)
            }
        };
        tab.dirty = true;
        tab.rev += 1;
        tab.sel = new_sel;
        set_sel(ctx, id, new_sel.0, new_sel.1);
        if matches!(op, Op::Duplicate | Op::Newline) {
            tab.scroll_line = Some(edit::line_col(&tab.text, new_sel.1).0);
        }
        if op != Op::Newline {
            self.completion = None;
        }
    }

    fn refresh_completion(&mut self, ctx: &egui::Context, force: bool) {
        if self.tabs.is_empty() {
            self.completion = None;
            return;
        }
        let tab = &self.tabs[self.active];
        let cursor = get_sel(ctx, tab.editor_id()).map(|s| s.1).unwrap_or(tab.sel.1);
        let (start, prefix) = edit::word_prefix(&tab.text, cursor);
        let n = prefix.chars().count();
        let auto_ok = n >= 3 || (prefix.starts_with('$') && n >= 2);
        if prefix.is_empty() || (!force && self.completion.is_none() && !auto_ok) {
            self.completion = None;
            return;
        }
        let items = edit::completions(&tab.text, &prefix, tab.lang.keywords(), 50);
        if items.is_empty() {
            self.completion = None;
            if force {
                self.set_status("Geen suggesties", false);
            }
        } else {
            let sel = self.completion.as_ref().map(|c| c.sel.min(items.len() - 1)).unwrap_or(0);
            self.completion = Some(Completion { items, sel, start });
        }
    }

    fn open_completion(&mut self, ctx: &egui::Context) {
        self.refresh_completion(ctx, true);
        self.focus_editor = true;
    }

    fn accept_completion(&mut self, ctx: &egui::Context, i: usize) {
        let Some(c) = self.completion.take() else { return };
        let Some(item) = c.items.get(i).cloned() else { return };
        if self.tabs.is_empty() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        let id = tab.editor_id();
        let cursor = get_sel(ctx, id).map(|s| s.1).unwrap_or(tab.sel.1);
        if cursor < c.start {
            return;
        }
        let (b0, b1) = (edit::byte_at(&tab.text, c.start), edit::byte_at(&tab.text, cursor));
        tab.text.replace_range(b0..b1, &item);
        let nc = c.start + item.chars().count();
        tab.dirty = true;
        tab.rev += 1;
        tab.sel = (nc, nc);
        set_sel(ctx, id, nc, nc);
        self.focus_editor = true;
    }

    fn find_step(&mut self, ctx: &egui::Context, forward: bool) {
        if self.tabs.is_empty() || self.find.query.is_empty() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        let (a, b) = get_sel(ctx, tab.editor_id()).unwrap_or(tab.sel);
        let (lo, hi) = (a.min(b), a.max(b));
        let m = edit::find_all(&tab.text, &self.find.query, self.find.case);
        if m.is_empty() {
            self.set_status(format!("‘{}’ niet gevonden", self.find.query), true);
            return;
        }
        let lo_b = edit::byte_at(&tab.text, lo);
        let hi_b = edit::byte_at(&tab.text, hi);
        let pick = if forward {
            m.iter().find(|r| r.0 >= hi_b && !(r.0 == lo_b && r.1 == hi_b)).or(m.first())
        } else {
            m.iter().rev().find(|r| r.1 <= lo_b).or(m.last())
        };
        if let Some(&(x, y)) = pick {
            let (cx, cy) = (edit::char_at(&tab.text, x), edit::char_at(&tab.text, y));
            tab.pending_sel = Some((cx, cy));
            tab.sel = (cx, cy);
            tab.scroll_line = Some(edit::line_col(&tab.text, cx).0);
        }
    }

    fn replace_one(&mut self, ctx: &egui::Context) {
        if self.tabs.is_empty() || self.find.query.is_empty() {
            return;
        }
        {
            let tab = &mut self.tabs[self.active];
            if tab.read_only {
                return;
            }
            let (a, b) = get_sel(ctx, tab.editor_id()).unwrap_or(tab.sel);
            let (lo, hi) = (a.min(b), a.max(b));
            let (b0, b1) = (edit::byte_at(&tab.text, lo), edit::byte_at(&tab.text, hi));
            let selected = &tab.text[b0..b1];
            let is_match = if self.find.case {
                selected == self.find.query
            } else {
                selected.eq_ignore_ascii_case(&self.find.query)
            };
            if is_match {
                tab.text.replace_range(b0..b1, &self.find.rep);
                let c = lo + self.find.rep.chars().count();
                tab.sel = (c, c);
                set_sel(ctx, tab.editor_id(), c, c);
                tab.dirty = true;
                tab.rev += 1;
            }
        }
        self.find_step(ctx, true);
    }

    fn replace_all(&mut self) {
        if self.tabs.is_empty() || self.find.query.is_empty() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        if tab.read_only {
            return;
        }
        let m = edit::find_all(&tab.text, &self.find.query, self.find.case);
        if m.is_empty() {
            return;
        }
        let mut out = String::with_capacity(tab.text.len());
        let mut last = 0;
        for (a, b) in &m {
            out.push_str(&tab.text[last..*a]);
            out.push_str(&self.find.rep);
            last = *b;
        }
        out.push_str(&tab.text[last..]);
        tab.text = out;
        tab.dirty = true;
        tab.rev += 1;
        let n = m.len();
        self.set_status(format!("{n} vervanging(en)"), false);
    }

    // ─────────── Palette (Overal zoeken) ───────────

    fn open_palette(&mut self, prefix: &str) {
        self.palette.open = true;
        self.palette.query = prefix.to_string();
        self.palette.last_query = None;
        self.palette.sel = 0;
        self.palette.focus = true;
        self.completion = None;
    }

    fn palette_refresh(&mut self) {
        let q = self.palette.query.trim().to_string();
        if self.palette.last_query.as_deref() == Some(q.as_str()) {
            return;
        }
        self.palette.last_query = Some(q.clone());
        self.palette.sel = 0;
        self.palette.scroll = true;
        let mut items: Vec<PItem> = Vec::new();
        let root = self.root.clone();
        let rel = |p: &Path| -> String {
            match &root {
                Some(r) => project::rel(r, p),
                None => p.display().to_string(),
            }
        };
        let action_item = |a: Action| PItem {
            label: a.label().trim_end_matches('…').to_string(),
            detail: a.shortcut().to_string(),
            badge: "›",
            color: ACCENT2,
            target: PTarget::Action(a),
        };
        let file_item = |p: &Path| {
            let l = Lang::from_path(p);
            PItem {
                label: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                detail: rel(p),
                badge: "",
                color: lang_color(l),
                target: PTarget::File(p.to_path_buf()),
            }
        };
        let symbols: Vec<Symbol> = self
            .tabs
            .get(self.active)
            .map(|t| structure::outline(&t.text, t.lang))
            .unwrap_or_default();
        let sym_item = |s: &Symbol| PItem {
            label: s.name.clone(),
            detail: format!("regel {}", s.line + 1),
            badge: s.kind.badge(),
            color: FUNCTION,
            target: PTarget::Line(s.line, 0),
        };

        if let Some(rest) = q.strip_prefix('>') {
            let rest = rest.trim();
            let mut v: Vec<(i64, Action)> = ALL_ACTIONS
                .iter()
                .filter_map(|a| project::fuzzy_score(rest, a.label()).map(|s| (s, *a)))
                .collect();
            v.sort_by(|a, b| b.0.cmp(&a.0));
            items.extend(v.into_iter().map(|(_, a)| action_item(a)));
        } else if let Some(rest) = q.strip_prefix('@') {
            let rest = rest.trim();
            let mut v: Vec<(i64, &Symbol)> = symbols
                .iter()
                .filter_map(|s| project::fuzzy_score(rest, &s.name).map(|x| (x, s)))
                .collect();
            if !rest.is_empty() {
                v.sort_by(|a, b| b.0.cmp(&a.0));
            }
            items.extend(v.into_iter().take(200).map(|(_, s)| sym_item(s)));
        } else if let Some(rest) = q.strip_prefix(':') {
            let mut parts = rest.trim().split(':');
            if let Some(Ok(l)) = parts.next().map(|x| x.trim().parse::<usize>()) {
                let c = parts.next().and_then(|x| x.trim().parse::<usize>().ok()).unwrap_or(1);
                items.push(PItem {
                    label: format!("Ga naar regel {l}, kolom {c}"),
                    detail: String::new(),
                    badge: ":",
                    color: ACCENT,
                    target: PTarget::Line(l.saturating_sub(1), c.saturating_sub(1)),
                });
            }
        } else if q.is_empty() {
            for p in self.persist.recent_files.iter().filter(|p| p.is_file()).take(20) {
                items.push(file_item(p));
            }
            for a in [Action::OpenFolder, Action::FindInFiles, Action::Settings] {
                items.push(action_item(a));
            }
        } else {
            let mut v: Vec<(i64, usize)> = self
                .index
                .iter()
                .enumerate()
                .filter_map(|(i, p)| project::fuzzy_score(&q, &rel(p)).map(|s| (s, i)))
                .collect();
            v.sort_by(|a, b| b.0.cmp(&a.0));
            // open bestanden buiten project
            for t in &self.tabs {
                if let Some(p) = &t.path {
                    if !self.index.contains(p) {
                        if let Some(s) = project::fuzzy_score(&q, &p.display().to_string()) {
                            if s > 0 {
                                items.push(file_item(p));
                            }
                        }
                    }
                }
            }
            items.extend(v.iter().take(40).map(|(_, i)| file_item(&self.index[*i])));
            let mut sv: Vec<(i64, &Symbol)> = symbols
                .iter()
                .filter_map(|s| project::fuzzy_score(&q, &s.name).map(|x| (x, s)))
                .collect();
            sv.sort_by(|a, b| b.0.cmp(&a.0));
            items.extend(sv.into_iter().take(8).map(|(_, s)| sym_item(s)));
            let mut av: Vec<(i64, Action)> = ALL_ACTIONS
                .iter()
                .filter_map(|a| project::fuzzy_score(&q, a.label()).map(|s| (s, *a)))
                .filter(|(s, _)| *s > 10)
                .collect();
            av.sort_by(|a, b| b.0.cmp(&a.0));
            items.extend(av.into_iter().take(6).map(|(_, a)| action_item(a)));
        }
        self.palette.items = items;
    }

    fn palette_ui(&mut self, ctx: &egui::Context) {
        if !self.palette.open {
            return;
        }
        let (down, up, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if esc {
            self.palette.open = false;
            self.focus_editor = true;
            return;
        }
        self.palette_refresh();
        let n = self.palette.items.len();
        if down && n > 0 {
            self.palette.sel = (self.palette.sel + 1) % n;
            self.palette.scroll = true;
        }
        if up && n > 0 {
            self.palette.sel = (self.palette.sel + n - 1) % n;
            self.palette.scroll = true;
        }
        let mut chosen: Option<usize> = if enter && n > 0 { Some(self.palette.sel) } else { None };
        let items = self.palette.items.clone();
        let sel = self.palette.sel;
        let scroll = std::mem::take(&mut self.palette.scroll);
        let focus = std::mem::take(&mut self.palette.focus);
        let indexing = self.index_rx.is_some();
        let resp = egui::Window::new("Overal zoeken")
            .id(Id::new("suos_palette"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 70.0))
            .default_width(660.0)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(PANEL)
                    .inner_margin(Margin::same(10.0))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(0x55, 0x58, 0x5A))),
            )
            .show(ctx, |ui| {
                ui.set_width(660.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Overal zoeken").strong().color(Color32::WHITE));
                    ui.label(
                        RichText::new("bestanden · >acties · @symbolen · :regel")
                            .small()
                            .color(TEXT_DIM),
                    );
                    if indexing {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.spinner();
                            ui.label(RichText::new("indexeren…").small().color(TEXT_DIM));
                        });
                    }
                });
                ui.add_space(4.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.palette.query)
                        .hint_text("Typ om te zoeken…")
                        .font(FontId::proportional(16.0))
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8.0, 6.0)),
                );
                if focus {
                    r.request_focus();
                    // cursor achteraan zetten
                    let len = self.palette.query.chars().count();
                    set_sel(ui.ctx(), r.id, len, len);
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(440.0).auto_shrink([false, true]).show(ui, |ui| {
                    if items.is_empty() {
                        ui.add_space(12.0);
                        ui.label(RichText::new("Niets gevonden").color(TEXT_DIM));
                        ui.add_space(12.0);
                    }
                    for (i, it) in items.iter().enumerate() {
                        let h = 26.0;
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                        let p = ui.painter();
                        if i == sel {
                            p.rect_filled(rect, 4.0, SELECTION);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 4.0, Color32::from_rgb(0x46, 0x4A, 0x4D));
                        }
                        let ic = pos2(rect.left() + 14.0, rect.center().y);
                        if it.badge.is_empty() {
                            p.rect_filled(Rect::from_center_size(ic, vec2(9.0, 11.0)), 1.5, it.color);
                        } else {
                            p.text(ic, Align2::CENTER_CENTER, it.badge, FontId::monospace(12.0), it.color);
                        }
                        let g = p.layout_no_wrap(it.label.clone(), FontId::proportional(14.0), Color32::WHITE);
                        let lw = g.size().x;
                        p.galley(pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
                        p.text(
                            pos2(rect.left() + 40.0 + lw, rect.center().y),
                            Align2::LEFT_CENTER,
                            &it.detail,
                            FontId::proportional(12.0),
                            TEXT_DIM,
                        );
                        if resp.clicked() {
                            chosen = Some(i);
                        }
                        if i == sel && scroll {
                            resp.scroll_to_me(None);
                        }
                    }
                });
            });
        if let Some(r) = &resp {
            if r.response.clicked_elsewhere() && chosen.is_none() {
                self.palette.open = false;
            }
        }
        if let Some(i) = chosen {
            self.palette.open = false;
            if let Some(it) = items.get(i) {
                match it.target.clone() {
                    PTarget::File(p) => self.open_file(&p, None),
                    PTarget::Action(a) => self.pending.push(a),
                    PTarget::Line(l, c) => {
                        if let Some(t) = self.tabs.get_mut(self.active) {
                            let ci = edit::char_of_line_col(&t.text, l, c);
                            t.pending_sel = Some((ci, ci));
                            t.scroll_line = Some(l);
                            self.focus_editor = true;
                        }
                    }
                }
            }
        }
    }

    // ─────────── Sneltoetsen ───────────

    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Shift Shift → Overal zoeken
        let (shift, other) = ctx.input(|i| {
            (
                i.modifiers.shift && !i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.command,
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_))
                }) || i.pointer.any_pressed(),
            )
        });
        let now = ctx.input(|i| i.time);
        if shift {
            if !self.shift_down {
                self.shift_down = true;
                self.shift_dirty = false;
            }
            if other {
                self.shift_dirty = true;
            }
        } else if self.shift_down {
            self.shift_down = false;
            if !self.shift_dirty {
                if now - self.last_shift_tap < 0.45 {
                    self.open_palette("");
                    self.last_shift_tap = -10.0;
                } else {
                    self.last_shift_tap = now;
                }
            }
        }

        let ctrl = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let ca = Modifiers::COMMAND | Modifiers::ALT;
        let alt = Modifiers::ALT;
        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));

        // Editor-specifiek (alleen met focus in de editor)
        let editor_focused = self
            .tabs
            .get(self.active)
            .map(|t| ctx.memory(|m| m.has_focus(t.editor_id())))
            .unwrap_or(false);
        if editor_focused && !self.palette.open {
            if self.completion.is_some() {
                let n = self.completion.as_ref().map(|c| c.items.len()).unwrap_or(0);
                if k(Modifiers::NONE, Key::ArrowDown) {
                    if let Some(c) = &mut self.completion {
                        c.sel = (c.sel + 1) % n.max(1);
                    }
                } else if k(Modifiers::NONE, Key::ArrowUp) {
                    if let Some(c) = &mut self.completion {
                        c.sel = (c.sel + n.max(1) - 1) % n.max(1);
                    }
                } else if k(Modifiers::NONE, Key::Escape) {
                    self.completion = None;
                } else if k(Modifiers::NONE, Key::Enter) || k(Modifiers::NONE, Key::Tab) {
                    let i = self.completion.as_ref().map(|c| c.sel).unwrap_or(0);
                    self.accept_completion(ctx, i);
                }
            }
            if k(Modifiers::NONE, Key::Escape) {
                if self.find.open {
                    self.find.open = false;
                }
            }
            if k(ctrl, Key::D) {
                self.editor_op(ctx, Op::Duplicate);
            } else if k(ctrl, Key::Y) {
                self.editor_op(ctx, Op::DeleteLine);
            } else if k(ctrl, Key::Slash) {
                self.editor_op(ctx, Op::Comment);
            } else if k(ctrl, Key::Space) {
                self.open_completion(ctx);
            } else if k(Modifiers::SHIFT, Key::Tab) {
                self.editor_op(ctx, Op::Outdent);
            } else if k(Modifiers::NONE, Key::Tab) {
                self.editor_op(ctx, Op::Indent);
            } else if k(Modifiers::NONE, Key::Enter) {
                self.editor_op(ctx, Op::Newline);
            }
        }

        // Globaal (meest specifieke combinaties eerst)
        let a = if k(cs, Key::F) {
            Some(Action::FindInFiles)
        } else if k(cs, Key::R) {
            Some(Action::ReplaceInFiles)
        } else if k(cs, Key::A) {
            Some(Action::FindAction)
        } else if k(cs, Key::N) {
            Some(Action::SearchEverywhere)
        } else if k(cs, Key::S) {
            Some(Action::SaveAll)
        } else if k(cs, Key::O) {
            Some(Action::OpenFolder)
        } else if k(cs, Key::Tab) {
            Some(Action::PrevTab)
        } else if k(ca, Key::S) {
            Some(Action::Settings)
        } else if k(ca, Key::N) {
            Some(Action::NewFile)
        } else if k(ctrl, Key::S) {
            Some(Action::Save)
        } else if k(ctrl, Key::O) {
            Some(Action::OpenFile)
        } else if k(ctrl, Key::N) {
            Some(Action::SearchEverywhere)
        } else if k(ctrl, Key::F) {
            Some(Action::Find)
        } else if k(ctrl, Key::R) || k(ctrl, Key::H) {
            Some(Action::Replace)
        } else if k(ctrl, Key::G) {
            Some(Action::GotoLine)
        } else if k(ctrl, Key::E) || k(ctrl, Key::P) {
            Some(Action::RecentFiles)
        } else if k(ctrl, Key::W) || k(ctrl, Key::F4) {
            Some(Action::CloseTab)
        } else if k(ctrl, Key::Tab) {
            Some(Action::NextTab)
        } else if k(ctrl, Key::F12) {
            Some(Action::FileStructure)
        } else if k(ctrl, Key::F2) {
            Some(Action::StopRun)
        } else if k(ctrl, Key::Plus) || k(ctrl, Key::Equals) {
            Some(Action::ZoomIn)
        } else if k(ctrl, Key::Minus) {
            Some(Action::ZoomOut)
        } else if k(ctrl, Key::Num0) {
            Some(Action::ZoomReset)
        } else if k(Modifiers::SHIFT, Key::F10) {
            Some(Action::RunFile)
        } else if k(alt, Key::F12) {
            Some(Action::ToggleTerminal)
        } else if k(alt, Key::Num1) {
            Some(Action::ToggleProject)
        } else if k(alt, Key::Num7) {
            Some(Action::ToggleStructure)
        } else if k(alt, Key::ArrowRight) {
            Some(Action::NextTab)
        } else if k(alt, Key::ArrowLeft) {
            Some(Action::PrevTab)
        } else if k(Modifiers::NONE, Key::F1) {
            Some(Action::Shortcuts)
        } else {
            None
        };
        if let Some(a) = a {
            self.run_action(ctx, a);
        }

        // Ctrl + scrollwiel → lettergrootte
        let zoom = ctx.input(|i| i.zoom_delta());
        if (zoom - 1.0).abs() > 0.001 {
            self.persist.font_size = (self.persist.font_size * zoom).clamp(8.0, 40.0);
        }
    }

    // ─────────── Achtergrondtaken ───────────

    fn poll(&mut self) {
        if let Some(rx) = &self.index_rx {
            if let Ok(v) = rx.try_recv() {
                let n = v.len();
                self.index = v;
                self.index_rx = None;
                self.set_status(format!("{n} bestanden geïndexeerd"), false);
            }
        }
        if let Some(rx) = &self.fif.rx {
            if let Ok(v) = rx.try_recv() {
                self.fif.results = v;
                self.fif.rx = None;
            }
        }
        let mut done = false;
        if let Some(job) = &self.term.job {
            while let Ok(m) = job.rx.try_recv() {
                match m {
                    terminal::Msg::Out(s) => self.term.lines.push((s, TLine::Out)),
                    terminal::Msg::Err(s) => self.term.lines.push((s, TLine::Err)),
                    terminal::Msg::Done(code) => {
                        let c = code.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
                        self.term.lines.push((format!("Proces beëindigd met exitcode {c}"), TLine::Info));
                        done = true;
                    }
                }
            }
        }
        if done {
            self.term.job = None;
        }
        if self.term.lines.len() > 10_000 {
            let cut = self.term.lines.len() - 10_000;
            self.term.lines.drain(0..cut);
        }
        if self.tree_refreshed.elapsed() > Duration::from_secs(3) {
            self.tree_cache.clear();
            self.tree_refreshed = Instant::now();
        }
    }

    // ─────────── UI: menu ───────────

    fn menu_items(&mut self, ui: &mut egui::Ui, items: &[Option<Action>]) {
        for it in items {
            match it {
                None => {
                    ui.separator();
                }
                Some(a) => {
                    let b = egui::Button::new(a.label()).shortcut_text(a.shortcut());
                    if ui.add(b).clicked() {
                        self.pending.push(*a);
                        ui.close_menu();
                    }
                }
            }
        }
    }

    fn menu_ui(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::symmetric(6.0, 3.0)))
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.label(RichText::new("SuosStorm").strong().color(ACCENT));
                    ui.add_space(6.0);
                    ui.menu_button("Bestand", |ui| {
                        self.menu_items(
                            ui,
                            &[Some(Action::NewFile), Some(Action::OpenFile), Some(Action::OpenFolder)],
                        );
                        ui.menu_button("Recente projecten", |ui| {
                            let rec = self.persist.recent_projects.clone();
                            if rec.is_empty() {
                                ui.label(RichText::new("Nog geen projecten").color(TEXT_DIM));
                            }
                            for p in rec {
                                if ui.button(p.display().to_string()).clicked() {
                                    self.pending_project = Some(p);
                                    ui.close_menu();
                                }
                            }
                        });
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::CloseProject),
                                None,
                                Some(Action::Save),
                                Some(Action::SaveAs),
                                Some(Action::SaveAll),
                                None,
                                Some(Action::CloseTab),
                                Some(Action::CloseAll),
                                None,
                                Some(Action::Settings),
                                None,
                                Some(Action::Quit),
                            ],
                        );
                    });
                    ui.menu_button("Bewerken", |ui| {
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::Find),
                                Some(Action::Replace),
                                Some(Action::FindInFiles),
                                Some(Action::ReplaceInFiles),
                                None,
                                Some(Action::DuplicateLine),
                                Some(Action::DeleteLine),
                                Some(Action::ToggleComment),
                                Some(Action::Complete),
                            ],
                        );
                    });
                    ui.menu_button("Navigeren", |ui| {
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::SearchEverywhere),
                                Some(Action::FindAction),
                                Some(Action::FileStructure),
                                Some(Action::RecentFiles),
                                Some(Action::GotoLine),
                                None,
                                Some(Action::NextTab),
                                Some(Action::PrevTab),
                            ],
                        );
                    });
                    ui.menu_button("Beeld", |ui| {
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::ToggleProject),
                                Some(Action::ToggleStructure),
                                Some(Action::ToggleTerminal),
                                None,
                                Some(Action::ZoomIn),
                                Some(Action::ZoomOut),
                                Some(Action::ZoomReset),
                                None,
                                Some(Action::RefreshProject),
                            ],
                        );
                    });
                    ui.menu_button("Uitvoeren", |ui| {
                        self.menu_items(
                            ui,
                            &[Some(Action::RunFile), Some(Action::StopRun), None, Some(Action::PhpServer)],
                        );
                    });
                    ui.menu_button("Help", |ui| {
                        self.menu_items(ui, &[Some(Action::Shortcuts), Some(Action::About)]);
                    });

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let running = self.term.job.is_some();
                        if running {
                            if ui
                                .add(egui::Button::new(RichText::new("⏹ Stop").color(ERR)))
                                .on_hover_text("Ctrl+F2")
                                .clicked()
                            {
                                self.pending.push(Action::StopRun);
                            }
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("▶ Uitvoeren").color(OK)))
                            .on_hover_text("Huidig bestand uitvoeren (Shift+F10)")
                            .clicked()
                        {
                            self.pending.push(Action::RunFile);
                        }
                        if ui
                            .button("Zoeken")
                            .on_hover_text("Overal zoeken (Shift Shift)")
                            .clicked()
                        {
                            self.pending.push(Action::SearchEverywhere);
                        }
                    });
                });
            });
    }

    // ─────────── UI: statusbalk ───────────

    fn status_ui(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(24.0)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::symmetric(8.0, 3.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let msg = match &self.status {
                        Some((m, t, e)) if t.elapsed() < Duration::from_secs(6) => {
                            Some((m.clone(), *e))
                        }
                        _ => None,
                    };
                    if let Some((m, e)) = msg {
                        ui.label(RichText::new(m).small().color(if e { ERR } else { TEXT }));
                    } else if let Some(r) = &self.root {
                        ui.label(RichText::new(r.display().to_string()).small().color(TEXT_DIM));
                    }
                    if self.index_rx.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("Indexeren…").small().color(TEXT_DIM));
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if let Some(t) = self.tabs.get(self.active) {
                            let (l, c) = edit::line_col(&t.text, t.sel.1);
                            let sel_len = t.sel.0.abs_diff(t.sel.1);
                            let small = |s: String| RichText::new(s).small().color(TEXT);
                            if t.read_only {
                                ui.label(RichText::new("Alleen-lezen").small().color(ERR));
                            }
                            ui.label(small(if self.persist.use_tabs {
                                "Tabs".into()
                            } else {
                                format!("{} spaties", self.persist.indent)
                            }));
                            ui.label(small(if t.bom { "UTF-8 BOM".into() } else { "UTF-8".into() }));
                            ui.label(small(if t.crlf { "CRLF".into() } else { "LF".into() }));
                            ui.label(small(t.lang.name().into()));
                            if sel_len > 0 {
                                ui.label(small(format!("{l1}:{c1} ({sel_len} tekens)", l1 = l + 1, c1 = c + 1)));
                            } else {
                                ui.label(small(format!("{}:{}", l + 1, c + 1)));
                            }
                        }
                    });
                });
            });
    }

    // ─────────── UI: projectboom ───────────

    fn project_ui(&mut self, ctx: &egui::Context) {
        if !self.persist.show_project {
            return;
        }
        egui::SidePanel::left("project")
            .resizable(true)
            .default_width(270.0)
            .width_range(160.0..=600.0)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::symmetric(0.0, 4.0)))
            .show(ctx, |ui| {
                let mut acts: Vec<TreeAct> = Vec::new();
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Project").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        if self.root.is_some() {
                            if ui.small_button("🔄").on_hover_text("Vernieuwen").clicked() {
                                self.pending.push(Action::RefreshProject);
                            }
                            if ui.small_button("−").on_hover_text("Alles inklappen").clicked() {
                                self.expanded.clear();
                            }
                            if ui.small_button("+").on_hover_text("Nieuw bestand").clicked() {
                                self.pending.push(Action::NewFile);
                            }
                        }
                    });
                });
                ui.add_space(2.0);
                let Some(root) = self.root.clone() else {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Geen project geopend").color(TEXT_DIM));
                        ui.add_space(8.0);
                        if ui.button("Map openen…").clicked() {
                            self.pending.push(Action::OpenFolder);
                        }
                    });
                    return;
                };
                egui::ScrollArea::both()
                    .id_source("tree_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        // root-rij
                        let name = root
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| root.display().to_string());
                        let root_open = !self.expanded.contains(&root.join("\u{0}collapsed"));
                        let r = self.tree_row(ui, &root, &name, true, 0, root_open, false);
                        if r.clicked() {
                            let key = root.join("\u{0}collapsed");
                            if root_open {
                                self.expanded.insert(key);
                            } else {
                                self.expanded.remove(&key);
                            }
                        }
                        Self::tree_context(&r, &root, true, &mut acts);
                        if root_open {
                            self.tree_dir(ui, &root, 1, &mut acts);
                        }
                    });
                for a in acts {
                    self.apply_tree_act(ctx, a);
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn tree_row(
        &self,
        ui: &mut egui::Ui,
        path: &Path,
        name: &str,
        is_dir: bool,
        depth: usize,
        open: bool,
        dim: bool,
    ) -> egui::Response {
        let h = 22.0;
        let w = ui.available_width().max(200.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        let p = ui.painter();
        let selected = self.tree_sel.as_deref() == Some(path);
        let is_active = self
            .tabs
            .get(self.active)
            .and_then(|t| t.path.as_deref())
            .map(|ap| ap == path)
            .unwrap_or(false);
        if selected {
            p.rect_filled(rect, 0.0, Color32::from_rgb(0x0D, 0x29, 0x3E));
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, Color32::from_rgb(0x45, 0x49, 0x4A));
        }
        let x = rect.left() + 8.0 + depth as f32 * 16.0;
        let cy = rect.center().y;
        if is_dir {
            paint_chevron(p, pos2(x + 4.0, cy), open, TEXT_DIM);
            paint_folder_icon(p, pos2(x + 18.0, cy), dim);
        } else {
            paint_file_icon(p, pos2(x + 18.0, cy), Lang::from_path(path));
        }
        let dirty = self.tabs.iter().any(|t| t.dirty && t.path.as_deref() == Some(path));
        let col = if dim {
            TEXT_DIM
        } else if dirty {
            ACCENT
        } else if is_active {
            Color32::WHITE
        } else {
            TEXT
        };
        p.text(pos2(x + 30.0, cy), Align2::LEFT_CENTER, name, FontId::proportional(13.5), col);
        resp
    }

    fn tree_context(r: &egui::Response, path: &Path, is_dir: bool, acts: &mut Vec<TreeAct>) {
        r.context_menu(|ui| {
            let dir = if is_dir {
                path.to_path_buf()
            } else {
                path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
            };
            if ui.button("Nieuw bestand…").clicked() {
                acts.push(TreeAct::NewFile(dir.clone()));
                ui.close_menu();
            }
            if ui.button("Nieuwe map…").clicked() {
                acts.push(TreeAct::NewDir(dir.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Naam wijzigen…").clicked() {
                acts.push(TreeAct::Rename(path.to_path_buf()));
                ui.close_menu();
            }
            if ui.button("Verwijderen…").clicked() {
                acts.push(TreeAct::Delete(path.to_path_buf()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Pad kopiëren").clicked() {
                acts.push(TreeAct::CopyPath(path.to_path_buf()));
                ui.close_menu();
            }
            if ui.button("Tonen in Verkenner").clicked() {
                acts.push(TreeAct::Reveal(path.to_path_buf()));
                ui.close_menu();
            }
            if ui.button("Terminal hier openen").clicked() {
                acts.push(TreeAct::TermHere(dir));
                ui.close_menu();
            }
        });
    }

    fn tree_dir(&mut self, ui: &mut egui::Ui, dir: &Path, depth: usize, acts: &mut Vec<TreeAct>) {
        let entries = self
            .tree_cache
            .entry(dir.to_path_buf())
            .or_insert_with(|| project::list_dir(dir))
            .clone();
        if entries.is_empty() && depth > 0 {
            return;
        }
        for e in entries {
            let open = e.is_dir && self.expanded.contains(&e.path);
            let dim = e.is_dir && project::is_ignored(&e.name);
            let r = self.tree_row(ui, &e.path, &e.name, e.is_dir, depth, open, dim);
            if r.clicked() {
                if e.is_dir {
                    acts.push(TreeAct::Toggle(e.path.clone()));
                } else {
                    acts.push(TreeAct::Open(e.path.clone()));
                }
            }
            Self::tree_context(&r, &e.path, e.is_dir, acts);
            if open {
                self.tree_dir(ui, &e.path, depth + 1, acts);
            }
        }
    }

    fn apply_tree_act(&mut self, ctx: &egui::Context, a: TreeAct) {
        match a {
            TreeAct::Open(p) => self.open_file(&p, None),
            TreeAct::Toggle(p) => {
                self.tree_sel = Some(p.clone());
                if !self.expanded.remove(&p) {
                    self.expanded.insert(p);
                }
            }
            TreeAct::NewFile(dir) => {
                self.dialog = Some(Dialog::NewEntry { dir, name: String::new(), is_dir: false, focus: true })
            }
            TreeAct::NewDir(dir) => {
                self.dialog = Some(Dialog::NewEntry { dir, name: String::new(), is_dir: true, focus: true })
            }
            TreeAct::Rename(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialog = Some(Dialog::Rename { path: p, name, focus: true });
            }
            TreeAct::Delete(p) => self.dialog = Some(Dialog::Delete { path: p }),
            TreeAct::CopyPath(p) => {
                ctx.output_mut(|o| o.copied_text = p.display().to_string());
                self.set_status("Pad gekopieerd", false);
            }
            TreeAct::Reveal(p) => reveal_in_explorer(&p),
            TreeAct::TermHere(d) => {
                self.term.cwd = d;
                self.persist.show_bottom = true;
                self.bottom = Bottom::Terminal;
                self.term.focus = true;
            }
        }
    }

    // ─────────── UI: structuur ───────────

    fn structure_ui(&mut self, ctx: &egui::Context) {
        if !self.persist.show_structure {
            return;
        }
        egui::SidePanel::right("structure")
            .resizable(true)
            .default_width(230.0)
            .width_range(140.0..=500.0)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(Margin::symmetric(0.0, 4.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Structuur").strong().color(Color32::WHITE));
                });
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.structure_filter)
                            .hint_text("Filter…")
                            .desired_width(ui.available_width() - 8.0),
                    );
                });
                ui.add_space(4.0);
                let Some(tab) = self.tabs.get_mut(self.active) else {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Geen bestand open").color(TEXT_DIM)));
                    return;
                };
                let stale = tab.outline.as_ref().map(|o| o.0 != tab.rev).unwrap_or(true);
                if stale {
                    let o = if tab.text.len() < 4_000_000 {
                        structure::outline(&tab.text, tab.lang)
                    } else {
                        Vec::new()
                    };
                    tab.outline = Some((tab.rev, o));
                }
                let syms = tab.outline.as_ref().map(|o| o.1.clone()).unwrap_or_default();
                let cur_line = edit::line_col(&tab.text, tab.sel.1).0;
                let current = syms.iter().rposition(|s| s.line <= cur_line);
                let filter = self.structure_filter.to_lowercase();
                let mut goto: Option<usize> = None;
                egui::ScrollArea::vertical().id_source("structure_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if syms.is_empty() {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Geen structuur gevonden").color(TEXT_DIM))
                        });
                    }
                    for (i, s) in syms.iter().enumerate() {
                        if !filter.is_empty() && !s.name.to_lowercase().contains(&filter) {
                            continue;
                        }
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                        let p = ui.painter();
                        if Some(i) == current {
                            p.rect_filled(rect, 0.0, Color32::from_rgb(0x0D, 0x29, 0x3E));
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, Color32::from_rgb(0x45, 0x49, 0x4A));
                        }
                        let x = rect.left() + 10.0 + s.depth as f32 * 14.0;
                        let col = match s.kind {
                            structure::SymKind::Method | structure::SymKind::Function => FUNCTION,
                            structure::SymKind::Heading => ACCENT,
                            structure::SymKind::Selector => TAG,
                            _ => TYPE,
                        };
                        let c = pos2(x + 7.0, rect.center().y);
                        p.circle_filled(c, 7.0, col.gamma_multiply(0.25));
                        p.text(c, Align2::CENTER_CENTER, s.kind.badge(), FontId::monospace(10.0), col);
                        p.text(
                            pos2(x + 20.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &s.name,
                            FontId::proportional(13.0),
                            TEXT,
                        );
                        if resp.clicked() {
                            goto = Some(s.line);
                        }
                    }
                });
                if let Some(l) = goto {
                    let ci = edit::char_of_line_col(&tab.text, l, 0);
                    tab.pending_sel = Some((ci, ci));
                    tab.scroll_line = Some(l);
                    self.focus_editor = true;
                }
            });
    }

    // ─────────── UI: onderpaneel ───────────

    fn bottom_ui(&mut self, ctx: &egui::Context) {
        if !self.persist.show_bottom {
            return;
        }
        egui::TopBottomPanel::bottom("bottom")
            .resizable(true)
            .default_height(220.0)
            .height_range(100.0..=700.0)
            .frame(egui::Frame::none().fill(EDITOR_BG).inner_margin(Margin::same(0.0)))
            .show(ctx, |ui| {
                egui::Frame::none().fill(PANEL).inner_margin(Margin::symmetric(6.0, 2.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.bottom, Bottom::Terminal, "Terminal");
                        ui.selectable_value(&mut self.bottom, Bottom::Find, "Zoeken in bestanden");
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text("Verbergen").clicked() {
                                self.persist.show_bottom = false;
                            }
                            if self.bottom == Bottom::Terminal {
                                if ui.small_button("Wissen").clicked() {
                                    self.term.lines.clear();
                                }
                                if self.term.job.is_some() && ui.small_button("Stop").clicked() {
                                    self.pending.push(Action::StopRun);
                                }
                            }
                        });
                    });
                });
                match self.bottom {
                    Bottom::Terminal => self.terminal_ui(ui),
                    Bottom::Find => self.fif_ui(ui),
                }
            });
    }

    fn terminal_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let font = FontId::monospace((self.persist.font_size - 1.0).max(9.0));
        let row_h = ui.fonts(|f| f.row_height(&font));
        let input_h = row_h + 14.0;
        let avail = (ui.available_height() - input_h).max(row_h);
        egui::ScrollArea::both()
            .id_source("term_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height(avail)
            .show_rows(ui, row_h, self.term.lines.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (s, k) in &self.term.lines[range] {
                    let col = match k {
                        TLine::Cmd => ACCENT,
                        TLine::Out => TEXT,
                        TLine::Err => ERR,
                        TLine::Info => TEXT_DIM,
                    };
                    ui.add(
                        egui::Label::new(RichText::new(s).font(font.clone()).color(col))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
            });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let cwd = self.term.cwd.display().to_string();
            let short: String = if cwd.chars().count() > 40 {
                format!("…{}", cwd.chars().rev().take(38).collect::<Vec<_>>().into_iter().rev().collect::<String>())
            } else {
                cwd
            };
            ui.label(RichText::new(format!("{short}>")).font(font.clone()).color(ACCENT));
            let id = Id::new("term_input");
            let focused = ctx.memory(|m| m.has_focus(id));
            if focused && !self.term.history.is_empty() {
                let (up, down) = ctx.input_mut(|i| {
                    (
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    )
                });
                let n = self.term.history.len();
                if up {
                    let i = self.term.hist.map(|h| h.saturating_sub(1)).unwrap_or(n - 1);
                    self.term.hist = Some(i);
                    self.term.input = self.term.history[i].clone();
                }
                if down {
                    match self.term.hist {
                        Some(h) if h + 1 < n => {
                            self.term.hist = Some(h + 1);
                            self.term.input = self.term.history[h + 1].clone();
                        }
                        _ => {
                            self.term.hist = None;
                            self.term.input.clear();
                        }
                    }
                }
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.term.input)
                    .id(id)
                    .font(font.clone())
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text("commando…"),
            );
            if std::mem::take(&mut self.term.focus) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let cmd = std::mem::take(&mut self.term.input);
                self.term_run(cmd, &ctx);
                r.request_focus();
            }
        });
    }

    fn fif_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Frame::none().inner_margin(Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
            let mut run = false;
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.fif.query)
                        .hint_text("Zoeken in project…")
                        .desired_width(320.0),
                );
                if std::mem::take(&mut self.fif.focus) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    run = true;
                }
                ui.toggle_value(&mut self.fif.case, "Aa").on_hover_text("Hoofdlettergevoelig");
                if ui.button("Zoeken").clicked() {
                    run = true;
                }
                ui.toggle_value(&mut self.fif.show_replace, "Vervangen");
                if self.fif.rx.is_some() {
                    ui.spinner();
                } else if let Some(q) = &self.fif.searched {
                    let n = self.fif.results.len();
                    let files: HashSet<&PathBuf> = self.fif.results.iter().map(|h| &h.path).collect();
                    ui.label(
                        RichText::new(format!("{n} resultaten voor ‘{q}’ in {} bestanden", files.len()))
                            .small()
                            .color(TEXT_DIM),
                    );
                }
            });
            if self.fif.show_replace {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.fif.rep)
                            .hint_text("Vervangen door…")
                            .desired_width(320.0),
                    );
                    let can = !self.fif.query.is_empty() && self.root.is_some();
                    if ui
                        .add_enabled(can, egui::Button::new("Alles vervangen in project"))
                        .on_hover_text("Past bestanden op schijf direct aan. Niet-opgeslagen tabbladen worden overgeslagen.")
                        .clicked()
                    {
                        let dirty: HashSet<PathBuf> =
                            self.tabs.iter().filter(|t| t.dirty).filter_map(|t| t.path.clone()).collect();
                        let files: Vec<PathBuf> =
                            self.index.iter().filter(|p| !dirty.contains(*p)).cloned().collect();
                        let (nf, nr) =
                            project::replace_in_files(&files, &self.fif.query, &self.fif.rep, self.fif.case);
                        self.reload_clean_tabs();
                        self.set_status(format!("{nr} vervangingen in {nf} bestanden"), false);
                        run = true;
                    }
                });
            }
            if run && !self.fif.query.is_empty() {
                if let Some(root) = self.root.clone() {
                    let files = self.index.clone();
                    let q = self.fif.query.clone();
                    let case = self.fif.case;
                    let (tx, rx) = channel();
                    let rp = Self::repaint_fn(&ctx);
                    std::thread::spawn(move || {
                        let files = if files.is_empty() { project::index_files(&root, 300_000) } else { files };
                        let hits = project::search_in_files(&files, &q, case, 5000);
                        let _ = tx.send(hits);
                        rp();
                    });
                    self.fif.rx = Some(rx);
                    self.fif.searched = Some(self.fif.query.clone());
                } else {
                    self.set_status("Open eerst een projectmap", true);
                }
            }
        });
        let root = self.root.clone();
        let mut open: Option<(PathBuf, usize, usize)> = None;
        let row_h = 20.0;
        egui::ScrollArea::vertical()
            .id_source("fif_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, self.fif.results.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for h in &self.fif.results[range] {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(rect, 0.0, Color32::from_rgb(0x3A, 0x3D, 0x3F));
                    }
                    let rel = root.as_ref().map(|r| project::rel(r, &h.path)).unwrap_or_default();
                    let loc = format!("{rel}:{}", h.line + 1);
                    let g = p.layout_no_wrap(loc, FontId::proportional(12.5), ACCENT);
                    let w = g.size().x;
                    p.galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, ACCENT);
                    p.text(
                        pos2(rect.left() + 22.0 + w, rect.center().y),
                        Align2::LEFT_CENTER,
                        &h.text,
                        FontId::monospace(12.5),
                        TEXT,
                    );
                    if resp.clicked() {
                        open = Some((h.path.clone(), h.line, h.col));
                    }
                }
            });
        if let Some((p, l, c)) = open {
            self.open_file(&p, Some((l, c)));
            // zoekterm meteen markeren
            self.find.query = self.fif.query.clone();
            self.find.case = self.fif.case;
        }
    }

    // ─────────── UI: centraal (tabs + editor) ───────────

    fn central_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(EDITOR_BG))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if self.tabs.is_empty() {
                    self.welcome_ui(ui);
                    return;
                }
                self.tabbar_ui(ui);
                if self.find.open {
                    self.findbar_ui(ui);
                }
                self.editor_ui(ui);
            });
    }

    fn welcome_ui(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let avail = ui.available_size();
        ui.add_space((avail.y * 0.18).max(20.0));
        ui.vertical_centered(|ui| {
            // logo
            let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 14.0, ACCENT);
            let s = r.width() / 64.0;
            let bolt: Vec<Pos2> = [
                (38.0, 6.0), (15.0, 37.0), (30.0, 37.0), (24.0, 58.0), (49.0, 25.0), (34.0, 25.0),
                (42.0, 6.0),
            ]
            .iter()
            .map(|(x, y)| pos2(r.left() + x * s, r.top() + y * s))
            .collect();
            // niet-convex: als twee driehoeken + strook tekenen
            p.add(Shape::convex_polygon(vec![bolt[0], bolt[1], bolt[2], bolt[5], bolt[6]], Color32::WHITE, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![bolt[2], bolt[3], bolt[4], bolt[5]], Color32::WHITE, Stroke::NONE));
            ui.add_space(8.0);
            ui.label(RichText::new("SuosStorm").size(34.0).strong().color(Color32::WHITE));
            ui.label(RichText::new("Snel. Licht. Native.").size(15.0).color(TEXT_DIM));
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                let w = 3.0 * 150.0 + 2.0 * 6.0;
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                if ui.add_sized([150.0, 34.0], egui::Button::new("Map openen…")).clicked() {
                    self.pending.push(Action::OpenFolder);
                }
                if ui.add_sized([150.0, 34.0], egui::Button::new("Bestand openen…")).clicked() {
                    self.pending.push(Action::OpenFile);
                }
                if ui.add_sized([150.0, 34.0], egui::Button::new("Nieuw bestand")).clicked() {
                    self.pending.push(Action::NewFile);
                }
            });
            ui.add_space(22.0);
            let rec: Vec<PathBuf> =
                self.persist.recent_projects.iter().filter(|p| p.is_dir()).take(6).cloned().collect();
            if !rec.is_empty() {
                ui.label(RichText::new("Recente projecten").strong().color(TEXT));
                for p in rec {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{name}   {}", p.display())).color(ACCENT),
                        )
                        .sense(Sense::click()),
                    );
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        self.pending_project = Some(p);
                    }
                }
                ui.add_space(18.0);
            }
            let tips = [
                ("Overal zoeken", "Shift Shift"),
                ("Actie zoeken", "Ctrl+Shift+A"),
                ("Zoeken in bestanden", "Ctrl+Shift+F"),
                ("Terminal", "Alt+F12"),
                ("Bestand uitvoeren", "Shift+F10"),
            ];
            egui::Grid::new("tips").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                for (a, b) in tips {
                    ui.label(RichText::new(a).color(TEXT_DIM));
                    ui.label(RichText::new(b).color(ACCENT).monospace());
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Tip: sleep een map of bestand op dit venster om het te openen.").small().color(TEXT_DIM));
        });
    }

    fn tabbar_ui(&mut self, ui: &mut egui::Ui) {
        enum TA {
            Activate(usize),
            Close(usize),
            CloseOthers(usize),
            CopyPath(usize),
            Reveal(usize),
        }
        let mut acts: Vec<TA> = Vec::new();
        let h = 30.0;
        egui::Frame::none().fill(PANEL).show(ui, |ui| {
            ui.set_min_height(h);
            egui::ScrollArea::horizontal()
                .id_source("tabs_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (i, t) in self.tabs.iter().enumerate() {
                            let active = i == self.active;
                            let title = if t.dirty { format!("{} *", t.title()) } else { t.title() };
                            let font = FontId::proportional(13.0);
                            let col = if active { Color32::WHITE } else { TEXT };
                            let g = ui.painter().layout_no_wrap(title, font, col);
                            let w = g.size().x + 54.0;
                            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let p = ui.painter();
                            let hovered = resp.hovered();
                            let bg = if active {
                                EDITOR_BG
                            } else if hovered {
                                Color32::from_rgb(0x46, 0x4A, 0x4D)
                            } else {
                                PANEL
                            };
                            p.rect_filled(rect, 0.0, bg);
                            if active {
                                p.rect_filled(
                                    Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.5), rect.max),
                                    0.0,
                                    ACCENT,
                                );
                            }
                            p.line_segment(
                                [rect.right_top(), rect.right_bottom()],
                                Stroke::new(1.0, BORDER),
                            );
                            paint_file_icon(p, pos2(rect.left() + 14.0, rect.center().y), t.lang);
                            p.galley(pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0), g, col);
                            let xc = pos2(rect.right() - 15.0, rect.center().y);
                            let xr = Rect::from_center_size(xc, vec2(16.0, 16.0));
                            let over_x = ui
                                .ctx()
                                .pointer_hover_pos()
                                .map(|pp| xr.contains(pp))
                                .unwrap_or(false);
                            if over_x {
                                p.rect_filled(xr, 3.0, Color32::from_rgb(0x58, 0x5C, 0x5F));
                            }
                            if active || hovered {
                                paint_cross(p, xc, if over_x { Color32::WHITE } else { TEXT_DIM });
                            }
                            if resp.clicked() {
                                if over_x {
                                    acts.push(TA::Close(i));
                                } else {
                                    acts.push(TA::Activate(i));
                                }
                            }
                            if resp.middle_clicked() {
                                acts.push(TA::Close(i));
                            }
                            let resp = resp.on_hover_text(
                                t.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "Nog niet opgeslagen".into()),
                            );
                            resp.context_menu(|ui| {
                                if ui.button("Sluiten").clicked() {
                                    acts.push(TA::Close(i));
                                    ui.close_menu();
                                }
                                if ui.button("Andere sluiten").clicked() {
                                    acts.push(TA::CloseOthers(i));
                                    ui.close_menu();
                                }
                                if t.path.is_some() {
                                    ui.separator();
                                    if ui.button("Pad kopiëren").clicked() {
                                        acts.push(TA::CopyPath(i));
                                        ui.close_menu();
                                    }
                                    if ui.button("Tonen in Verkenner").clicked() {
                                        acts.push(TA::Reveal(i));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                    });
                });
        });
        for a in acts {
            match a {
                TA::Activate(i) => {
                    self.active = i;
                    self.focus_editor = true;
                    self.completion = None;
                    if let Some(p) = self.tabs[i].path.clone() {
                        self.tree_sel = Some(p);
                    }
                }
                TA::Close(i) => {
                    self.close_tab(i, false);
                    break;
                }
                TA::CloseOthers(i) => {
                    let keep = self.tabs[i].uid;
                    self.tabs.retain(|t| t.uid == keep || t.dirty);
                    self.active = self.tabs.iter().position(|t| t.uid == keep).unwrap_or(0);
                    break;
                }
                TA::CopyPath(i) => {
                    if let Some(p) = &self.tabs[i].path {
                        let s = p.display().to_string();
                        ui.ctx().output_mut(|o| o.copied_text = s);
                    }
                }
                TA::Reveal(i) => {
                    if let Some(p) = &self.tabs[i].path {
                        reveal_in_explorer(p);
                    }
                }
            }
        }
    }

    fn findbar_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (count, current) = match self.tabs.get(self.active) {
            Some(t) if !self.find.query.is_empty() => {
                let m = edit::find_all(&t.text, &self.find.query, self.find.case);
                let lo = edit::byte_at(&t.text, t.sel.0.min(t.sel.1));
                let cur = m.iter().position(|r| r.0 == lo).map(|p| p + 1);
                (m.len(), cur)
            }
            _ => (0, None),
        };
        let mut next = false;
        let mut prev = false;
        let mut rep1 = false;
        let mut repall = false;
        let mut close = false;
        egui::Frame::none()
            .fill(PANEL_DARK)
            .inner_margin(Margin::symmetric(8.0, 5.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                ui.horizontal(|ui| {
                    let id = Id::new("find_query");
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.find.query)
                            .id(id)
                            .hint_text("Zoeken")
                            .desired_width(280.0),
                    );
                    if std::mem::take(&mut self.find.focus) {
                        r.request_focus();
                        let n = self.find.query.chars().count();
                        set_sel(&ctx, id, 0, n);
                    }
                    if r.has_focus() {
                        let (sh_enter, esc) = ctx.input_mut(|i| {
                            (
                                i.consume_key(Modifiers::SHIFT, Key::Enter),
                                i.consume_key(Modifiers::NONE, Key::Escape),
                            )
                        });
                        if sh_enter {
                            prev = true;
                        }
                        if esc {
                            close = true;
                        }
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        next = true;
                        r.request_focus();
                    }
                    let info = if self.find.query.is_empty() {
                        String::new()
                    } else if count == 0 {
                        "0 resultaten".into()
                    } else if let Some(c) = current {
                        format!("{c}/{count}")
                    } else {
                        format!("{count} resultaten")
                    };
                    ui.label(
                        RichText::new(info)
                            .small()
                            .color(if count == 0 && !self.find.query.is_empty() { ERR } else { TEXT_DIM }),
                    );
                    if ui.small_button("↑").on_hover_text("Vorige (Shift+Enter)").clicked() {
                        prev = true;
                    }
                    if ui.small_button("↓").on_hover_text("Volgende (Enter)").clicked() {
                        next = true;
                    }
                    ui.toggle_value(&mut self.find.case, "Aa").on_hover_text("Hoofdlettergevoelig");
                    ui.toggle_value(&mut self.find.replace, "Vervangen");
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Sluiten (Esc)").clicked() {
                            close = true;
                        }
                    });
                });
                if self.find.replace {
                    ui.horizontal(|ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.find.rep)
                                .hint_text("Vervangen door")
                                .desired_width(280.0),
                        );
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            rep1 = true;
                            r.request_focus();
                        }
                        if ui.button("Vervangen").clicked() {
                            rep1 = true;
                        }
                        if ui.button("Alles vervangen").clicked() {
                            repall = true;
                        }
                    });
                }
            });
        if next {
            self.find_step(&ctx, true);
        }
        if prev {
            self.find_step(&ctx, false);
        }
        if rep1 {
            self.replace_one(&ctx);
        }
        if repall {
            self.replace_all();
        }
        if close {
            self.find.open = false;
            self.focus_editor = true;
        }
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let font = FontId::monospace(self.persist.font_size);
        let row_h = ui.fonts(|f| f.row_height(&font));
        let cw = ui.fonts(|f| f.glyph_width(&font, '0'));
        let find_q: Option<(String, bool)> = if self.find.open && !self.find.query.is_empty() {
            Some((self.find.query.clone(), self.find.case))
        } else {
            None
        };
        let focus_req = std::mem::take(&mut self.focus_editor);
        let font_key = self.persist.font_size.to_bits();
        if self.active >= self.tabs.len() {
            self.active = 0;
        }
        let idx = self.active;
        let tab = &mut self.tabs[idx];
        let id = tab.editor_id();
        let uid = tab.uid;
        if let Some((a, b)) = tab.pending_sel.take() {
            set_sel(&ctx, id, a, b);
        }
        if focus_req {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let lines = edit::line_count(&tab.text);
        let digits = lines.to_string().len().max(3);
        let gutter_w = digits as f32 * cw + 26.0;
        let lang = if tab.text.len() > 3_000_000 { Lang::Plain } else { tab.lang };
        let read_only = tab.read_only;
        let ro_owned = if read_only { tab.text.clone() } else { String::new() };
        let mut ro_view: &str = ro_owned.as_str();
        let Tab { text, hl, scroll_line, sel, dirty, rev, .. } = tab;
        let font_l = font.clone();
        let mut layouter = |ui: &egui::Ui, s: &str, _w: f32| {
            let key = hash_of(&(s, lang, &find_q, font_key));
            let stale = hl.as_ref().map(|(k, _)| *k != key).unwrap_or(true);
            if stale {
                *hl = Some((key, build_job(s, lang, find_q.as_ref(), &font_l)));
            }
            let job = hl.as_ref().map(|x| x.1.clone()).unwrap_or_default();
            ui.fonts(|f| f.layout_job(job))
        };

        let margin_y = 4.0;
        let mut changed = false;
        let mut clicked = false;
        let mut caret: Option<Pos2> = None;
        let mut new_sel: Option<(usize, usize)> = None;

        egui::ScrollArea::both()
            .id_source(("editor_scroll", uid))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let visible_rows = (ui.available_height() / row_h).ceil() as usize;
                let rows = lines.max(visible_rows.saturating_sub(1)).max(1);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let bg_idx = ui.painter().add(Shape::Noop);
                    let (_space, _) = ui.allocate_exact_size(
                        vec2(gutter_w, rows as f32 * row_h + 2.0 * margin_y),
                        Sense::hover(),
                    );
                    let te = if read_only {
                        egui::TextEdit::multiline(&mut ro_view)
                    } else {
                        egui::TextEdit::multiline(text)
                    };
                    let out = te
                        .id(id)
                        .font(font.clone())
                        .code_editor()
                        .lock_focus(true)
                        .frame(false)
                        .margin(Margin::symmetric(8.0, margin_y))
                        .desired_width(f32::INFINITY)
                        .desired_rows(rows)
                        .layouter(&mut layouter)
                        .show(ui);
                    changed = out.response.changed();
                    clicked = out.response.clicked();
                    if let Some(r) = out.state.cursor.char_range() {
                        new_sel = Some((r.secondary.index, r.primary.index));
                    }
                    let galley = out.galley.clone();
                    let gpos = out.galley_pos;
                    let clip = ui.clip_rect();
                    let cur = new_sel.unwrap_or(*sel);
                    let (cur_line, cur_col) = edit::line_col(text, cur.1);

                    // huidige regel (achter de tekst)
                    if let Some(row) = galley.rows.get(cur_line) {
                        let y = gpos.y + row.rect.min.y;
                        let r = Rect::from_min_max(
                            pos2(clip.left(), y),
                            pos2(clip.right().max(gpos.x + row.rect.max.x), y + row.rect.height()),
                        );
                        ui.painter().set(bg_idx, Shape::rect_filled(r, 0.0, CUR_LINE));
                    }

                    // bijpassende haakjes
                    if text.len() < 2_000_000 {
                        if let Some((a, b)) = edit_match_bracket(text, cur.1) {
                            for ci in [a, b] {
                                let (l, c) = edit::line_col(text, ci);
                                if let Some(row) = galley.rows.get(l) {
                                    let x = row.glyphs.get(c).map(|g| g.pos.x).unwrap_or(row.rect.max.x);
                                    let r = Rect::from_min_size(
                                        pos2(gpos.x + x, gpos.y + row.rect.min.y),
                                        vec2(cw, row.rect.height()),
                                    );
                                    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_rgb(0x7A, 0x88, 0x96)));
                                }
                            }
                        }
                    }

                    // caret-positie voor de aanvulpopup
                    if let Some(row) = galley.rows.get(cur_line) {
                        let x = row.glyphs.get(cur_col).map(|g| g.pos.x).unwrap_or(row.rect.max.x);
                        caret = Some(pos2(gpos.x + x, gpos.y + row.rect.max.y));
                    }

                    // gutter (vast aan de linkerkant, ook bij horizontaal scrollen)
                    let gutter = Rect::from_min_max(
                        pos2(clip.left(), clip.top()),
                        pos2(clip.left() + gutter_w, clip.bottom()),
                    );
                    let painter = ui.painter_at(gutter);
                    painter.rect_filled(gutter, 0.0, GUTTER);
                    painter.line_segment(
                        [gutter.right_top(), gutter.right_bottom()],
                        Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3C, 0x3E)),
                    );
                    let gfont = FontId::monospace((font.size - 1.0).max(8.0));
                    for (i, row) in galley.rows.iter().enumerate() {
                        let y = gpos.y + row.rect.min.y;
                        if y > clip.bottom() {
                            break;
                        }
                        if y + row.rect.height() < clip.top() {
                            continue;
                        }
                        let col = if i == cur_line { GUTTER_ACTIVE } else { GUTTER_TEXT };
                        painter.text(
                            pos2(gutter.right() - 12.0, y + row.rect.height() / 2.0),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            gfont.clone(),
                            col,
                        );
                    }

                    if let Some(l) = scroll_line.take() {
                        let y = galley.rows.get(l).map(|r| r.rect.min.y).unwrap_or(l as f32 * row_h);
                        let r = Rect::from_min_size(pos2(gpos.x, gpos.y + y), vec2(1.0, row_h));
                        ui.scroll_to_rect(r, Some(Align::Center));
                    }
                });
            });

        if let Some(s) = new_sel {
            *sel = s;
        }
        if changed && !read_only {
            *dirty = true;
            *rev += 1;
            // Geplakte CRLF normaliseren
            if text.contains('\r') {
                let b = edit::byte_at(text, sel.1);
                let removed = text[..b].matches('\r').count();
                *text = text.replace("\r\n", "\n").replace('\r', "\n");
                let c = sel.1.saturating_sub(removed);
                *sel = (c, c);
                set_sel(&ctx, id, c, c);
            }
        }

        // Aanvullen bijwerken
        if clicked {
            self.completion = None;
        }
        if changed && !read_only {
            if self.persist.auto_complete || self.completion.is_some() {
                self.refresh_completion(&ctx, false);
            }
        }
        if let (Some(c), Some(pos)) = (&self.completion, caret) {
            let items = c.items.clone();
            let sel_i = c.sel;
            let mut accept: Option<usize> = None;
            egui::Area::new(Id::new("suos_completion"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos + vec2(-4.0, 2.0))
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(0x3C, 0x3F, 0x41))
                        .inner_margin(Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.set_min_width(220.0);
                            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (i, it) in items.iter().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width().max(220.0), 22.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    if i == sel_i {
                                        p.rect_filled(rect, 3.0, SELECTION);
                                    } else if resp.hovered() {
                                        p.rect_filled(rect, 3.0, Color32::from_rgb(0x46, 0x4A, 0x4D));
                                    }
                                    let col = if it.starts_with('$') { VARIABLE } else { TEXT };
                                    p.text(
                                        pos2(rect.left() + 8.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        it,
                                        FontId::monospace(13.0),
                                        col,
                                    );
                                    if i == sel_i {
                                        resp.scroll_to_me(None);
                                    }
                                    if resp.clicked() {
                                        accept = Some(i);
                                    }
                                }
                            });
                        });
                });
            if let Some(i) = accept {
                self.accept_completion(&ctx, i);
            }
        }
    }

    // ─────────── Dialogen ───────────

    fn dialogs_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let esc = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if esc {
            keep = false;
        }
        let win = |title: &str| {
            egui::Window::new(title.to_string())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, -60.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(PANEL)
                        .inner_margin(Margin::same(14.0)),
                )
        };
        match &mut d {
            Dialog::NewEntry { dir, name, is_dir, focus } => {
                let title = if *is_dir { "Nieuwe map" } else { "Nieuw bestand" };
                win(title).show(ctx, |ui| {
                    ui.label(RichText::new(format!("In: {}", dir.display())).small().color(TEXT_DIM));
                    let r = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text(if *is_dir { "mapnaam" } else { "bijv. src/Controller.php" })
                            .desired_width(340.0),
                    );
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if (ui.button("Aanmaken").clicked() || enter) && !name.trim().is_empty() {
                            let target = dir.join(name.trim());
                            let res = if *is_dir {
                                std::fs::create_dir_all(&target)
                            } else {
                                if let Some(p) = target.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                if target.exists() {
                                    Ok(())
                                } else {
                                    std::fs::write(&target, "")
                                }
                            };
                            match res {
                                Ok(_) => {
                                    self.tree_cache.clear();
                                    self.expanded.insert(dir.clone());
                                    if let Some(p) = target.parent() {
                                        self.expanded.insert(p.to_path_buf());
                                    }
                                    if !*is_dir {
                                        self.index.push(target.clone());
                                        self.open_file(&target, None);
                                    }
                                    keep = false;
                                }
                                Err(e) => self.set_status(format!("Aanmaken mislukt: {e}"), true),
                            }
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Rename { path, name, focus } => {
                win("Naam wijzigen").show(ctx, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(340.0));
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if (ui.button("Wijzigen").clicked() || enter) && !name.trim().is_empty() {
                            let target = path.parent().map(|p| p.join(name.trim())).unwrap_or_default();
                            match std::fs::rename(&*path, &target) {
                                Ok(_) => {
                                    for t in &mut self.tabs {
                                        if let Some(tp) = &t.path {
                                            if let Ok(rest) = tp.strip_prefix(&*path) {
                                                let np = if rest.as_os_str().is_empty() {
                                                    target.clone()
                                                } else {
                                                    target.join(rest)
                                                };
                                                t.lang = Lang::from_path(&np);
                                                t.path = Some(np);
                                                t.hl = None;
                                            }
                                        }
                                    }
                                    self.tree_cache.clear();
                                    self.pending.push(Action::RefreshProject);
                                    keep = false;
                                }
                                Err(e) => self.set_status(format!("Hernoemen mislukt: {e}"), true),
                            }
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Delete { path } => {
                win("Verwijderen").show(ctx, |ui| {
                    ui.label(format!("Weet je zeker dat je dit wilt verwijderen?\n{}", path.display()));
                    if path.is_dir() {
                        ui.label(RichText::new("De map en alle inhoud worden permanent verwijderd.").color(ERR));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Verwijderen").color(ERR)).clicked() {
                            let res = if path.is_dir() {
                                std::fs::remove_dir_all(&*path)
                            } else {
                                std::fs::remove_file(&*path)
                            };
                            match res {
                                Ok(_) => {
                                    let p = path.clone();
                                    self.tabs.retain(|t| !t.path.as_ref().map(|tp| tp.starts_with(&p)).unwrap_or(false));
                                    if self.active >= self.tabs.len() {
                                        self.active = self.tabs.len().saturating_sub(1);
                                    }
                                    self.index.retain(|x| !x.starts_with(&p));
                                    self.tree_cache.clear();
                                    self.set_status(format!("Verwijderd: {}", p.display()), false);
                                }
                                Err(e) => self.set_status(format!("Verwijderen mislukt: {e}"), true),
                            }
                            keep = false;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::CloseTab { idx } => {
                let idx = *idx;
                let name = self.tabs.get(idx).map(|t| t.title()).unwrap_or_default();
                win("Niet-opgeslagen wijzigingen").show(ctx, |ui| {
                    ui.label(format!("‘{name}’ heeft niet-opgeslagen wijzigingen."));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Opslaan").clicked() {
                            if self.save_tab(idx, false) {
                                self.close_tab(idx, true);
                            }
                            keep = false;
                        }
                        if ui.button("Niet opslaan").clicked() {
                            self.close_tab(idx, true);
                            keep = false;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Quit => {
                let n = self.tabs.iter().filter(|t| t.dirty).count();
                win("SuosStorm afsluiten").show(ctx, |ui| {
                    ui.label(format!("{n} bestand(en) met niet-opgeslagen wijzigingen."));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Alles opslaan en afsluiten").clicked() {
                            if self.save_all() {
                                self.allow_close = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            keep = false;
                        }
                        if ui.button("Afsluiten zonder opslaan").clicked() {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            keep = false;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::GotoLine { input, focus } => {
                let total = self.tabs.get(self.active).map(|t| edit::line_count(&t.text)).unwrap_or(1);
                win("Ga naar regel").show(ctx, |ui| {
                    ui.label(RichText::new(format!("Regel[:kolom] (1–{total})")).small().color(TEXT_DIM));
                    let r = ui.add(egui::TextEdit::singleline(input).desired_width(220.0));
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let mut parts = input.split(':');
                        if let Some(Ok(l)) = parts.next().map(|x| x.trim().parse::<usize>()) {
                            let c = parts.next().and_then(|x| x.trim().parse::<usize>().ok()).unwrap_or(1);
                            if let Some(t) = self.tabs.get_mut(self.active) {
                                let l = l.clamp(1, total) - 1;
                                let ci = edit::char_of_line_col(&t.text, l, c.saturating_sub(1));
                                t.pending_sel = Some((ci, ci));
                                t.scroll_line = Some(l);
                            }
                            self.focus_editor = true;
                        }
                        keep = false;
                    }
                });
            }
            Dialog::Settings => {
                win("Instellingen").show(ctx, |ui| {
                    egui::Grid::new("settings").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                        ui.label("Lettergrootte editor");
                        ui.add(egui::Slider::new(&mut self.persist.font_size, 8.0..=32.0).step_by(1.0));
                        ui.end_row();
                        ui.label("Inspringen");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.persist.use_tabs, false, "Spaties");
                            ui.radio_value(&mut self.persist.use_tabs, true, "Tabs");
                            if !self.persist.use_tabs {
                                ui.add(egui::DragValue::new(&mut self.persist.indent).clamp_range(1..=8));
                            }
                        });
                        ui.end_row();
                        ui.label("Automatisch aanvullen");
                        ui.checkbox(&mut self.persist.auto_complete, "Suggesties tonen tijdens typen");
                        ui.end_row();
                        ui.label("Sessie");
                        ui.checkbox(&mut self.persist.restore_session, "Laatste project en tabs heropenen");
                        ui.end_row();
                        ui.label("Panelen");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.persist.show_project, "Project");
                            ui.checkbox(&mut self.persist.show_structure, "Structuur");
                            ui.checkbox(&mut self.persist.show_bottom, "Terminal");
                        });
                        ui.end_row();
                    });
                    ui.add_space(8.0);
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Shortcuts => {
                win("Sneltoetsen").show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        egui::Grid::new("sc").num_columns(2).striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                            for a in ALL_ACTIONS {
                                if a.shortcut().is_empty() {
                                    continue;
                                }
                                ui.label(a.label().trim_end_matches('…'));
                                ui.label(RichText::new(a.shortcut()).monospace().color(ACCENT));
                                ui.end_row();
                            }
                            for (l, s) in [
                                ("Inspringen / uitspringen", "Tab / Shift+Tab"),
                                ("Ongedaan maken / opnieuw", "Ctrl+Z / Ctrl+Shift+Z"),
                                ("Lettergrootte", "Ctrl+scrollwiel"),
                            ] {
                                ui.label(l);
                                ui.label(RichText::new(s).monospace().color(ACCENT));
                                ui.end_row();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::About => {
                win("Over SuosStorm").show(ctx, |ui| {
                    ui.label(RichText::new("SuosStorm").size(22.0).strong().color(Color32::WHITE));
                    ui.label(format!("Versie {}", env!("CARGO_PKG_VERSION")));
                    ui.add_space(4.0);
                    ui.label("Een lichtgewicht, native code-IDE geschreven in Rust (egui).");
                    ui.label(RichText::new("Geïnspireerd op PhpStorm.").color(TEXT_DIM));
                    ui.add_space(8.0);
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                    }
                });
            }
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }
}

/// Bijpassend haakje bij de cursor (tekenindexen).
fn edit_match_bracket(s: &str, ci: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = s.chars().collect();
    let check = |i: usize| -> Option<(usize, usize)> {
        let c = *chars.get(i)?;
        let (open, close, fwd) = match c {
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '{' => ('{', '}', true),
            ')' => ('(', ')', false),
            ']' => ('[', ']', false),
            '}' => ('{', '}', false),
            _ => return None,
        };
        let mut depth = 0i32;
        if fwd {
            for (j, &x) in chars.iter().enumerate().skip(i).take(200_000) {
                if x == open {
                    depth += 1;
                } else if x == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((i, j));
                    }
                }
            }
        } else {
            let mut j = i as isize;
            let lim = (i as isize - 200_000).max(-1);
            while j > lim {
                let x = chars[j as usize];
                if x == close {
                    depth += 1;
                } else if x == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((j as usize, i));
                    }
                }
                j -= 1;
            }
        }
        None
    };
    check(ci).or_else(|| if ci > 0 { check(ci - 1) } else { None })
}

impl eframe::App for SuosStorm {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();

        // Slepen & neerzetten
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            if p.is_dir() {
                self.open_project(p, ctx);
            } else if p.is_file() {
                self.open_file(&p, None);
            }
        }

        // Venster sluiten met niet-opgeslagen werk
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.tabs.iter().any(|t| t.dirty)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Quit);
        }

        if self.dialog.is_none() {
            self.handle_keys(ctx);
        }

        self.menu_ui(ctx);
        self.status_ui(ctx);
        self.bottom_ui(ctx);
        self.project_ui(ctx);
        self.structure_ui(ctx);
        self.central_ui(ctx);
        self.palette_ui(ctx);
        self.dialogs_ui(ctx);

        if let Some(p) = self.pending_project.take() {
            if p.is_dir() {
                self.open_project(p, ctx);
            } else {
                self.set_status("Map bestaat niet meer", true);
                self.persist.recent_projects.retain(|x| x.is_dir());
            }
        }
        for a in std::mem::take(&mut self.pending) {
            self.run_action(ctx, a);
        }

        // Venstertitel
        let mut title = String::from("SuosStorm");
        if let Some(r) = &self.root {
            if let Some(n) = r.file_name() {
                title = format!("{} – {title}", n.to_string_lossy());
            }
        }
        if let Some(t) = self.tabs.get(self.active) {
            title = format!("{}{} – {title}", t.title(), if t.dirty { " *" } else { "" });
        }
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        // Rustig verversen zolang er een proces of indexering loopt
        if self.term.job.is_some() || self.index_rx.is_some() || self.fif.rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.persist.open_files = self.tabs.iter().filter_map(|t| t.path.clone()).collect();
        self.persist.last_project = self.root.clone();
        eframe::set_value(storage, eframe::APP_KEY, &self.persist);
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(20)
    }
}

impl Drop for SuosStorm {
    fn drop(&mut self) {
        if let Some(j) = &self.term.job {
            j.kill();
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SuosStorm")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([720.0, 420.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(app_icon())),
        ..Default::default()
    };
    eframe::run_native(
        "SuosStorm",
        options,
        Box::new(|cc| Ok(Box::new(SuosStorm::new(cc)))),
    )
}
