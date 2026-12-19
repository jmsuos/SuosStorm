// SuosStorm — een lichtgewicht, native code-IDE in Rust (geïnspireerd op PhpStorm).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(deprecated)]

mod cdp;
mod buddy;
mod buddyui;
mod claude;
mod claudeui;
mod dap;
mod cursors;
mod db;
mod dbui;
mod deco;
mod drivers;
mod deploy;
mod deployui;
mod jsdebug;
mod debug;
mod edit;
mod editorconfig;
mod emmet;
mod fold;
mod git;
mod highlight;
mod keymap;
mod history;
mod http;
mod testrun;
mod lsp;
mod markdown;
mod markup;
mod media;
mod multi;
mod project;
mod snippet;
mod sourcemap;
mod spell;
mod spellui;
mod structure;
mod templates;
mod terminal;
mod theme;
mod trust;
mod update;
mod updates;
mod viewer;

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
use std::time::{Duration, Instant, SystemTime};
use structure::Symbol;
use theme::{alpha, th};

// ───────────────────────────── Kleuren (uit het actieve thema, zie theme.rs) ─────────────────────────────


fn sev_color(s: u8) -> Color32 {
    match s {
        1 => th().err,
        2 => th().warn,
        3 => th().info,
        _ => th().text_dim,
    }
}

fn sev_icon(s: u8) -> &'static str {
    match s {
        1 => "✖",
        2 => "⚠",
        _ => "ℹ",
    }
}

fn change_color(c: git::Change) -> Color32 {
    match c {
        git::Change::Modified | git::Change::Renamed => th().git_modified,
        git::Change::Added => th().git_added,
        git::Change::Untracked => th().git_untracked,
        git::Change::Deleted => th().git_deleted,
        git::Change::Conflict => th().git_conflict,
    }
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Text => th().text,
        Kind::Keyword => th().keyword,
        Kind::Str => th().string,
        Kind::Number => th().number,
        Kind::Comment => th().comment,
        Kind::Function => th().function,
        Kind::Variable => th().variable,
        Kind::Type => th().typ,
        Kind::Tag => th().tag,
        Kind::Attr => th().attr,
        Kind::Punct => th().punct,
        Kind::Meta => th().meta,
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
    /// haakjes en quotes automatisch sluiten
    auto_close: bool,
    restore_session: bool,
    show_project: bool,
    show_structure: bool,
    show_bottom: bool,
    /// Taalservers (LSP) gebruiken
    lsp_enabled: bool,
    /// Eigen opdrachten per server (sleutel uit `lsp::SERVERS`)
    lsp_cmds: HashMap<String, String>,
    /// Ingebouwde XML/HTML-controle
    markup_check: bool,
    /// Breakpoints: (bestand, regel 1-gebaseerd)
    breakpoints: Vec<(PathBuf, usize)>,
    /// Voorwaarde en aantal per breakpoint (bestand, regel 1-gebaseerd)
    bp_opts: Vec<(PathBuf, usize, debug::BpOpts)>,
    /// Watch-expressies van de debugger
    watches: Vec<String>,
    debug_port: u16,
    debug_remote: bool,
    debug_first_line: bool,
    debug_maps: Vec<debug::PathMap>,
    /// inspector-poort voor "Koppelen aan Node.js"
    debug_node_port: u16,
    /// browserdebuggen: adres en webmap (relatief aan het project)
    browser_url: String,
    browser_web_root: String,
    /// code opmaken (via de taalserver) bij opslaan
    format_on_save: bool,
    /// licentiesleutel voor Intelephense Premium (o.a. hernoemen in PHP)
    intelephense_key: String,
    /// thema-id (zie theme.rs)
    theme: String,
    /// shell voor nieuwe terminals
    shell: String,
    /// inspringen per taal (naam uit `Lang::name`): (breedte, tabs)
    lang_indent: HashMap<String, (usize, bool)>,
    /// bladwijzers: (bestand, regel 0-gebaseerd)
    bookmarks: Vec<(PathBuf, usize)>,
    /// live templates (Tab klapt de afkorting uit)
    templates: Vec<snippet::Template>,
    /// eigen sneltoetsen: actienaam (`{:?}`) → sneltoets ("" = geen)
    keys: HashMap<String, String>,
    /// dagelijks controleren op een nieuwe versie
    auto_update: bool,
    /// spellingcontrole in commentaar, strings en tekst
    spell_check: bool,
    /// eigen woorden (spelling)
    spell_words: Vec<String>,
    /// databaseverbindingen (zonder wachtwoorden)
    db_conns: Vec<db::ConnCfg>,
    /// verbinding voor .sql-bestanden
    db_active: Option<String>,
    /// deployment-servers per projectmap
    deploy: HashMap<String, Vec<deploy::Target>>,
    /// laatste controle op updates (Unix-seconden)
    update_checked: u64,
    /// paneel Claude Code tonen
    show_claude: bool,
    /// wat Claude zonder te vragen mag (--permission-mode)
    claude_mode: claude::Mode,
    /// model-alias voor Claude Code ("" = standaard)
    claude_model: String,
    /// eigen pad naar `claude` ("" = zoeken)
    claude_program: String,
    /// actief bestand en cursorregel meesturen
    claude_file_ctx: bool,
    /// laatste Claude Code-sessie per projectmap (om verder te gaan na een herstart)
    claude_sessions: HashMap<String, String>,
    /// het `/buddy`-maatje (naam en persoonlijkheid; het uiterlijk volgt uit je account)
    buddy: Option<buddy::Soul>,
    /// maatje verborgen (`/buddy off`)
    buddy_muted: bool,
    /// projectmappen die je vertrouwt (git, taalservers en Claude Code mogen draaien)
    trusted_projects: Vec<PathBuf>,
    /// eerder geopende projecten zijn eenmalig als vertrouwd overgenomen
    trust_migrated: bool,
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
            auto_close: true,
            restore_session: true,
            show_project: true,
            show_structure: true,
            show_bottom: false,
            lsp_enabled: true,
            lsp_cmds: HashMap::new(),
            markup_check: true,
            breakpoints: Vec::new(),
            bp_opts: Vec::new(),
            watches: Vec::new(),
            debug_port: 9003,
            debug_remote: false,
            debug_first_line: false,
            debug_maps: Vec::new(),
            debug_node_port: 9229,
            browser_url: "http://localhost:5173".into(),
            browser_web_root: String::new(),
            format_on_save: false,
            intelephense_key: String::new(),
            theme: "vice".into(),
            shell: terminal::SHELLS[0].0.into(),
            lang_indent: HashMap::new(),
            bookmarks: Vec::new(),
            templates: snippet::defaults(),
            keys: HashMap::new(),
            auto_update: true,
            spell_check: true,
            spell_words: Vec::new(),
            db_conns: Vec::new(),
            db_active: None,
            deploy: HashMap::new(),
            update_checked: 0,
            show_claude: false,
            claude_mode: claude::Mode::default(),
            claude_model: String::new(),
            claude_program: String::new(),
            claude_file_ctx: true,
            claude_sessions: HashMap::new(),
            buddy: None,
            buddy_muted: false,
            trusted_projects: Vec::new(),
            trust_migrated: false,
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
    GotoDefinition,
    QuickDoc,
    NextProblem,
    PrevProblem,
    ToggleProblems,
    RestartLsp,
    ToggleGit,
    GitCommit,
    GitPush,
    GitPull,
    GitRefresh,
    GitNewBranch,
    GitInit,
    DebugFile,
    DebugAttachNode,
    DebugBrowser,
    DebugListen,
    DebugResume,
    DebugStepOver,
    DebugStepInto,
    DebugStepOut,
    DebugStop,
    ToggleBreakpoint,
    ToggleDebug,
    RenameSymbol,
    FormatCode,
    FoldCollapse,
    FoldExpand,
    FoldCollapseAll,
    FoldExpandAll,
    NextTheme,
    MoveLineUp,
    MoveLineDown,
    ExpandSelection,
    ShrinkSelection,
    FindUsages,
    GotoImplementation,
    ParameterInfo,
    ShowIntentions,
    GotoSymbol,
    LocalHistory,
    ToggleBookmark,
    ShowBookmarks,
    ToggleTodo,
    GitBlame,
    GitLog,
    GitFileHistory,
    GitStash,
    GitUnstash,
    EditBreakpoint,
    ShowBreakpoints,
    RunHttp,
    RunTests,
    ToggleTests,
    ToggleDatabase,
    RunSql,
    ToggleDeploy,
    UploadFile,
    CompareWithFile,
    ExtractVariable,
    AddNextOccurrence,
    RemoveOccurrence,
    SelectAllOccurrences,
    InsertTemplate,
    EditTemplates,
    EditKeymap,
    CheckUpdates,
    Refactor,
    SplitEditor,
    ToggleClaude,
    AskClaude,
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
    Action::Shortcuts, Action::About, Action::GotoDefinition, Action::QuickDoc,
    Action::NextProblem, Action::PrevProblem, Action::ToggleProblems, Action::RestartLsp,
    Action::ToggleGit, Action::GitCommit, Action::GitPush, Action::GitPull, Action::GitRefresh,
    Action::GitNewBranch, Action::GitInit, Action::DebugFile, Action::DebugAttachNode, Action::DebugBrowser, Action::DebugListen,
    Action::DebugResume, Action::DebugStepOver, Action::DebugStepInto, Action::DebugStepOut,
    Action::DebugStop, Action::ToggleBreakpoint, Action::ToggleDebug, Action::RenameSymbol,
    Action::FormatCode, Action::FoldCollapse, Action::FoldExpand, Action::FoldCollapseAll,
    Action::FoldExpandAll, Action::NextTheme, Action::MoveLineUp, Action::MoveLineDown,
    Action::ExpandSelection, Action::ShrinkSelection, Action::FindUsages, Action::GotoImplementation,
    Action::ParameterInfo, Action::ShowIntentions, Action::GotoSymbol, Action::LocalHistory,
    Action::ToggleBookmark, Action::ShowBookmarks, Action::ToggleTodo,
    Action::GitBlame, Action::GitLog, Action::GitFileHistory, Action::GitStash, Action::GitUnstash,
    Action::EditBreakpoint, Action::ShowBreakpoints, Action::RunHttp, Action::RunTests, Action::ToggleTests, Action::ToggleDatabase, Action::RunSql, Action::ToggleDeploy, Action::UploadFile,
    Action::CompareWithFile, Action::ExtractVariable, Action::Refactor, Action::SplitEditor,
    Action::AddNextOccurrence, Action::RemoveOccurrence, Action::SelectAllOccurrences,
    Action::InsertTemplate, Action::EditTemplates, Action::EditKeymap, Action::CheckUpdates,
    Action::ToggleClaude, Action::AskClaude,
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
            Action::GotoDefinition => "Ga naar definitie",
            Action::QuickDoc => "Snelle documentatie",
            Action::NextProblem => "Volgend probleem",
            Action::PrevProblem => "Vorig probleem",
            Action::ToggleProblems => "Problemen",
            Action::RestartLsp => "Taalservers herstarten",
            Action::ToggleGit => "Git / Commit",
            Action::GitCommit => "Git: commit…",
            Action::GitPush => "Git: push",
            Action::GitPull => "Git: pull",
            Action::GitRefresh => "Git: status vernieuwen",
            Action::GitNewBranch => "Git: nieuwe branch…",
            Action::GitInit => "Git: repository aanmaken",
            Action::DebugFile => "Huidig bestand debuggen (PHP / Node.js / Python)",
            Action::DebugBrowser => "JavaScript debuggen in de browser (Chrome/Edge)…",
            Action::DebugAttachNode => "Koppelen aan Node.js-proces (--inspect)",
            Action::DebugListen => "Luisteren naar PHP-debugverbindingen aan/uit",
            Action::DebugResume => "Debug: hervatten",
            Action::DebugStepOver => "Debug: stap over",
            Action::DebugStepInto => "Debug: stap in",
            Action::DebugStepOut => "Debug: stap uit",
            Action::DebugStop => "Debug: stoppen",
            Action::ToggleBreakpoint => "Breakpoint aan/uit",
            Action::ToggleDebug => "Debugpaneel",
            Action::RenameSymbol => "Hernoemen…",
            Action::FormatCode => "Code opmaken",
            Action::FoldCollapse => "Blok inklappen",
            Action::FoldExpand => "Blok uitklappen",
            Action::FoldCollapseAll => "Alles inklappen",
            Action::FoldExpandAll => "Alles uitklappen",
            Action::NextTheme => "Volgend thema",
            Action::MoveLineUp => "Regel omhoog verplaatsen",
            Action::MoveLineDown => "Regel omlaag verplaatsen",
            Action::ExpandSelection => "Selectie uitbreiden",
            Action::ShrinkSelection => "Selectie verkleinen",
            Action::FindUsages => "Gebruik zoeken",
            Action::GotoImplementation => "Ga naar implementatie",
            Action::ParameterInfo => "Parameterinfo",
            Action::ShowIntentions => "Quick fixes en acties…",
            Action::GotoSymbol => "Symbool zoeken in project…",
            Action::LocalHistory => "Lokale geschiedenis…",
            Action::ToggleBookmark => "Bladwijzer aan/uit",
            Action::ShowBookmarks => "Bladwijzers…",
            Action::ToggleTodo => "TODO",
            Action::GitBlame => "Git: annotaties (blame) aan/uit",
            Action::GitLog => "Git: log",
            Action::GitFileHistory => "Git: geschiedenis van dit bestand",
            Action::GitStash => "Git: wijzigingen opzijzetten (stash)",
            Action::GitUnstash => "Git: laatste stash terugzetten",
            Action::EditBreakpoint => "Breakpoint-voorwaarde…",
            Action::ShowBreakpoints => "Breakpoints bekijken…",
            Action::RunHttp => "HTTP-verzoek uitvoeren",
            Action::RunTests => "Tests uitvoeren",
            Action::ToggleTests => "Testresultaten",
            Action::ToggleDatabase => "Database",
            Action::RunSql => "SQL uitvoeren",
            Action::ToggleDeploy => "Deployment (servers, scripts, Docker)",
            Action::UploadFile => "Bestand uploaden naar server",
            Action::CompareWithFile => "Vergelijken met bestand…",
            Action::ExtractVariable => "Variabele extraheren",
            Action::AddNextOccurrence => "Volgende voorkomen erbij selecteren",
            Action::RemoveOccurrence => "Laatste voorkomen deselecteren",
            Action::SelectAllOccurrences => "Alle voorkomens selecteren",
            Action::InsertTemplate => "Live template invoegen…",
            Action::EditTemplates => "Live templates…",
            Action::EditKeymap => "Sneltoetsen aanpassen…",
            Action::CheckUpdates => "Controleren op updates…",
            Action::Refactor => "Refactorings van de taalserver…",
            Action::SplitEditor => "Editor naast elkaar aan/uit",
            Action::ToggleClaude => "Claude Code",
            Action::AskClaude => "Vraag Claude over selectie",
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
            Action::GotoDefinition => "Ctrl+B / Ctrl+klik",
            Action::QuickDoc => "Ctrl+Q",
            Action::NextProblem => "F2",
            Action::PrevProblem => "Shift+F2",
            Action::ToggleProblems => "Alt+6",
            Action::ToggleDatabase => "Alt+8",
            Action::RunSql => "Ctrl+Enter",
            Action::ToggleDeploy => "Alt+9",
            Action::UploadFile => "Ctrl+Alt+Shift+U",
            Action::ToggleGit => "Alt+0",
            Action::GitCommit => "Ctrl+K",
            Action::GitPush => "Ctrl+Shift+K",
            Action::GitPull => "Ctrl+T",
            Action::DebugFile => "Shift+F9",
            Action::DebugResume => "F9",
            Action::DebugStepOver => "F8",
            Action::DebugStepInto => "F7",
            Action::DebugStepOut => "Shift+F8",
            Action::DebugStop => "Ctrl+F2",
            Action::ToggleBreakpoint => "Ctrl+F8 / klik in kantlijn",
            Action::EditBreakpoint => "Ctrl+Shift+F8 / rechtsklik",
            Action::RunHttp => "Ctrl+Enter (in .http)",
            Action::RunTests => "Ctrl+Shift+F10",
            Action::ExtractVariable => "Ctrl+Alt+V",
            Action::AddNextOccurrence => "Alt+J",
            Action::RemoveOccurrence => "Alt+Shift+J",
            Action::SelectAllOccurrences => "Ctrl+Alt+Shift+J",
            Action::InsertTemplate => "Ctrl+J",
            Action::Refactor => "Ctrl+Alt+Shift+T",
            Action::ToggleDebug => "Alt+5",
            Action::RenameSymbol => "Shift+F6",
            Action::FormatCode => "Ctrl+Alt+L",
            Action::FoldCollapse => "Ctrl+Shift+- / klik in kantlijn",
            Action::FoldExpand => "Ctrl+Shift+=",
            Action::FoldCollapseAll => "Ctrl+Alt+-",
            Action::FoldExpandAll => "Ctrl+Alt+=",
            Action::NextTheme => "Ctrl+Alt+T",
            Action::MoveLineUp => "Alt+Shift+↑",
            Action::MoveLineDown => "Alt+Shift+↓",
            Action::ExpandSelection => "Ctrl+W",
            Action::ShrinkSelection => "Ctrl+Shift+W",
            Action::FindUsages => "Alt+F7",
            Action::GotoImplementation => "Ctrl+Alt+B",
            Action::ParameterInfo => "Ctrl+P",
            Action::ShowIntentions => "Alt+Enter",
            Action::GotoSymbol => "Ctrl+Alt+Shift+N",
            Action::LocalHistory => "",
            Action::ToggleBookmark => "F11",
            Action::ShowBookmarks => "Shift+F11",
            Action::ToggleTodo => "",
            Action::ToggleClaude => "Ctrl+Shift+I",
            _ => "",
        }
    }
}

/// Tekstacties van het rechtermuisknopmenu in de editor.
#[derive(Clone, Copy, PartialEq)]
enum CtxPick {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Inhoud van het rechtermuisknopmenu in de editor; kiest een `CtxPick` of voegt acties toe.
fn editor_context_menu(
    ui: &mut egui::Ui,
    keys: &HashMap<String, String>,
    has_sel: bool,
    read_only: bool,
    pick: &mut Option<CtxPick>,
    acts: &mut Vec<Action>,
) {
    let mut text_item = |ui: &mut egui::Ui, label: &str, short: &str, on: bool, p: CtxPick| {
        if ui.add_enabled(on, egui::Button::new(label).shortcut_text(short)).clicked() {
            *pick = Some(p);
            ui.close_menu();
        }
    };
    text_item(ui, "Knippen", "Ctrl+X", has_sel && !read_only, CtxPick::Cut);
    text_item(ui, "Kopiëren", "Ctrl+C", has_sel, CtxPick::Copy);
    text_item(ui, "Plakken", "Ctrl+V", !read_only, CtxPick::Paste);
    text_item(ui, "Alles selecteren", "Ctrl+A", true, CtxPick::SelectAll);
    ui.separator();
    let mut items: Vec<Action> = vec![
        Action::GotoDefinition,
        Action::GotoImplementation,
        Action::FindUsages,
        Action::QuickDoc,
        Action::ShowIntentions,
    ];
    if !read_only {
        items.extend([Action::RenameSymbol, Action::Refactor]);
        if has_sel {
            items.push(Action::ExtractVariable);
        }
        items.extend([Action::FormatCode, Action::ToggleComment]);
    }
    items.push(Action::AskClaude);
    for a in items {
        let b = egui::Button::new(a.label()).shortcut_text(keymap::effective(keys, a));
        if ui.add(b).clicked() {
            acts.push(a);
            ui.close_menu();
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
    MoveUp,
    MoveDown,
}

// ───────────────────────────── Datastructuren ─────────────────────────────

/// Tekstcodering van een bestand op schijf.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Enc {
    #[default]
    Utf8,
    Win1252,
}

/// Talen met een eigen inspringinstelling in *Instellingen*.
const INDENT_LANGS: &[Lang] = &[
    Lang::Php, Lang::JavaScript, Lang::TypeScript, Lang::Html, Lang::Css, Lang::Rust, Lang::Python,
    Lang::Json, Lang::Sql, Lang::Markdown, Lang::Yaml, Lang::Toml, Lang::Shell, Lang::CFamily,
];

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
    /// pad waaronder het document bij de taalserver geopend is
    lsp_path: Option<PathBuf>,
    lsp_rev: u64,
    lsp_sent: Instant,
    /// ingebouwde XML/HTML-controle: (rev, diagnostiek)
    markup: Option<(u64, Vec<lsp::Diag>)>,
    /// git-markeringen in de kantlijn: (sleutel, markeringen)
    gitmarks: Option<(u64, Vec<(usize, git::Mark)>)>,
    /// inklapbare bereiken: (rev, [(beginregel, laatste verborgen regel)])
    folds: Option<(u64, Vec<(usize, usize)>)>,
    /// ingeklapte beginregels
    folded: Vec<usize>,
    /// wijzigingstijd op schijf bij laatste laden/opslaan (voor wijzigingen van buitenaf)
    disk: Option<SystemTime>,
    enc: Enc,
    /// geldende .editorconfig-eigenschappen
    ec: editorconfig::Props,
    /// afbeelding: deze tab toont de afbeeldingsviewer in plaats van de editor
    image: Option<viewer::ImageTab>,
    /// Markdown en SVG: editor, voorbeeld of beide naast elkaar
    view: viewer::View,
    /// voorbeeld van Markdown of SVG (cache)
    preview: viewer::Preview,
    /// extra cursors (anker, cursor) naast die van egui
    extra: Vec<(usize, usize)>,
    /// typfouten (spellingcontrole)
    typos: spellui::TypoState,
}

impl Tab {
    fn new(uid: u64, path: Option<PathBuf>, text: String, lang: Lang) -> Tab {
        Tab {
            uid,
            path,
            text,
            lang,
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
            lsp_path: None,
            lsp_rev: 0,
            lsp_sent: Instant::now(),
            markup: None,
            gitmarks: None,
            folds: None,
            folded: Vec::new(),
            disk: None,
            enc: Enc::Utf8,
            ec: editorconfig::Props::default(),
            image: None,
            view: viewer::View::Both,
            preview: viewer::Preview::default(),
            extra: Vec::new(),
            typos: Default::default(),
        }
    }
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
    word: bool,
    regex: bool,
    focus: bool,
}

impl FindBar {
    fn q(&self) -> edit::Query {
        edit::Query { text: self.query.clone(), case: self.case, word: self.word, regex: self.regex }
    }
}

#[derive(Clone)]
enum PTarget {
    File(PathBuf),
    Action(Action),
    Line(usize, usize),
    /// bestand op een LSP-positie (regel, utf16-kolom)
    Lsp(PathBuf, usize, usize),
    /// bestand op een regel (0-gebaseerd)
    FileLine(PathBuf, usize),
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
    word: bool,
    regex: bool,
    show_replace: bool,
    /// kop voor resultaten die niet uit een tekstzoekopdracht komen (gebruik, implementaties)
    label: Option<String>,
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
    /// naam van het tabblad
    name: String,
    /// shell voor getypte opdrachten (`terminal::SHELLS`)
    shell: String,
    /// samenvoegen van uitvoer tot regels (onvolledige laatste regel, \r)
    feed: terminal::Feed,
    lines: Vec<(String, TLine)>,
    input: String,
    job: Option<terminal::Job>,
    history: Vec<String>,
    hist: Option<usize>,
    cwd: PathBuf,
    focus: bool,
}

impl Term {
    fn new(name: String, cwd: PathBuf, shell: String) -> Self {
        let hint = format!("{} — typ een commando en druk op Enter. Draait er een proces, dan gaat wat je typt naar dat proces.", terminal::shell_name(&shell));
        Term {
            name,
            shell,
            feed: terminal::Feed::default(),
            lines: vec![(hint, TLine::Info)],
            input: String::new(),
            job: None,
            history: Vec::new(),
            hist: None,
            cwd,
            focus: false,
        }
    }

    /// Verwerkt de uitvoer van het lopende proces.
    fn poll(&mut self) {
        let mut done = false;
        if let Some(job) = &self.job {
            while let Ok(m) = job.rx.try_recv() {
                match m {
                    terminal::Msg::Out(s) => terminal::feed(&mut self.lines, &mut self.feed, TLine::Out, &s),
                    terminal::Msg::Err(s) => terminal::feed(&mut self.lines, &mut self.feed, TLine::Err, &s),
                    terminal::Msg::Done(code) => {
                        let c = code.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
                        self.feed = terminal::Feed::default();
                        self.lines.push((format!("Proces beëindigd met exitcode {c}"), TLine::Info));
                        done = true;
                    }
                }
            }
        }
        if done {
            self.job = None;
        }
        if self.lines.len() > 10_000 {
            let cut = self.lines.len() - 10_000;
            self.lines.drain(0..cut);
        }
    }

    /// Stuurt een regel invoer naar het lopende proces en toont hem achter de vraag.
    fn send_input(&mut self, input: &str) {
        let Some(job) = &self.job else { return };
        if job.send_line(input) {
            let kind = if self.feed.open { self.lines.last().map(|l| l.1).unwrap_or(TLine::Cmd) } else { TLine::Cmd };
            terminal::feed(&mut self.lines, &mut self.feed, kind, &format!("{input}\n"));
        } else {
            self.lines.push(("Het proces neemt geen invoer meer aan.".into(), TLine::Err));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Bottom {
    Terminal,
    Find,
    Problems,
    Git,
    Debug,
    Todo,
    Http,
    Tests,
    Database,
    Deploy,
}

/// Laatste HTTP-verzoek en antwoord.
#[derive(Default)]
struct HttpState {
    req: Option<http::Request>,
    resp: Option<Result<http::Response, String>>,
    rx: Option<Receiver<Result<http::Response, String>>>,
    headers: bool,
}

/// Testrun en resultaten.
#[derive(Default)]
struct TestState {
    kind: Option<testrun::Kind>,
    results: Vec<testrun::TestCase>,
    /// lopende run: (naam van de terminal, eerste regel van de uitvoer, JUnit-pad)
    running: Option<(String, usize, Option<PathBuf>)>,
    filter: String,
    sel: Option<usize>,
    only_failed: bool,
    /// laatste run: aantal regels uitvoer was niet leesbaar (npm test)
    no_report: bool,
}

/// Twee teksten naast elkaar vergelijken.
struct Compare {
    title: String,
    left_title: String,
    right_title: String,
    rows: Vec<SRow>,
    jump: Option<usize>,
}

impl Compare {
    fn new(title: String, left_title: String, right_title: String, left: &str, right: &str) -> Self {
        Compare { title, left_title, right_title, rows: srows(left, right), jump: None }
    }
}

/// Rij van een vergelijking: (regelnummer 0-gebaseerd, tekst) links en rechts.
struct SRow {
    left: Option<(usize, String)>,
    right: Option<(usize, String)>,
}

impl SRow {
    fn changed(&self) -> bool {
        match (&self.left, &self.right) {
            (Some(a), Some(b)) => a.1 != b.1,
            _ => true,
        }
    }
}

fn srows(left: &str, right: &str) -> Vec<SRow> {
    let d = history::diff_lines(left, right);
    history::side_by_side(&d)
        .into_iter()
        .map(|r| SRow { left: r.left.map(|(n, t)| (n, t.to_string())), right: r.right.map(|(n, t)| (n, t.to_string())) })
        .collect()
}

/// Eerste rij van elk blok wijzigingen.
fn change_starts(rows: &[SRow]) -> Vec<usize> {
    (0..rows.len()).filter(|&i| rows[i].changed() && (i == 0 || !rows[i - 1].changed())).collect()
}

/// Tekent een vergelijking naast elkaar (links oud, rechts nieuw). `jump` scrolt naar een rij.
fn side_by_side_ui(ui: &mut egui::Ui, rows: &[SRow], font: &FontId, id: &str, height: f32, jump: &mut Option<usize>) {
    let row_h = ui.fonts(|f| f.row_height(font)) + 2.0;
    let cw = ui.fonts(|f| f.glyph_width(font, '0'));
    let maxn = rows.iter().filter_map(|r| r.left.as_ref().map(|x| x.0).max(r.right.as_ref().map(|x| x.0))).max().unwrap_or(0) + 1;
    let num_w = maxn.to_string().len() as f32 * cw + 12.0;
    let mut sa = egui::ScrollArea::vertical().id_source(id).max_height(height).auto_shrink([false, false]);
    if let Some(j) = jump.take() {
        sa = sa.vertical_scroll_offset((j as f32 * row_h - height / 3.0).max(0.0));
    }
    sa.show_rows(ui, row_h, rows.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for r in &rows[range] {
            let (rect, _) = ui.allocate_exact_size(vec2(w, row_h), Sense::hover());
            let half = (w - 6.0) / 2.0;
            let changed = r.changed();
            for (side, x0, bg) in [(&r.left, rect.left(), th().diff_del_bg), (&r.right, rect.left() + half + 6.0, th().diff_add_bg)] {
                let cell = Rect::from_min_size(pos2(x0, rect.top()), vec2(half, row_h));
                let p = ui.painter_at(cell);
                match side {
                    Some((n, t)) => {
                        if changed {
                            p.rect_filled(cell, 0.0, bg);
                        }
                        p.text(pos2(cell.left() + num_w - 6.0, cell.center().y), Align2::RIGHT_CENTER, (n + 1).to_string(), font.clone(), th().gutter_text);
                        p.text(pos2(cell.left() + num_w + 4.0, cell.center().y), Align2::LEFT_CENTER, t.replace('\t', "    "), font.clone(), th().text);
                    }
                    None => {
                        p.rect_filled(cell, 0.0, th().panel_dark);
                    }
                }
            }
            ui.painter().line_segment(
                [pos2(rect.left() + half + 3.0, rect.top()), pos2(rect.left() + half + 3.0, rect.bottom())],
                Stroke::new(1.0_f32, th().separator),
            );
        }
    });
}

#[derive(Clone)]
struct CompItem {
    label: String,
    detail: String,
    badge: &'static str,
    insert: String,
    snippet: bool,
    /// vervangbereik (tekenindexen) volgens de taalserver
    start: Option<usize>,
    end: Option<usize>,
    /// extra bewerkingen (bijv. een `use`-regel), tekenindexen
    extra: Vec<(usize, usize, String)>,
    filter: String,
    sort: String,
    /// live template (afkorting in `label`)
    template: bool,
}

impl CompItem {
    fn word(w: String) -> CompItem {
        CompItem {
            badge: if w.starts_with('$') { "v" } else { "" },
            label: w.clone(),
            detail: String::new(),
            insert: w.clone(),
            snippet: false,
            start: None,
            end: None,
            extra: Vec::new(),
            filter: w.clone(),
            sort: w,
            template: false,
        }
    }
}

struct Completion {
    items: Vec<CompItem>,
    sel: usize,
    start: usize,
}

/// Laatste aanvulresultaat van de taalserver voor een tab.
struct LspComp {
    uid: u64,
    items: Vec<CompItem>,
}

#[derive(Default)]
struct Hover {
    /// (tab-uid, regel, beginkolom van het woord in glyphs)
    key: Option<(u64, usize, usize)>,
    pos16: (usize, usize),
    since: f64,
    sent: bool,
    seq: u64,
    text: Option<String>,
    quick: bool,
}

type GitResult = Result<String, String>;

#[derive(Default)]
struct GitState {
    /// root van de repository (None = geen repo)
    root: Option<PathBuf>,
    checked_root: bool,
    status: git::Status,
    /// path_key(absoluut pad) → wijziging
    by_path: HashMap<String, git::Change>,
    unchecked: HashSet<String>,
    message: String,
    sel: Option<String>,
    diff: Option<(String, String)>,
    diff_rx: Option<Receiver<(String, String)>>,
    busy: Option<(String, Receiver<GitResult>, bool)>,
    status_rx: Option<Receiver<(Option<PathBuf>, Result<git::Status, String>, GitOpState)>>,
    /// path_key → (HEAD-oid, inhoud in HEAD)
    head: HashMap<String, (String, Option<String>)>,
    head_req: HashSet<String>,
    head_rx: Option<Receiver<(String, String, Option<String>)>>,
    head_tx: Option<std::sync::mpsc::Sender<(String, String, Option<String>)>>,
    refreshed: Option<Instant>,
    log: Vec<(String, bool)>,
    focus_msg: bool,
    branches: Vec<String>,
    /// rechterhelft van het git-paneel
    view: GitView,
    commits: Vec<git::Commit>,
    /// log alleen voor dit bestand (repo-relatief)
    log_file: Option<String>,
    log_rx: Option<Receiver<Result<Vec<git::Commit>, String>>>,
    /// geselecteerde commit of stash en de bijbehorende `git show`
    commit_sel: Option<String>,
    show: Option<(String, String)>,
    show_rx: Option<Receiver<(String, String)>>,
    stashes: Vec<git::Stash>,
    stash_rx: Option<Receiver<Result<Vec<git::Stash>, String>>>,
    stash_msg: String,
    /// lopende merge/rebase/cherry-pick: (omschrijving, opdracht om af te breken)
    op: GitOpState,
}

type GitOpState = Option<(&'static str, &'static [&'static str])>;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum GitView {
    #[default]
    Changes,
    Log,
    Stash,
}

/// Actie uit de conflictbalk boven de editor.
enum ConflictAct {
    Goto(usize),
    Pick(git::Conflict, git::Pick),
    Resolved,
}

/// Voert `f` uit op een achtergrondthread en hertekent als het klaar is.
fn bg<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    let c = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        c.request_repaint();
    });
    rx
}

enum Dialog {
    NewEntry { dir: PathBuf, name: String, is_dir: bool, focus: bool },
    Rename { path: PathBuf, name: String, focus: bool },
    Delete { path: PathBuf },
    CloseTab { idx: usize },
    /// Bestand met niet-opgeslagen wijzigingen is buiten SuosStorm gewijzigd
    ExternalChange { uid: u64 },
    Quit,
    GotoLine { input: String, focus: bool },
    Settings,
    Shortcuts,
    About,
    GitRollback { files: Vec<git::FileStatus> },
    /// Bevestiging voor een git-opdracht die niet ongedaan kan worden (titel, tekst, knop, opdrachten)
    GitConfirm { title: String, text: String, button: String, cmds: Vec<Vec<String>> },
    /// Voorwaarde en aantal van een breakpoint (regel 1-gebaseerd)
    EditBreakpoint { path: PathBuf, line: usize, cond: String, hits: String, focus: bool },
    /// Overzicht van alle breakpoints
    Breakpoints,
    NewBranch { name: String, focus: bool },
    /// Lokale geschiedenis van tab `uid`: versies (nieuwste eerst), selectie, geladen versie
    History { uid: u64, list: Vec<(u64, PathBuf)>, sel: usize, old: Option<(usize, String)>, sides: bool },
    /// Symbool hernoemen: oude naam, nieuwe naam, positie (tekenindex), tab-uid
    RenameSymbol { old: String, name: String, ci: usize, uid: u64, focus: bool },
    /// Live templates bewerken (index van de gekozen template)
    Templates { sel: usize },
    /// Sneltoetsen aanpassen
    Keymap { filter: String },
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
    /// (server, pad)
    Upload(String, PathBuf),
    Download(String, PathBuf),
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
    http: HttpState,
    tests: TestState,
    compare: Option<Compare>,
    /// actieve terminal; de andere staan in `term_tabs` (de plek van de actieve is `None`)
    term: Term,
    term_tabs: Vec<Option<Term>>,
    term_i: usize,
    bottom: Bottom,
    completion: Option<Completion>,
    /// Selectie uitbreiden: (tab-uid, eerdere selecties, laatst gezette selectie)
    sel_hist: (u64, Vec<(usize, usize)>, (usize, usize)),
    /// parameterinfo: (tab-uid, signatuur); gevraagd: (tab-uid, volgnummer)
    sig: Option<(u64, lsp::Signature)>,
    sig_seq: u64,
    sig_want: Option<(u64, u64)>,
    /// quick fixes: popup (tab-uid, acties, selectie); gevraagd: (tab-uid, volgnummer)
    actions: Option<(u64, Vec<lsp::CodeAction>, usize)>,
    act_seq: u64,
    act_want: Option<(u64, u64)>,
    /// soort van de laatst gevraagde code actions (None = alles, Some("refactor"))
    act_only: Option<&'static str>,
    /// editor naast elkaar: tab (uid) in het andere vak, en staat dat vak rechts?
    split: Option<u64>,
    split_right: bool,
    /// actieve tab (uid) in het vorige frame
    split_last: u64,
    /// plek van het linker- en rechtervak (laatste frame)
    split_rects: [Rect; 2],
    /// zonder venster (tests): geen dialogen van Windows openen, die zouden blijven wachten
    headless: bool,
    /// symbool onder de cursor: (tab-uid, rev, bereiken als (regel, tekenkolom))
    doc_hl: Option<(u64, u64, Vec<((usize, usize), (usize, usize))>)>,
    /// laatste cursorstand voor documentHighlight: (uid, rev, cursor, sinds, verstuurd)
    doc_hl_req: (u64, u64, usize, f64, bool),
    /// projectsymbolen: (volgnummer, zoekterm, resultaten)
    ws_syms: (u64, String, Vec<lsp::WsSymbol>),
    /// woord waarvoor gebruik/implementaties gezocht worden
    nav_word: String,
    /// .gitignore-regels van het project (voor de boom)
    gitignore: project::GitIgnore,
    /// lokale geschiedenis (None als er geen opslagmap is)
    history: Option<history::History>,
    /// TODO/FIXME in het project
    todos: Vec<project::Hit>,
    todo_rx: Option<Receiver<Vec<project::Hit>>>,
    todo_scanned: bool,
    dialog: Option<Dialog>,
    pending: Vec<Action>,
    pending_project: Option<PathBuf>,
    status: Option<(String, Instant, bool)>,
    focus_editor: bool,
    allow_close: bool,
    /// bijwerken via GitHub Releases
    upd: updates::UpdState,
    /// spellingcontrole van het systeem (pas bij eerste gebruik aangemaakt)
    speller: Option<spell::Speller>,
    /// databasevenster
    db: dbui::DbState,
    /// paneel Deployment
    deploy: deployui::DeployState,
    /// paneel Claude Code
    claude: claudeui::ClaudeState,
    /// het `/buddy`-maatje naast de invoer van Claude
    buddy: buddyui::BuddyState,
    /// venster voor browserdebuggen open
    browser_dlg: bool,
    /// laatste controle op wijzigingen van buitenaf
    disk_checked: Instant,
    window_focused: bool,
    shift_down: bool,
    shift_dirty: bool,
    last_shift_tap: f64,
    title: String,
    structure_filter: String,
    lsp: lsp::Lsp,
    /// servers waarvoor al een melding "niet gevonden" is getoond
    lsp_notified: HashSet<&'static str>,
    comp_seq: u64,
    /// openstaand aanvulverzoek (tab-uid, volgnummer)
    comp_wanted: Option<(u64, u64)>,
    lsp_comp: Option<LspComp>,
    hover: Hover,
    git: GitState,
    /// tabs (uid) met annotaties aan, en de annotaties per tab: (rev, regels)
    blame_on: HashSet<u64>,
    blame: HashMap<u64, (u64, Arc<Vec<git::BlameLine>>)>,
    blame_rx: Option<Receiver<(u64, u64, Result<Vec<git::BlameLine>, String>)>>,
    /// (uid, rev, tijdstip) van de laatste wijziging, om pas na even niet typen te annoteren
    blame_wait: (u64, u64, f64),
    dbg: debug::Debugger,
    dbg_eval: String,
    dbg_watch: String,
    /// uitgeklapte variabelen (fullname)
    dbg_open: HashSet<String>,
    /// tijdstip waarop "debuggen" een script startte (voor de melding als Xdebug niet verbindt)
    dbg_run: Option<Instant>,
    brand: Brand,
    /// gebied van de afbeeldingsviewer in het vorige frame (Ctrl+scrollwiel zoomt daar de afbeelding)
    zoom_rect: Option<Rect>,
    /// Gebied van de tekst van de laatst getekende editor (zonder kantlijn).
    editor_rect: Rect,
    /// afbeeldingen in het Markdown-voorbeeld: pad → texture (None = niet te laden)
    md_images: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// Alt+klik of Alt+slepen (kolomselectie) die bezig is
    col_drag: Option<cursors::ColDrag>,
    /// uitgeklapte template of Emmet-afkorting met invulplekken
    tpl: Option<templates::Session>,
    /// *Sneltoetsen aanpassen*: actie waarvoor de volgende toets wordt vastgelegd
    key_capture: Option<Action>,
    /// balk 'beperkte modus' weggeklikt voor dit project
    trust_hidden: bool,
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

/// Alle cursors van een tab: die van egui (primair) plus de extra.
fn carets_of(ctx: &egui::Context, t: &Tab) -> multi::Carets {
    let n = t.text.chars().count();
    let p = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
    let mut list = vec![(p.0.min(n), p.1.min(n))];
    list.extend(t.extra.iter().map(|&(a, b)| (a.min(n), b.min(n))));
    multi::normalize(&multi::Carets { list, primary: 0 })
}

fn store_carets(ctx: &egui::Context, t: &mut Tab, c: &multi::Carets) {
    let m = c.main();
    t.sel = m;
    set_sel(ctx, t.editor_id(), m.0, m.1);
    t.extra = c.extra();
}

/// `hidden`: bytebereiken van ingeklapte regels; die krijgen regelhoogte 0 en zijn onzichtbaar.
fn build_job(text: &str, lang: Lang, q: Option<&edit::Query>, font: &FontId, hidden: &[(usize, usize)]) -> LayoutJob {
    let spans = highlight::highlight(text, lang);
    let marks = q.and_then(|q| q.matcher().ok()).map(|m| m.find_all(text)).unwrap_or_default();
    let segs = highlight::segments(&spans, &marks);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut hi = 0;
    for (a, b, k, m) in segs {
        let fmt = TextFormat {
            font_id: font.clone(),
            color: kind_color(k),
            background: if m { th().mark_bg } else { Color32::TRANSPARENT },
            italics: k == Kind::Comment,
            ..Default::default()
        };
        // segment opsplitsen langs de verborgen bereiken
        let mut pos = a;
        while pos < b {
            while hi < hidden.len() && hidden[hi].1 <= pos {
                hi += 1;
            }
            let (end, hide) = match hidden.get(hi) {
                Some(&(hs, he)) if hs <= pos => (he.min(b), true),
                Some(&(hs, _)) => (hs.min(b), false),
                None => (b, false),
            };
            let f = if hide {
                TextFormat { color: Color32::TRANSPARENT, background: Color32::TRANSPARENT, line_height: Some(0.0), ..fmt.clone() }
            } else {
                fmt.clone()
            };
            job.append(&text[pos..end], 0.0, f);
            pos = end;
        }
    }
    if job.sections.is_empty() {
        job.append("", 0.0, TextFormat { font_id: font.clone(), color: th().text, ..Default::default() });
    }
    job
}

struct Loaded {
    text: String,
    crlf: bool,
    bom: bool,
    read_only: bool,
    enc: Enc,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn load_file(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if project::is_binary(&bytes) {
        return Err("binair bestand, wordt niet geopend".into());
    }
    // geen geldige UTF-8: als Windows-1252 lezen (omkeerbaar, dus gewoon bewerkbaar)
    let (mut text, enc) = match String::from_utf8(bytes) {
        Ok(s) => (s, Enc::Utf8),
        Err(e) => (project::decode_1252(e.as_bytes()), Enc::Win1252),
    };
    let read_only = false;
    let bom = text.starts_with('\u{feff}');
    if bom {
        text.remove(0);
    }
    let crlf = text.contains("\r\n");
    if crlf {
        text = text.replace("\r\n", "\n");
    }
    Ok(Loaded { text, crlf, bom, read_only, enc })
}

// ───────────────────────────── Huisstijl ─────────────────────────────

/// Door `build.rs` gemaakte afbeeldingen (uit assets/SuosStorm_icon.png en _full.png).
/// Gezicht-uitsnede (64 px): venster-, taakbalk- en menubalkicoon (leesbaar op klein formaat).
const ICON_SMALL_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_small.png"));
const LOGO_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.png"));

/// PNG → (breedte, hoogte, RGBA).
fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

/// Venster- en taakbalkicoon.
fn app_icon() -> egui::IconData {
    match decode_png(ICON_SMALL_PNG) {
        Some((w, h, rgba)) => egui::IconData { rgba, width: w, height: h },
        None => egui::IconData::default(),
    }
}

fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let (w, h, rgba) = decode_png(bytes)?;
    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    Some(ctx.load_texture(name, img, opts))
}

/// Logo en klein icoon als textures (eenmalig geladen).
struct Brand {
    logo: Option<egui::TextureHandle>,
    icon: Option<egui::TextureHandle>,
}

impl Brand {
    fn load(ctx: &egui::Context) -> Brand {
        Brand { logo: load_texture(ctx, "suos_logo", LOGO_PNG), icon: load_texture(ctx, "suos_icon", ICON_SMALL_PNG) }
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut mono: Vec<PathBuf> = Vec::new();
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        mono.push(Path::new(&la).join("Microsoft/Windows/Fonts/JetBrainsMono-Regular.ttf"));
    }
    mono.push(PathBuf::from("C:\\Windows\\Fonts\\JetBrainsMono-Regular.ttf"));
    mono.push(PathBuf::from("C:\\Windows\\Fonts\\consola.ttf"));
    // macOS en Linux (Ubuntu/Mint)
    if let Ok(home) = std::env::var("HOME") {
        mono.push(Path::new(&home).join("Library/Fonts/JetBrainsMono-Regular.ttf"));
        mono.push(Path::new(&home).join(".local/share/fonts/JetBrainsMono-Regular.ttf"));
    }
    for p in [
        "/Library/Fonts/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ] {
        mono.push(PathBuf::from(p));
    }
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
    let ui_font = ["C:\\Windows\\Fonts\\segoeui.ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
        .iter()
        .find_map(|p| std::fs::read(p).ok());
    if let Some(b) = ui_font {
        fonts.font_data.insert("suos_ui".into(), egui::FontData::from_owned(b));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "suos_ui".into());
    }
    // Reserve voor symbolen (⎇, ✖, ⚠, …) die niet in de hoofdlettertypen staan
    let sym_font = ["C:\\Windows\\Fonts\\seguisym.ttf", "/System/Library/Fonts/Apple Symbols.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
        .iter()
        .find_map(|p| std::fs::read(p).ok());
    if let Some(b) = sym_font {
        fonts.font_data.insert("suos_sym".into(), egui::FontData::from_owned(b));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("suos_sym".into());
        }
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let t = th();
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = th().panel;
    v.override_text_color = Some(t.text);
    v.window_rounding = egui::Rounding::same(10.0);
    v.menu_rounding = egui::Rounding::same(8.0);
    v.window_stroke = Stroke::new(1.0_f32, if t.fancy { alpha(t.accent, 110) } else { t.border });
    v.window_shadow = egui::epaint::Shadow { offset: vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: if t.fancy { alpha(t.accent, 45) } else { Color32::from_black_alpha(90) } };
    v.popup_shadow = egui::epaint::Shadow { offset: vec2(0.0, 6.0), blur: 16.0, spread: 0.0, color: if t.fancy { alpha(t.accent2, 35) } else { Color32::from_black_alpha(70) } };
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = egui::Rounding::same(6.0);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, if t.fancy { alpha(t.accent, 160) } else { t.border });
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.open.bg_fill = t.widget_hover;
    v.text_cursor.stroke = Stroke::new(2.0_f32, t.accent);
    v.window_fill = th().panel;
    v.extreme_bg_color = th().editor_bg;
    v.faint_bg_color = th().panel_dark;
    v.code_bg_color = th().editor_bg;
    v.hyperlink_color = th().accent;
    v.selection.bg_fill = th().selection;
    v.selection.stroke = Stroke::new(1.0_f32, th().heading);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, th().border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, th().text);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, th().text);
    v.widgets.inactive.bg_fill = th().widget;
    v.widgets.inactive.weak_bg_fill = th().widget;
    v.widgets.hovered.bg_fill = th().widget_hover;
    v.widgets.hovered.weak_bg_fill = th().widget_hover;
    v.widgets.active.bg_fill = th().widget_active;
    v.widgets.active.weak_bg_fill = th().widget_active;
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
        Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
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
    let st = Stroke::new(1.3_f32, col);
    p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
    p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
}

fn value_color(v: &debug::Var) -> Color32 {
    match v.typ.as_str() {
        "string" => th().string,
        "int" | "float" => th().number,
        "bool" | "null" | "uninitialized" => th().keyword,
        "array" | "object" => th().typ,
        _ => th().text,
    }
}

/// Eén variabele (met uitklapbare kinderen) in het debugpaneel.
fn var_tree(ui: &mut egui::Ui, v: &debug::Var, depth: usize, open: &mut HashSet<String>, expand: &mut Vec<String>) {
    let is_open = open.contains(&v.fullname);
    ui.horizontal(|ui| {
        ui.add_space(6.0 + depth as f32 * 16.0);
        if v.has_children {
            let r = ui.add(egui::Label::new(RichText::new(if is_open { "▾" } else { "▸" }).color(th().text_dim)).sense(Sense::click()));
            if r.clicked() {
                if is_open {
                    open.remove(&v.fullname);
                } else {
                    open.insert(v.fullname.clone());
                    if v.children.len() < v.numchildren {
                        expand.push(v.fullname.clone());
                    }
                }
            }
        } else {
            ui.add_space(12.0);
        }
        ui.label(RichText::new(&v.name).monospace().color(th().variable));
        ui.label(RichText::new("=").monospace().color(th().text_dim));
        let r = ui.label(RichText::new(v.summary()).monospace().color(value_color(v)));
        if v.typ == "string" && v.value.len() > 60 {
            r.on_hover_text(&v.value);
        }
        if !v.typ.is_empty() && v.typ != "object" {
            ui.label(RichText::new(&v.typ).small().color(th().text_dim));
        }
    });
    if is_open {
        for c in &v.children {
            var_tree(ui, c, depth + 1, open, expand);
        }
        if v.children.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(34.0 + depth as f32 * 16.0);
                ui.spinner();
            });
        }
    }
}

/// Golflijn (zoals in PhpStorm) van x0 tot x1 op hoogte y.
fn paint_squiggle(p: &egui::Painter, x0: f32, x1: f32, y: f32, col: Color32) {
    let step = 2.0;
    let mut pts = Vec::new();
    let mut x = x0;
    let mut up = false;
    while x <= x1 {
        pts.push(pos2(x, if up { y - 1.5 } else { y + 0.5 }));
        up = !up;
        x += step;
    }
    if pts.len() >= 2 {
        p.add(Shape::line(pts, Stroke::new(1.0_f32, col)));
    }
}

/// Haalt inline-markdown weg: `code`, _nadruk_, *nadruk* en escapes (\_). Underscores
/// binnen woorden (zoals in `$mijn_var`) blijven staan.
fn md_inline(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' && i + 1 < c.len() && "_*`[]()#<>\\".contains(c[i + 1]) {
            out.push(c[i + 1]);
            i += 2;
            continue;
        }
        if ch == '`' {
            i += 1;
            continue;
        }
        if ch == '_' || ch == '*' {
            let prev = if i > 0 { c[i - 1].is_alphanumeric() } else { false };
            let next = c.get(i + 1).map(|x| x.is_alphanumeric()).unwrap_or(false);
            if !(prev && next) {
                i += 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// Inhoud van de hover-tooltip: meldingen en (markdown-achtige) documentatie.
fn hover_contents(ui: &mut egui::Ui, diags: &[&lsp::Diag], doc: Option<&str>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    for d in diags {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(sev_icon(d.severity)).color(sev_color(d.severity)));
            ui.label(RichText::new(&d.message).color(th().heading));
            if !d.source.is_empty() {
                ui.label(RichText::new(&d.source).small().color(th().text_dim));
            }
        });
    }
    let Some(doc) = doc else { return };
    if !diags.is_empty() {
        ui.separator();
    }
    let mut total = 0;
    for (i, part) in doc.split("```").enumerate() {
        if total > 4000 {
            ui.label(RichText::new("…").color(th().text_dim));
            break;
        }
        total += part.len();
        if i % 2 == 1 {
            // codeblok: eerste regel is de taal
            let code = part.split_once('\n').map(|x| x.1).unwrap_or(part).trim_end();
            let code = code.strip_prefix("<?php").unwrap_or(code).trim();
            if code.is_empty() {
                continue;
            }
            egui::Frame::none()
                .fill(th().editor_bg)
                .rounding(3.0)
                .inner_margin(Margin::symmetric(6.0, 4.0))
                .show(ui, |ui| {
                    let s: String = code.lines().take(30).collect::<Vec<_>>().join("\n");
                    ui.label(RichText::new(s).monospace().color(th().text));
                });
        } else {
            let txt = md_inline(
                &part
                    .replace("**", "")
                    .replace("__", "")
                    .replace("&nbsp;", " ")
                    .replace("<br>", "\n"),
            );
            let txt = txt.trim();
            if txt.is_empty() {
                continue;
            }
            for para in txt.split("\n\n").take(20) {
                let p = para.trim();
                if p == "---" || p == "***" {
                    ui.separator();
                } else if !p.is_empty() {
                    ui.label(RichText::new(p.trim_start_matches('#').trim()).color(th().text));
                }
            }
        }
    }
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
        let persist: Persist = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        theme::set(&persist.theme);
        setup_style(&cc.egui_ctx);
        let mut app = Self::build(&cc.egui_ctx, persist);
        app.start(&cc.egui_ctx);
        app
    }

    /// De app zonder venster en zonder opdrachtregel (ook gebruikt door de tests).
    fn build(egui_ctx: &egui::Context, persist: Persist) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let shell = if terminal::SHELLS.iter().any(|s| s.0 == persist.shell) { persist.shell.clone() } else { terminal::SHELLS[0].0.to_string() };
        if let Some(d) = eframe::storage_dir(APP_NAME) {
            db::set_drivers_dir(d.join("drivers"));
        }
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
            term: Term::new("1".into(), cwd, shell),
            term_tabs: vec![None],
            http: HttpState::default(),
            tests: TestState::default(),
            compare: None,
            term_i: 0,
            bottom: Bottom::Terminal,
            completion: None,
            sel_hist: (0, Vec::new(), (0, 0)),
            sig: None,
            sig_seq: 0,
            sig_want: None,
            actions: None,
            act_seq: 0,
            act_want: None,
            act_only: None,
            split: None,
            split_right: true,
            split_last: 0,
            split_rects: [Rect::NOTHING; 2],
            headless: false,
            doc_hl: None,
            doc_hl_req: (0, 0, 0, 0.0, true),
            ws_syms: (0, String::new(), Vec::new()),
            nav_word: String::new(),
            gitignore: project::GitIgnore::default(),
            history: eframe::storage_dir(APP_NAME).map(|d| history::History::new(d.join("geschiedenis"))),
            todos: Vec::new(),
            todo_rx: None,
            todo_scanned: false,
            dialog: None,
            pending: Vec::new(),
            pending_project: None,
            status: None,
            focus_editor: false,
            allow_close: false,
            upd: Default::default(),
            speller: None,
            db: Default::default(),
            deploy: Default::default(),
            claude: Default::default(),
            buddy: Default::default(),
            browser_dlg: false,
            disk_checked: Instant::now(),
            window_focused: true,
            shift_down: false,
            shift_dirty: false,
            last_shift_tap: -10.0,
            title: String::new(),
            structure_filter: String::new(),
            lsp: lsp::Lsp::new(Self::repaint_fn(egui_ctx)),
            lsp_notified: HashSet::new(),
            comp_seq: 0,
            comp_wanted: None,
            lsp_comp: None,
            hover: Hover::default(),
            git: GitState::default(),
            blame_on: HashSet::new(),
            blame: HashMap::new(),
            blame_rx: None,
            blame_wait: (0, 0, 0.0),
            dbg: debug::Debugger::new(Self::repaint_fn(egui_ctx)),
            dbg_eval: String::new(),
            dbg_watch: String::new(),
            dbg_open: HashSet::new(),
            dbg_run: None,
            brand: Brand::load(egui_ctx),
            zoom_rect: None,
            editor_rect: Rect::NOTHING,
            md_images: HashMap::new(),
            col_drag: None,
            tpl: None,
            key_capture: None,
            trust_hidden: false,
        };
        app.migrate_trust();
        // "Alles toestaan" (ook opdrachten) blijft niet over een herstart heen staan
        if app.persist.claude_mode == claude::Mode::Bypass {
            app.persist.claude_mode = claude::Mode::AcceptEdits;
        }
        app.lsp.enabled = app.persist.lsp_enabled;
        app.lsp.overrides = app.persist.lsp_cmds.clone();
        {
            let (tx, rx) = channel();
            app.git.head_tx = Some(tx);
            app.git.head_rx = Some(rx);
        }
        app
    }

    /// Opdrachtregel en vorige sessie verwerken.
    fn start(&mut self, ctx: &egui::Context) {
        let app = self;

        // Opdrachtregel: suosstorm.exe <map|bestand>…
        // Opdrachtregel: --thema <vice|neon|ocean|darcula>
        let mut raw: Vec<String> = std::env::args().skip(1).collect();
        let after_update = raw.iter().any(|a| a == "--na-update");
        raw.retain(|a| a != "--na-update");
        if !app.headless {
            app.update_start(ctx, after_update);
        }
        if let Some(i) = raw.iter().position(|a| a == "--thema" || a == "--theme") {
            if let Some(id) = raw.get(i + 1).cloned() {
                app.apply_theme(ctx, &id);
                raw.drain(i..=i + 1);
            } else {
                raw.remove(i);
            }
        }
        let args: Vec<PathBuf> = raw.into_iter().map(PathBuf::from).collect();
        if !args.is_empty() {
            for a in args {
                if a.is_dir() {
                    app.open_project(a, ctx);
                } else if a.is_file() {
                    app.open_file(&a, None);
                }
            }
        } else if app.persist.restore_session {
            if let Some(p) = app.persist.last_project.clone() {
                if p.is_dir() {
                    app.open_project(p, ctx);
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
    }

    /// Een bestandsdialoog van Windows, behalve zonder venster (tests).
    fn file_dialog(&self) -> Option<rfd::FileDialog> {
        (!self.headless).then(rfd::FileDialog::new)
    }

    fn set_status(&mut self, s: impl Into<String>, error: bool) {
        self.status = Some((s.into(), Instant::now(), error));
    }

    /// Inspringing voor tab `idx`: (breedte, tabs). .editorconfig gaat voor de instelling
    /// per taal, die weer voor de algemene instelling.
    fn indent_of(&self, idx: usize) -> (usize, bool) {
        let (mut n, mut tabs) = (self.persist.indent, self.persist.use_tabs);
        if let Some(t) = self.tabs.get(idx) {
            if let Some(&(ln, lt)) = self.persist.lang_indent.get(t.lang.name()) {
                (n, tabs) = (ln, lt);
            }
            if let Some(x) = t.ec.tabs {
                tabs = x;
            }
            if let Some(x) = t.ec.indent() {
                n = x;
            }
        }
        (n.clamp(1, 16), tabs)
    }

    fn indent_unit(&self) -> String {
        match self.indent_of(self.active) {
            (_, true) => "\t".into(),
            (n, false) => " ".repeat(n),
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
        self.gitignore = project::GitIgnore::new(&root);
        self.todos.clear();
        self.todo_scanned = false;
        self.term.cwd = root.clone();
        push_recent(&mut self.persist.recent_projects, &root, 15);
        self.persist.last_project = Some(root.clone());
        self.persist.show_project = true;
        self.reindex(ctx);
        self.trust_hidden = false;
        self.sync_lsp_enabled();
        self.lsp.set_root(Some(root.clone()));
        for t in &mut self.tabs {
            t.lsp_path = None;
        }
        self.git = GitState { head_tx: self.git.head_tx.take(), head_rx: self.git.head_rx.take(), ..Default::default() };
        self.git_refresh(ctx);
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
        } else if media::is_image(path) {
            match viewer::ImageTab::load(path) {
                Ok(img) => {
                    let uid = self.next_uid;
                    self.next_uid += 1;
                    let mut t = Tab::new(uid, Some(path.to_path_buf()), String::new(), Lang::Plain);
                    t.read_only = true;
                    t.disk = mtime(path);
                    t.image = Some(img);
                    self.tabs.push(t);
                    self.active = self.tabs.len() - 1;
                }
                Err(e) => {
                    self.set_status(format!("Kan {} niet openen: {e}", path.display()), true);
                    return;
                }
            }
        } else {
            match load_file(path) {
                Ok(l) => {
                    let uid = self.next_uid;
                    self.next_uid += 1;
                    if l.enc == Enc::Win1252 {
                        self.set_status("Geen geldige UTF-8: geopend als Windows-1252", false);
                    }
                    let ec = editorconfig::for_file(path);
                    let mut t = Tab::new(uid, Some(path.to_path_buf()), l.text, Lang::from_path(path));
                    t.crlf = if t.text.contains('\n') { l.crlf } else { ec.crlf.unwrap_or(l.crlf || cfg!(windows)) };
                    t.bom = l.bom;
                    t.read_only = l.read_only;
                    t.enc = l.enc;
                    t.ec = ec;
                    t.disk = mtime(path);
                    self.tabs.push(t);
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
        self.tabs.push(Tab::new(uid, None, String::new(), Lang::Plain));
        self.active = self.tabs.len() - 1;
        self.focus_editor = true;
    }

    fn save_tab(&mut self, idx: usize, ask_path: bool) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        // afbeeldingen worden niet bewerkt
        if self.tabs[idx].image.is_some() {
            return true;
        }
        let need_path = ask_path || self.tabs[idx].path.is_none();
        if need_path {
            let Some(dlg) = self.file_dialog() else { return false };
            let mut dlg = dlg.set_file_name(self.tabs[idx].title());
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
        // Opmaken bij opslaan (wacht kort op de taalserver; lukt dat niet, dan gewoon opslaan)
        if self.persist.format_on_save && !self.tabs[idx].read_only {
            if let Some(p) = self.tabs[idx].path.clone() {
                if self.lsp.caps(&p).0 {
                    self.lsp_sync(Some(idx));
                    let (uid, rev) = (self.tabs[idx].uid, self.tabs[idx].rev);
                    let (n, spaces) = { let (n, t) = self.indent_of(idx); (n, !t) };
                    if let Some(edits) = self.lsp.format_sync(&p, n, spaces, uid, rev, Duration::from_millis(1500)) {
                        if !edits.is_empty() {
                            self.apply_format(uid, rev, edits);
                        }
                    }
                }
            }
        }
        let t = &mut self.tabs[idx];
        if t.read_only {
            self.set_status("Dit bestand is alleen-lezen (geen geldige UTF-8)", true);
            return false;
        }
        // .editorconfig: witruimte aan regeleinden en regeleinde aan het eind
        if t.ec.trim_trailing == Some(true) || t.ec.final_newline == Some(true) {
            let before = t.text.len();
            let mut c = t.sel.1;
            if t.ec.trim_trailing == Some(true) {
                c = edit::trim_trailing_ws(&mut t.text, c);
            }
            if t.ec.final_newline == Some(true) && !t.text.is_empty() && !t.text.ends_with('\n') {
                t.text.push('\n');
            }
            if t.text.len() != before {
                t.rev += 1;
                t.sel = (c, c);
                t.pending_sel = Some((c, c));
            }
        }
        let path = t.path.clone().unwrap_or_default();
        let mut out = if t.crlf { t.text.replace('\n', "\r\n") } else { t.text.clone() };
        if t.bom && t.enc == Enc::Utf8 {
            out.insert(0, '\u{feff}');
        }
        let bytes = match t.enc {
            Enc::Utf8 => out.into_bytes(),
            Enc::Win1252 => match project::encode_1252(&out) {
                Ok(b) => b,
                Err(c) => {
                    self.set_status(format!("Niet opgeslagen: ‘{c}’ past niet in Windows-1252. Kies UTF-8 in de statusbalk."), true);
                    return false;
                }
            },
        };
        match std::fs::write(&path, bytes) {
            Ok(_) => {
                t.dirty = false;
                t.disk = mtime(&path);
                if let Some(h) = &self.history {
                    let _ = h.record(&path, &t.text);
                }
                let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if name == ".editorconfig" {
                    for t in &mut self.tabs {
                        if let Some(p) = &t.path {
                            t.ec = editorconfig::for_file(p);
                        }
                    }
                } else if name == ".gitignore" {
                    if let Some(r) = &self.root {
                        self.gitignore = project::GitIgnore::new(r);
                    }
                    self.tree_cache.clear();
                }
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
                self.deploy.saved.push(path.clone());
                self.lsp_sync(Some(idx));
                self.lsp.did_save(&path);
                self.git.refreshed = None; // status snel opnieuw ophalen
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
        let t = self.tabs.remove(idx);
        if let Some(p) = &t.lsp_path {
            self.lsp.did_close(p);
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        } else if idx < self.active {
            self.active -= 1;
        }
        self.completion = None;
        self.focus_editor = true;
    }

    fn reload_clean_tabs(&mut self) {
        for i in 0..self.tabs.len() {
            if !self.tabs[i].dirty {
                self.reload_tab(i);
            }
        }
    }

    /// Laadt een tab opnieuw van schijf (niet-opgeslagen wijzigingen gaan verloren). `true` als de tekst veranderde.
    fn reload_tab(&mut self, idx: usize) -> bool {
        let Some(t) = self.tabs.get_mut(idx) else { return false };
        let Some(p) = t.path.clone() else { return false };
        if t.image.is_some() {
            t.disk = mtime(&p);
            return match viewer::ImageTab::load(&p) {
                Ok(mut img) => {
                    img.zoom = t.image.as_ref().map(|i| i.zoom).unwrap_or_default();
                    t.image = Some(img);
                    true
                }
                Err(_) => false,
            };
        }
        let Ok(l) = load_file(&p) else { return false };
        t.disk = mtime(&p);
        t.dirty = false;
        if l.text == t.text {
            return false;
        }
        t.text = l.text;
        t.crlf = l.crlf;
        t.bom = l.bom;
        t.read_only = l.read_only;
        t.enc = l.enc;
        t.rev += 1;
        let n = t.text.chars().count();
        let sel = (t.sel.0.min(n), t.sel.1.min(n));
        t.sel = sel;
        t.pending_sel = Some(sel);
        true
    }

    /// Controleert open bestanden op wijzigingen van buitenaf. Ongewijzigde tabs worden
    /// stil herladen; bij niet-opgeslagen wijzigingen volgt een vraag.
    fn check_disk_changes(&mut self) {
        for i in 0..self.tabs.len() {
            let t = &self.tabs[i];
            let Some(p) = &t.path else { continue };
            let Some(m) = mtime(p) else { continue }; // verwijderd of onleesbaar: laten staan
            if t.disk == Some(m) {
                continue;
            }
            if !t.dirty {
                let name = t.title();
                if self.reload_tab(i) {
                    self.set_status(format!("‘{name}’ is buiten SuosStorm gewijzigd en opnieuw geladen"), false);
                }
            } else if self.dialog.is_none() {
                let uid = t.uid;
                self.tabs[i].disk = Some(m); // maar één keer vragen
                self.dialog = Some(Dialog::ExternalChange { uid });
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
                let Some(mut d) = self.file_dialog() else { return };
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
                if let Some(p) = self.file_dialog().and_then(|d| d.pick_folder()) {
                    self.open_project(p, ctx);
                }
            }
            Action::CloseProject => {
                self.root = None;
                self.index.clear();
                self.tree_cache.clear();
                self.persist.last_project = None;
                self.lsp.set_root(None);
                for t in &mut self.tabs {
                    t.lsp_path = None;
                }
                self.git = GitState { head_tx: self.git.head_tx.take(), head_rx: self.git.head_rx.take(), ..Default::default() };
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
            Action::MoveLineUp => self.editor_op(ctx, Op::MoveUp),
            Action::MoveLineDown => self.editor_op(ctx, Op::MoveDown),
            Action::ExpandSelection => self.expand_selection(ctx, true),
            Action::ShrinkSelection => self.expand_selection(ctx, false),
            Action::FindUsages => self.find_usages(ctx),
            Action::GotoImplementation => self.goto_implementation(),
            Action::ParameterInfo => self.param_info(None, false),
            Action::ShowIntentions => self.show_intentions(ctx),
            Action::GotoSymbol => self.open_palette("#"),
            Action::LocalHistory => self.open_history(),
            Action::ToggleBookmark => self.toggle_bookmark(),
            Action::ShowBookmarks => self.open_palette("*"),
            Action::ToggleTodo => self.toggle_bottom(Bottom::Todo),
            Action::RunHttp => self.run_http(ctx),
            Action::ExtractVariable => self.extract_variable(ctx),
            Action::AddNextOccurrence | Action::RemoveOccurrence | Action::SelectAllOccurrences => self.occurrence_action(ctx, a),
            Action::InsertTemplate => self.template_list(ctx),
            Action::EditTemplates => self.dialog = Some(Dialog::Templates { sel: 0 }),
            Action::EditKeymap => self.dialog = Some(Dialog::Keymap { filter: String::new() }),
            Action::CheckUpdates => {
                self.upd.phase = updates::Phase::Idle;
                self.check_updates(ctx, true);
            }
            Action::Refactor => self.show_actions(ctx, Some("refactor")),
            Action::SplitEditor => self.toggle_split(),
            Action::ToggleClaude => self.toggle_claude(ctx),
            Action::AskClaude => self.ask_claude(),
            Action::RunTests => self.run_tests(ctx, String::new()),
            Action::ToggleTests => self.toggle_bottom(Bottom::Tests),
            Action::ToggleDatabase => self.toggle_bottom(Bottom::Database),
            Action::RunSql => self.run_sql(ctx),
            Action::ToggleDeploy => self.toggle_bottom(Bottom::Deploy),
            Action::UploadFile => self.upload_current(ctx),
            Action::CompareWithFile => {
                if let (Some(t), Some(mut d)) = (self.tabs.get(self.active), self.file_dialog()) {
                    if let Some(dir) = t.path.as_ref().and_then(|p| p.parent()).or(self.root.as_deref()) {
                        d = d.set_directory(dir);
                    }
                    if let Some(f) = d.pick_file() {
                        match std::fs::read(&f) {
                            Ok(b) if !project::is_binary(&b) => {
                                let other = String::from_utf8_lossy(&b).replace("\r\n", "\n");
                                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                let me = t.title();
                                let cur = t.text.clone();
                                self.compare = Some(Compare::new(format!("{me} ↔ {name}"), name, me, &other, &cur));
                            }
                            Ok(_) => self.set_status("Dat is een binair bestand", true),
                            Err(e) => self.set_status(format!("Kan niet lezen: {e}"), true),
                        }
                    }
                }
            }
            Action::GitBlame => self.toggle_blame(),
            Action::GitLog => {
                self.git.log_file = None;
                self.open_git_view(ctx, GitView::Log);
            }
            Action::GitFileHistory => {
                let rel = match (&self.git.root, self.tabs.get(self.active).and_then(|t| t.path.clone())) {
                    (Some(r), Some(p)) => git::rel_path(r, &p),
                    _ => None,
                };
                match rel {
                    Some(r) => {
                        self.git.log_file = Some(r);
                        self.open_git_view(ctx, GitView::Log);
                    }
                    None => self.set_status("Dit bestand staat niet in een git-repository", true),
                }
            }
            Action::GitStash => {
                if self.save_all() {
                    let msg = self.git.stash_msg.trim().to_string();
                    let mut c: Vec<String> = vec!["stash".into(), "push".into(), "--include-untracked".into()];
                    if !msg.is_empty() {
                        c.extend(["-m".to_string(), msg]);
                    }
                    self.git.stash_msg.clear();
                    self.git_op(ctx, "Stash", vec![c], None, true);
                    self.git.view = GitView::Stash;
                }
            }
            Action::GitUnstash => {
                if self.save_all() {
                    self.git_op(ctx, "Stash terugzetten", vec![vec!["stash".into(), "pop".into()]], None, true);
                }
            }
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
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset if self.image_zoom(a) => {}
            Action::ZoomIn => self.persist.font_size = (self.persist.font_size + 1.0).min(40.0),
            Action::ZoomOut => self.persist.font_size = (self.persist.font_size - 1.0).max(8.0),
            Action::ZoomReset => self.persist.font_size = 14.0,
            Action::RunFile => self.run_current(ctx),
            Action::StopRun => {
                if self.dbg.session() {
                    self.dbg.stop();
                    self.set_status("Debugsessie gestopt", false);
                }
                if let Some(j) = &self.term.job {
                    j.kill();
                    self.term.lines.push(("Proces gestopt.".into(), TLine::Info));
                }
            }
            Action::PhpServer => {
                let root = self.root.clone().unwrap_or_else(|| self.term.cwd.clone());
                let cmd = format!("php -S localhost:8000 -t {}", terminal::quote(&root.display().to_string()));
                self.persist.show_bottom = true;
                self.bottom = Bottom::Terminal;
                self.term_run(cmd, ctx);
                self.term.lines.push(("Open http://localhost:8000 in je browser.".into(), TLine::Info));
            }
            Action::RefreshProject => {
                self.tree_cache.clear();
                if let Some(r) = &self.root {
                    self.gitignore = project::GitIgnore::new(r);
                }
                self.todo_scanned = false;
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
            Action::About => {
                self.dialog = Some(Dialog::About);
                self.about_check(ctx);
            }
            Action::GotoDefinition => {
                if let Some(t) = self.tabs.get(self.active) {
                    let c = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
                    self.goto_definition(c);
                }
            }
            Action::QuickDoc => {
                let Some(t) = self.tabs.get(self.active) else { return };
                let Some(path) = t.path.clone() else { return };
                let c = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
                let pos = lsp::to_lsp_pos(&t.text, c);
                let uid = t.uid;
                self.lsp_sync(Some(self.active));
                self.hover.seq += 1;
                if self.lsp.hover(&path, pos, uid, self.hover.seq) {
                    self.hover.key = Some((uid, usize::MAX, c));
                    self.hover.quick = true;
                    self.hover.sent = true;
                    self.hover.text = None;
                    self.hover.since = ctx.input(|i| i.time) - 10.0;
                } else {
                    self.set_status("Geen taalserver actief voor dit bestand", true);
                }
            }
            Action::NextProblem | Action::PrevProblem => self.jump_problem(ctx, a == Action::NextProblem),
            Action::ToggleProblems => self.toggle_bottom(Bottom::Problems),
            Action::RestartLsp => {
                self.lsp.restart();
                self.lsp_notified.clear();
                for t in &mut self.tabs {
                    t.lsp_path = None;
                }
                self.set_status("Taalservers worden opnieuw gestart", false);
            }
            Action::ToggleGit => self.toggle_bottom(Bottom::Git),
            Action::GitCommit => {
                self.persist.show_bottom = true;
                self.bottom = Bottom::Git;
                self.git.focus_msg = true;
                self.git.refreshed = None;
            }
            Action::GitPush => self.git_push(ctx),
            Action::GitPull => {
                if self.save_all() {
                    self.git_op(ctx, "Pull", vec![vec!["pull".into()]], None, true);
                }
            }
            Action::GitRefresh => {
                self.git_refresh(ctx);
                self.reload_clean_tabs();
            }
            Action::GitNewBranch => {
                if self.git.root.is_some() {
                    self.dialog = Some(Dialog::NewBranch { name: String::new(), focus: true });
                } else {
                    self.set_status("Geen git-repository", true);
                }
            }
            Action::DebugFile
            | Action::DebugAttachNode
            | Action::DebugBrowser
            | Action::DebugListen
            | Action::DebugResume
            | Action::DebugStepOver
            | Action::DebugStepInto
            | Action::DebugStepOut
            | Action::DebugStop
            | Action::ToggleBreakpoint
            | Action::EditBreakpoint
            | Action::ShowBreakpoints
            | Action::ToggleDebug => self.debug_action(ctx, a),
            Action::RenameSymbol => self.start_rename(ctx),
            Action::FormatCode => self.format_code(ctx, false),
            Action::FoldCollapse | Action::FoldExpand => self.fold_at_cursor(ctx, a == Action::FoldCollapse),
            Action::FoldCollapseAll | Action::FoldExpandAll => self.fold_all(a == Action::FoldCollapseAll),
            Action::NextTheme => {
                let i = theme::THEMES.iter().position(|t| t.id == th().id).unwrap_or(0);
                let next = theme::THEMES[(i + 1) % theme::THEMES.len()];
                self.apply_theme(ctx, next.id);
                self.set_status(format!("Thema: {}", next.name), false);
            }
            Action::GitInit => {
                if let Some(r) = self.root.clone() {
                    let (tx, rx) = channel();
                    let rp = Self::repaint_fn(ctx);
                    std::thread::spawn(move || {
                        let _ = tx.send(git::run(&r, &["init"], None));
                        rp();
                    });
                    self.git.busy = Some(("Init".into(), rx, false));
                    self.git.checked_root = false;
                } else {
                    self.set_status("Open eerst een projectmap", true);
                }
            }
        }
    }

    // ─────────── Debugger (Xdebug) ───────────

    fn debug_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::DebugFile => self.debug_file(ctx),
            Action::DebugAttachNode => {
                if self.dbg.session() {
                    self.set_status("Er loopt al een debugsessie — stop die eerst (Ctrl+F2)", true);
                } else {
                    let port = self.persist.debug_node_port;
                    self.dbg.connected_once = false;
                    self.dbg.attach_node(port, Duration::from_secs(3));
                    self.persist.show_bottom = true;
                    self.bottom = Bottom::Debug;
                    self.set_status(format!("Koppelen aan Node.js op poort {port}…"), false);
                }
            }
            Action::DebugBrowser => self.browser_dlg = true,
            Action::DebugListen => {
                if self.dbg.listening() {
                    self.dbg.stop_listening();
                    self.set_status("Luisteren naar debugverbindingen uitgeschakeld", false);
                } else {
                    self.sync_debug_settings();
                    match self.dbg.listen() {
                        Ok(()) => self.set_status(format!("Luistert naar Xdebug op poort {}", self.dbg.port), false),
                        Err(e) => self.set_status(format!("Debugger: {e}"), true),
                    }
                }
            }
            Action::DebugResume => self.dbg.resume(),
            Action::DebugStepOver => self.dbg.step_over(),
            Action::DebugStepInto => self.dbg.step_into(),
            Action::DebugStepOut => self.dbg.step_out(),
            Action::DebugStop => {
                self.dbg.stop();
                if let Some(j) = &self.term.job {
                    if self.dbg_run.is_some() {
                        j.kill();
                    }
                }
            }
            Action::ToggleBreakpoint => {
                if let Some(t) = self.tabs.get(self.active) {
                    if let Some(p) = t.path.clone() {
                        let c = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
                        let line = edit::line_col(&t.text, c).0 + 1;
                        self.toggle_breakpoint(&p, line);
                    }
                }
            }
            Action::EditBreakpoint => {
                if let Some(t) = self.tabs.get(self.active) {
                    if let Some(p) = t.path.clone() {
                        let c = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
                        let line = edit::line_col(&t.text, c).0 + 1;
                        self.edit_breakpoint(&p, line);
                    }
                }
            }
            Action::ShowBreakpoints => self.dialog = Some(Dialog::Breakpoints),
            Action::ToggleDebug => self.toggle_bottom(Bottom::Debug),
            _ => {}
        }
    }

    fn sync_debug_settings(&mut self) {
        if !self.dbg.listening() {
            self.dbg.port = self.persist.debug_port;
            self.dbg.allow_remote = self.persist.debug_remote;
        }
        self.dbg.maps = self.persist.debug_maps.clone();
        let web = self.persist.browser_web_root.trim().trim_matches(['/', '\\']);
        self.dbg.js_roots = sourcemap::Roots {
            project: self.root.clone(),
            web: self.root.as_ref().map(|r| if web.is_empty() { r.clone() } else { r.join(web) }),
        };
        self.dbg.stop_at_first_line = self.persist.debug_first_line;
        self.dbg.bp_opts = self.persist.bp_opts.iter().map(|(p, l, o)| ((debug::key(p), *l), o.clone())).collect();
        if self.dbg.watches != self.persist.watches {
            self.dbg.watches = self.persist.watches.clone();
        }
    }

    /// Opent het venster voor de voorwaarde van een breakpoint (en zet het breakpoint zo nodig).
    fn edit_breakpoint(&mut self, path: &Path, line: usize) {
        let k = git::path_key(path);
        if !self.persist.breakpoints.iter().any(|(p, l)| *l == line && git::path_key(p) == k) {
            self.toggle_breakpoint(path, line);
        }
        let o = self
            .persist
            .bp_opts
            .iter()
            .find(|(p, l, _)| *l == line && git::path_key(p) == k)
            .map(|x| x.2.clone())
            .unwrap_or_default();
        self.dialog = Some(Dialog::EditBreakpoint {
            path: path.to_path_buf(),
            line,
            cond: o.condition,
            hits: if o.hits > 1 { o.hits.to_string() } else { String::new() },
            focus: true,
        });
    }

    /// Slaat de opties van een breakpoint op en zet het opnieuw bij een lopende sessie.
    fn set_bp_opts(&mut self, path: &Path, line: usize, o: debug::BpOpts) {
        let k = git::path_key(path);
        self.persist.bp_opts.retain(|(p, l, _)| !(*l == line && git::path_key(p) == k));
        if !o.is_empty() {
            self.persist.bp_opts.push((path.to_path_buf(), line, o));
        }
        self.sync_debug_settings();
        self.dbg.update_breakpoint(path, line);
    }

    fn toggle_breakpoint(&mut self, path: &Path, line: usize) {
        let k = git::path_key(path);
        if let Some(i) = self.persist.breakpoints.iter().position(|(p, l)| *l == line && git::path_key(p) == k) {
            self.persist.breakpoints.remove(i);
            self.persist.bp_opts.retain(|(p, l, _)| !(*l == line && git::path_key(p) == k));
            self.dbg.remove_breakpoint(path, line);
        } else {
            self.persist.breakpoints.push((path.to_path_buf(), line));
            self.dbg.set_breakpoint(path, line);
        }
    }

    fn debug_file(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else {
            self.set_status("Geen bestand om te debuggen", true);
            return;
        };
        let Some(path) = t.path.clone() else { return };
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // TypeScript: Node 22.18+/23.6+ haalt de types zelf weg (regelnummers blijven gelijk)
        let is_node = matches!(ext.as_str(), "js" | "mjs" | "cjs" | "ts" | "mts" | "cts");
        if ext == "py" || ext == "pyw" {
            if self.dbg.session() {
                self.set_status("Er loopt al een debugsessie — stop die eerst (Ctrl+F2)", true);
                return;
            }
            return self.debug_python(ctx, &path);
        }
        if !is_node && !matches!(ext.as_str(), "php" | "phtml" | "inc") {
            let msg = if matches!(ext.as_str(), "ts" | "mts" | "cts" | "tsx") {
                "TSX debuggen kan niet direct; debug de gecompileerde .js (met source map) of koppel aan een Node-proces"
            } else {
                "Debuggen werkt voor PHP (Xdebug), JavaScript/TypeScript (Node.js) en Python (debugpy)"
            };
            self.set_status(msg, true);
            return;
        }
        if self.dbg.session() {
            self.set_status("Er loopt al een debugsessie — stop die eerst (Ctrl+F2)", true);
            return;
        }
        let prog = if is_node { "node" } else { "php" };
        if lsp::find_program(prog).is_none() {
            let msg = if is_node {
                "Node.js niet gevonden in PATH"
            } else {
                "PHP niet gevonden in PATH — installeer PHP met de Xdebug-extensie"
            };
            self.set_status(msg, true);
            return;
        }
        if self.tabs[self.active].dirty && !self.save_tab(self.active, false) {
            return;
        }
        self.sync_debug_settings();
        if !is_node {
            if let Err(e) = self.dbg.listen() {
                self.set_status(format!("Debugger: {e}"), true);
                return;
            }
        }
        if let Some(j) = &self.term.job {
            j.kill();
            self.term.job = None;
        }
        if let Some(parent) = path.parent() {
            self.term.cwd = parent.to_path_buf();
        }
        self.dbg.connected_once = false;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Debug;
        if is_node {
            // Node meldt zelf als de inspector niet bereikbaar is (via de verbindingsthread).
            self.dbg_run = None;
            let port = cdp::free_port();
            let cmd = cdp::node_debug_command("node", &path, port);
            self.term_run(cmd, ctx);
            self.dbg.attach_node(port, Duration::from_secs(10));
        } else {
            self.dbg_run = Some(Instant::now());
            let cmd = debug::php_debug_command("php", &path, self.dbg.port);
            self.term_run(cmd, ctx);
        }
    }

    fn handle_debug(&mut self, ctx: &egui::Context) {
        self.sync_debug_settings();
        let bps = self.persist.breakpoints.clone();
        for ev in self.dbg.poll(&bps) {
            match ev {
                debug::Event::Notice(t, e) => self.set_status(t, e),
                debug::Event::Output(s) => {
                    for l in s.lines() {
                        self.term.lines.push((l.to_string(), TLine::Out));
                    }
                }
                debug::Event::Paused => {
                    if let debug::State::Break(p, l) = self.dbg.state.clone() {
                        self.dbg_open.clear();
                        self.show_debug_line(&p, l);
                        self.persist.show_bottom = true;
                        self.bottom = Bottom::Debug;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                debug::Event::Ended => {
                    self.set_status("Debugsessie beëindigd", false);
                }
            }
        }
        // Script gestart om te debuggen, maar Xdebug heeft nooit verbinding gemaakt?
        if let Some(t) = self.dbg_run {
            if self.dbg.connected_once {
                if self.term.job.is_none() && !self.dbg.session() {
                    self.dbg_run = None;
                }
            } else if self.term.job.is_none() && t.elapsed() > Duration::from_millis(300) {
                self.dbg_run = None;
                self.set_status(
                    "Xdebug maakte geen verbinding. Staat de Xdebug-extensie aan? Controleer met 'php -v' (zie het Debug-paneel).",
                    true,
                );
            }
        }
    }

    /// Opent het bestand en springt naar de regel waar de debugger staat.
    fn show_debug_line(&mut self, path: &Path, line1: usize) {
        if !path.is_file() {
            self.set_status(format!("Bestand niet gevonden: {} — stel een padkoppeling in (Instellingen → Debugger)", path.display()), true);
            return;
        }
        self.open_file(path, Some((line1.saturating_sub(1), 0)));
    }

    fn debug_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut act: Option<Action> = None;
        // ── werkbalk
        egui::Frame::none().inner_margin(Margin::symmetric(6.0, 3.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (txt, col) = match &self.dbg.state {
                    debug::State::Off => ("Uit".to_string(), th().text_dim),
                    debug::State::Listening => (format!("Luistert op poort {}", self.dbg.port), th().info),
                    debug::State::Running => ("Script draait…".to_string(), th().ok),
                    debug::State::Break(p, l) => (
                        format!("Gepauzeerd: {}:{l}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                        th().warn,
                    ),
                };
                ui.label(RichText::new("●").color(col));
                ui.label(RichText::new(txt).color(th().text));
                ui.add_space(12.0);
                let paused = self.dbg.paused();
                let b = |ui: &mut egui::Ui, on: bool, label: &str, tip: &str| ui.add_enabled(on, egui::Button::new(label).small()).on_hover_text(tip).clicked();
                if b(ui, paused, "▶ Hervatten", "F9") {
                    act = Some(Action::DebugResume);
                }
                if b(ui, paused, "Stap over", "F8") {
                    act = Some(Action::DebugStepOver);
                }
                if b(ui, paused, "Stap in", "F7") {
                    act = Some(Action::DebugStepInto);
                }
                if b(ui, paused, "Stap uit", "Shift+F8") {
                    act = Some(Action::DebugStepOut);
                }
                if b(ui, self.dbg.session(), "■ Stop", "Ctrl+F2") {
                    act = Some(Action::DebugStop);
                }
                ui.separator();
                if b(ui, !self.dbg.session(), "Bestand debuggen", "Shift+F9: huidig PHP- (Xdebug), JavaScript/TypeScript- (Node.js) of Python-bestand (debugpy) debuggen") {
                    act = Some(Action::DebugFile);
                }
                let listen_lbl = if self.dbg.listening() { "Stop met luisteren" } else { "Luisteren (PHP)" };
                if b(ui, true, listen_lbl, "Wacht op verbindingen van Xdebug (bijv. vanuit de browser of Docker)") {
                    act = Some(Action::DebugListen);
                }
                let tip = format!("Koppelen aan een Node.js-proces dat met --inspect draait (poort {})", self.persist.debug_node_port);
                if b(ui, !self.dbg.session(), "Node koppelen", &tip) {
                    act = Some(Action::DebugAttachNode);
                }
                if b(ui, !self.dbg.session(), "Browser", "JavaScript in Chrome/Edge debuggen (ook TypeScript, Vue, … via source maps)") {
                    act = Some(Action::DebugBrowser);
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if self.dbg.session() {
                        let kind = if self.dbg.is_python() {
                            "Python"
                        } else if self.dbg.is_browser() {
                            "Browser"
                        } else if self.dbg.is_node() {
                            "Node.js"
                        } else {
                            "PHP"
                        };
                        ui.label(RichText::new(kind).small().color(th().text_dim));
                    }
                    let n = self.persist.breakpoints.len();
                    if n > 0 && ui.small_button(format!("Breakpoints ({n})…")).on_hover_text("Ctrl+Shift+F8 op een regel: voorwaarde instellen").clicked() {
                        act = Some(Action::ShowBreakpoints);
                    }
                });
            });
        });
        ui.separator();
        if !self.dbg.session() {
            egui::ScrollArea::vertical().id_source("dbg_help").show(ui, |ui| {
                ui.add_space(4.0);
                let dim = |s: &str| RichText::new(s.to_string()).color(th().text_dim);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(8.0);
                    ui.label(dim("Zet breakpoints door in de kantlijn te klikken (of Ctrl+F8). Start daarna met 'Bestand debuggen' (Shift+F9). Voor PHP-webpagina's: klik 'Luisteren (PHP)' en open je pagina in de browser."));
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("JavaScript (Node.js):").color(th().text));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(20.0);
                    ui.label(dim(&format!(
                        "Shift+F9 in een .js-bestand start Node met de debugger. Een server of ander proces dat al draait: start het met 'node --inspect app.js' (poort {}) en klik 'Node koppelen'.",
                        self.persist.debug_node_port
                    )));
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Xdebug instellen (php.ini):").color(th().text));
                });
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new(format!(
                            "zend_extension=xdebug\nxdebug.mode=debug\nxdebug.client_port={}\nxdebug.start_with_request=trigger",
                            self.persist.debug_port
                        ))
                        .monospace()
                        .color(th().string),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(8.0);
                    ui.label(dim("In de browser: voeg ?XDEBUG_TRIGGER=1 aan de URL toe of gebruik een Xdebug-helperextensie. Bij Docker: xdebug.client_host=host.docker.internal, zet 'Verbindingen van buitenaf' aan en stel een padkoppeling in (Instellingen → Debugger)."));
                });
                if !self.dbg.output.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    for o in &self.dbg.output {
                        ui.label(RichText::new(o).monospace().color(th().text));
                    }
                }
            });
        } else {
            let avail = ui.available_size();
            let mut frame_sel: Option<usize> = None;
            let mut goto: Option<(PathBuf, usize)> = None;
            let mut expand: Vec<String> = Vec::new();
            ui.horizontal_top(|ui| {
                // ── frames
                let fw = (avail.x * 0.28).clamp(200.0, 420.0);
                ui.allocate_ui_with_layout(vec2(fw, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                    ui.set_width(fw);
                    ui.label(RichText::new("  Frames").small().color(th().text_dim));
                    egui::ScrollArea::vertical().id_source("dbg_frames").auto_shrink([false, false]).show(ui, |ui| {
                        for f in &self.dbg.stack {
                            let sel = f.level == self.dbg.frame;
                            let name = f.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            // interne frames (bijv. node:internal/…) hebben geen bestand: grijs tonen
                            let local = f.file.is_file();
                            let col = if sel { th().heading } else if local { th().text } else { th().text_dim };
                            let txt = RichText::new(format!("{}  {name}:{}", f.func, f.line)).color(col);
                            let r = ui.selectable_label(sel, txt).on_hover_text(f.file.display().to_string());
                            if r.clicked() {
                                frame_sel = Some(f.level);
                                if local {
                                    goto = Some((f.file.clone(), f.line));
                                }
                            }
                        }
                    });
                });
                ui.separator();
                // ── variabelen
                let vw = (avail.x - fw) * 0.55;
                ui.allocate_ui_with_layout(vec2(vw, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                    ui.set_width(vw);
                    ui.label(RichText::new("  Variabelen").small().color(th().text_dim));
                    egui::ScrollArea::both().id_source("dbg_vars").auto_shrink([false, false]).show(ui, |ui| {
                        if self.dbg.vars.is_empty() && self.dbg.paused() {
                            ui.label(RichText::new("  (geen variabelen)").color(th().text_dim));
                        }
                        let vars = self.dbg.vars.clone();
                        for v in &vars {
                            var_tree(ui, v, 0, &mut self.dbg_open, &mut expand);
                        }
                    });
                });
                ui.separator();
                // ── watches, evalueren en uitvoer
                ui.vertical(|ui| {
                    ui.label(RichText::new("Watches").small().color(th().text_dim));
                    let mut remove_w: Option<usize> = None;
                    egui::ScrollArea::vertical().id_source("dbg_watch").max_height((avail.y * 0.4).max(40.0)).auto_shrink([false, true]).show(ui, |ui| {
                        for (i, w) in self.persist.watches.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.small_button("✕").on_hover_text("Watch verwijderen").clicked() {
                                    remove_w = Some(i);
                                }
                                ui.label(RichText::new(w).monospace().color(th().text));
                                match self.dbg.watch_vals.get(w) {
                                    Some(Ok(v)) => {
                                        let c = if self.dbg.paused() { value_color(v) } else { th().text_dim };
                                        ui.add(egui::Label::new(RichText::new(format!("= {}", v.summary())).monospace().color(c)).truncate());
                                    }
                                    Some(Err(m)) => {
                                        ui.add(egui::Label::new(RichText::new(m).monospace().color(th().err)).truncate());
                                    }
                                    None => {
                                        ui.label(RichText::new("—").color(th().text_dim));
                                    }
                                }
                            });
                        }
                    });
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.dbg_watch)
                            .hint_text("+ watch toevoegen (Enter)")
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let w = self.dbg_watch.trim().to_string();
                        if !w.is_empty() && !self.persist.watches.contains(&w) {
                            self.persist.watches.push(w);
                            self.sync_debug_settings();
                            self.dbg.refresh_watches();
                        }
                        self.dbg_watch.clear();
                        r.request_focus();
                    }
                    if let Some(i) = remove_w {
                        let w = self.persist.watches.remove(i);
                        self.dbg.watch_vals.remove(&w);
                    }
                    ui.separator();
                    ui.label(RichText::new("Evalueren").small().color(th().text_dim));
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.dbg_eval)
                            .hint_text("expressie, bijv. $user->naam")
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let e = self.dbg_eval.clone();
                        self.dbg.eval(&e);
                        r.request_focus();
                    }
                    egui::ScrollArea::vertical().id_source("dbg_eval").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                        for (e, res) in &self.dbg.evals {
                            ui.label(RichText::new(format!("» {e}")).monospace().color(th().text_dim));
                            match res {
                                Ok(v) => {
                                    ui.label(RichText::new(v.summary()).monospace().color(value_color(v)));
                                }
                                Err(m) => {
                                    ui.label(RichText::new(m).monospace().color(th().err));
                                }
                            }
                        }
                        if !self.dbg.output.is_empty() {
                            ui.separator();
                            ui.label(RichText::new("Uitvoer").small().color(th().text_dim));
                            ui.label(RichText::new(self.dbg.output.concat()).monospace().color(th().text));
                        }
                    });
                });
            });
            if let Some(l) = frame_sel {
                self.dbg.select_frame(l);
                self.dbg_open.clear();
            }
            if let Some((p, l)) = goto {
                self.show_debug_line(&p, l);
            }
            for f in expand {
                self.dbg.expand(&f);
            }
        }
        if let Some(a) = act {
            self.debug_action(&ctx, a);
        }
    }

    // ─────────── Code folding ───────────

    /// Inklapbare bereiken bijwerken als de tekst veranderde.
    fn update_folds(&mut self, idx: usize) {
        let Some(t) = self.tabs.get_mut(idx) else { return };
        if t.folds.as_ref().map(|f| f.0) != Some(t.rev) {
            let lang = if t.text.len() > 3_000_000 { Lang::Plain } else { t.lang };
            let r = fold::ranges(&t.text, lang);
            t.folded.retain(|s| r.iter().any(|x| x.0 == *s));
            t.folds = Some((t.rev, r));
        }
    }

    fn fold_at_cursor(&mut self, ctx: &egui::Context, collapse: bool) {
        let idx = self.active;
        self.update_folds(idx);
        let Some(t) = self.tabs.get_mut(idx) else { return };
        let cur = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
        let line = edit::line_col(&t.text, cur).0;
        let ranges = t.folds.as_ref().map(|f| f.1.clone()).unwrap_or_default();
        if collapse {
            // binnenste blok rond de cursor (of het blok dat op deze regel begint)
            let r = ranges
                .iter()
                .filter(|r| r.0 <= line && line <= r.1 + 1 && !t.folded.contains(&r.0))
                .max_by_key(|r| r.0)
                .copied();
            match r {
                Some((s, _)) => {
                    t.folded.push(s);
                    if line > s {
                        // cursor naar het einde van de zichtbare beginregel
                        let ci = edit::char_of_line_col(&t.text, s, usize::MAX);
                        t.pending_sel = Some((ci, ci));
                    }
                }
                None => self.set_status("Geen inklapbaar blok op deze plek", false),
            }
        } else {
            let before = t.folded.len();
            t.folded.retain(|s| {
                let end = ranges.iter().find(|r| r.0 == *s).map(|r| r.1).unwrap_or(*s);
                !(*s == line || (*s < line && line <= end + 1))
            });
            if t.folded.len() == before {
                self.set_status("Geen ingeklapt blok op deze plek", false);
            }
        }
    }

    fn fold_all(&mut self, collapse: bool) {
        let idx = self.active;
        self.update_folds(idx);
        let Some(t) = self.tabs.get_mut(idx) else { return };
        t.folded = if collapse { t.folds.as_ref().map(|f| f.1.iter().map(|r| r.0).collect()).unwrap_or_default() } else { Vec::new() };
    }

    // ─────────── Hernoemen ───────────

    fn start_rename(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if t.read_only {
            self.set_status("Dit bestand is alleen-lezen", true);
            return;
        }
        let cur = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
        let Some((s, e)) = word_bounds(&t.text, cur) else {
            self.set_status("Zet de cursor op een naam om die te hernoemen", false);
            return;
        };
        let old: String = t.text.chars().skip(s).take(e - s).collect();
        self.dialog = Some(Dialog::RenameSymbol { name: old.clone(), old, ci: s, uid: t.uid, focus: true });
    }

    fn do_rename(&mut self, old: &str, new: &str, ci: usize, uid: u64) {
        let new = new.trim();
        if new.is_empty() || new == old {
            return;
        }
        let Some(idx) = self.tabs.iter().position(|t| t.uid == uid) else { return };
        let path = self.tabs[idx].path.clone();
        if let Some(p) = path.filter(|p| self.lsp.caps(p).2) {
            self.lsp_sync(Some(idx));
            // positie binnen de naam (servers willen niet altijd het allereerste teken)
            let pos = lsp::to_lsp_pos(&self.tabs[idx].text, ci + 1.min(old.chars().count().saturating_sub(1)));
            if self.lsp.rename(&p, pos, new) {
                self.set_status(format!("'{old}' hernoemen naar '{new}'…"), false);
                return;
            }
        }
        // Zonder taalserver: alleen in dit bestand, buiten strings en commentaar
        let t = &mut self.tabs[idx];
        let n = local_rename(&mut t.text, t.lang, old, new);
        if n > 0 {
            t.dirty = true;
            t.rev += 1;
            self.set_status(format!("{n}× hernoemd in dit bestand (zonder taalserver alleen dit bestand)"), false);
        } else {
            self.set_status(format!("'{old}' niet gevonden"), true);
        }
    }

    /// Wijzigingen van de taalserver toepassen: open tabs in het geheugen, andere bestanden op schijf.
    /// Past een WorkspaceEdit toe. `label`: naam van de code action (`None` = hernoemen).
    fn apply_workspace_edit(&mut self, files: Vec<(PathBuf, Vec<lsp::TextEdit>)>, skipped: usize, label: Option<&str>) {
        let (mut nfiles, mut nedits) = (0, 0);
        let mut errors: Vec<String> = Vec::new();
        for (path, edits) in files {
            if edits.is_empty() {
                continue;
            }
            let k = git::path_key(&path);
            if let Some(i) = self.tabs.iter().position(|t| t.path.as_deref().map(git::path_key) == Some(k.clone())) {
                let t = &mut self.tabs[i];
                if t.read_only {
                    errors.push(format!("{} is alleen-lezen", path.display()));
                    continue;
                }
                let e = lsp::PosMap::new(&t.text).edits(&edits);
                let nc = edit::apply_edits(&mut t.text, &e, t.sel.1);
                t.sel = (nc, nc);
                t.pending_sel = Some((nc, nc));
                t.dirty = true;
                t.rev += 1;
            } else {
                // niet-geopende bestanden alleen binnen het project op schijf wijzigen
                let inside = self.root.as_deref().is_some_and(|r| {
                    !path.components().any(|c| matches!(c, std::path::Component::ParentDir)) && trust::is_trusted(&[r.to_path_buf()], &path)
                });
                if !inside {
                    errors.push(format!("{} valt buiten het project en is niet gewijzigd", path.display()));
                    continue;
                }
                match load_file(&path) {
                    Ok(l) if !l.read_only => {
                        let mut text = l.text;
                        let e = lsp::PosMap::new(&text).edits(&edits);
                        edit::apply_edits(&mut text, &e, 0);
                        if let Err(e) = write_text(&path, &text, l.crlf, l.bom, l.enc) {
                            errors.push(format!("{}: {e}", path.display()));
                            continue;
                        }
                    }
                    Ok(_) => {
                        errors.push(format!("{} is geen geldige UTF-8", path.display()));
                        continue;
                    }
                    Err(e) => {
                        errors.push(format!("{}: {e}", path.display()));
                        continue;
                    }
                }
            }
            nfiles += 1;
            nedits += edits.len();
        }
        if let Some(label) = label {
            if !errors.is_empty() {
                self.set_status(format!("{label}: deels mislukt: {}", errors.join("; ")), true);
            } else if nedits > 0 {
                self.set_status(format!("{label}: {nedits} wijziging(en) in {nfiles} bestand(en)"), false);
            }
            self.tree_cache.clear();
            return;
        }
        if !errors.is_empty() {
            self.set_status(format!("Hernoemen deels mislukt: {}", errors.join("; ")), true);
        } else if nedits == 0 {
            self.set_status("Niets te hernoemen gevonden", false);
        } else {
            let extra = if skipped > 0 { format!(" ({skipped} bestandsoperatie(s) overgeslagen)") } else { String::new() };
            self.set_status(format!("{nedits} plaats(en) hernoemd in {nfiles} bestand(en){extra}"), false);
        }
        self.tree_cache.clear();
    }

    // ─────────── Opmaken ───────────

    fn format_code(&mut self, ctx: &egui::Context, _save: bool) {
        let idx = self.active;
        let Some(t) = self.tabs.get(idx) else { return };
        if t.read_only {
            self.set_status("Dit bestand is alleen-lezen", true);
            return;
        }
        let (a, b) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        let (lo, hi) = (a.min(b), a.max(b));
        let (uid, rev) = (t.uid, t.rev);
        let caps = t.path.as_deref().map(|p| self.lsp.caps(p)).unwrap_or_default();
        if let Some(p) = t.path.clone() {
            let range = (lo != hi && caps.1).then(|| (lsp::to_lsp_pos(&t.text, lo), lsp::to_lsp_pos(&t.text, hi)));
            if caps.0 || range.is_some() {
                self.lsp_sync(Some(idx));
                let (n, spaces) = { let (n, t) = self.indent_of(idx); (n, !t) };
                if self.lsp.format(&p, range, n, spaces, uid, rev, false) {
                    self.set_status(if range.is_some() { "Selectie opmaken…" } else { "Code opmaken…" }, false);
                    return;
                }
            }
        }
        // Geen formatter: alleen witruimte opschonen
        let t = &mut self.tabs[idx];
        let cleaned = tidy_whitespace(&t.text);
        if cleaned != t.text {
            let (l, c) = edit::line_col(&t.text, t.sel.1);
            t.text = cleaned;
            let ci = edit::char_of_line_col(&t.text, l, c);
            t.pending_sel = Some((ci, ci));
            t.dirty = true;
            t.rev += 1;
        }
        self.set_status("Geen formatter voor deze taal (taalserver nodig); witruimte opgeschoond", false);
    }

    fn apply_format(&mut self, uid: u64, rev: u64, edits: Vec<lsp::TextEdit>) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.uid == uid) else { return };
        if t.rev != rev {
            self.set_status("De tekst is veranderd tijdens het opmaken; probeer het opnieuw", true);
            return;
        }
        if edits.is_empty() {
            self.set_status("Code was al netjes opgemaakt", false);
            return;
        }
        let e = lsp::PosMap::new(&t.text).edits(&edits);
        let nc = edit::apply_edits(&mut t.text, &e, t.sel.1);
        t.sel = (nc, nc);
        t.pending_sel = Some((nc, nc));
        t.dirty = true;
        t.rev += 1;
        self.set_status(format!("Code opgemaakt ({} wijziging(en))", edits.len()), false);
    }

    /// Ander thema kiezen: stijl opnieuw instellen en de highlight-caches legen.
    fn apply_theme(&mut self, ctx: &egui::Context, id: &str) {
        theme::set(id);
        self.persist.theme = th().id.to_string();
        setup_style(ctx);
        for t in &mut self.tabs {
            t.hl = None;
        }
        ctx.request_repaint();
    }

    fn toggle_bottom(&mut self, b: Bottom) {
        if self.persist.show_bottom && self.bottom == b {
            self.persist.show_bottom = false;
            self.focus_editor = true;
        } else {
            self.persist.show_bottom = true;
            self.bottom = b;
        }
    }

    // ─────────── Taalservers ───────────

    /// Houdt de documenten bij de taalservers synchroon. `now` = tab die direct
    /// (zonder vertraging) gesynchroniseerd moet worden.
    fn lsp_sync(&mut self, now: Option<usize>) {
        if !self.lsp.enabled {
            return;
        }
        let mut notices = Vec::new();
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i];
            if t.text.len() > 8_000_000 {
                continue;
            }
            if t.lsp_path != t.path {
                if let Some(old) = t.lsp_path.take() {
                    self.lsp.did_close(&old);
                }
                if let Some(p) = t.path.clone() {
                    self.lsp.did_open(&p, &t.text);
                    t.lsp_path = Some(p.clone());
                    t.lsp_rev = t.rev;
                    t.lsp_sent = Instant::now();
                    if let Some((key, _)) = lsp::server_for(&p) {
                        if let lsp::State::Failed(e) = self.lsp.state(key) {
                            if self.lsp_notified.insert(key) {
                                notices.push((key, e));
                            }
                        }
                    }
                }
                continue;
            }
            if let Some(p) = &t.path {
                if t.rev != t.lsp_rev && (now == Some(i) || t.lsp_sent.elapsed() > Duration::from_millis(150)) {
                    self.lsp.did_change(p, &t.text);
                    t.lsp_rev = t.rev;
                    t.lsp_sent = Instant::now();
                }
            }
        }
        for (key, e) in notices {
            let s = lsp::spec(key).unwrap();
            let hint = if !s.install.is_empty() {
                format!(" — installeren: {}", s.install)
            } else if !s.hint.is_empty() {
                format!(" — {}", s.hint)
            } else {
                String::new()
            };
            self.set_status(format!("Taalserver {}: {e}{hint} (Instellingen → Taalservers)", s.name), true);
        }
    }

    fn lsp_pending_sync(&self) -> bool {
        self.tabs.iter().any(|t| t.path.is_some() && t.lsp_path.is_some() && t.rev != t.lsp_rev)
    }

    fn handle_lsp(&mut self, ctx: &egui::Context) {
        for r in self.lsp.poll() {
            match r {
                lsp::Reply::Completion { uid, seq, items } => {
                    if self.comp_wanted != Some((uid, seq)) {
                        continue;
                    }
                    let Some(idx) = self.tabs.iter().position(|t| t.uid == uid) else { continue };
                    let text = &self.tabs[idx].text;
                    let mut memo: HashMap<(usize, usize), usize> = HashMap::new();
                    let mut conv = |p: (usize, usize)| *memo.entry(p).or_insert_with(|| lsp::from_lsp_pos(text, p.0, p.1));
                    let items: Vec<CompItem> = items
                        .into_iter()
                        .take(2000)
                        .map(|c| CompItem {
                            badge: lsp::kind_badge(c.kind),
                            start: c.range.map(|r| conv(r.0)),
                            end: c.range.map(|r| conv(r.1)),
                            extra: c.extra.iter().map(|e| (conv(e.start), conv(e.end), e.text.clone())).collect(),
                            label: c.label,
                            detail: c.detail,
                            insert: c.insert,
                            snippet: c.snippet,
                            filter: c.filter,
                            sort: c.sort,
                            template: false,
                        })
                        .collect();
                    self.lsp_comp = Some(LspComp { uid, items });
                    if self.active == idx {
                        self.rebuild_completion(ctx, true);
                    }
                }
                lsp::Reply::Hover { uid, seq, text } => {
                    if self.hover.seq == seq && self.hover.key.map(|k| k.0) == Some(uid) {
                        self.hover.text = Some(text);
                    }
                }
                lsp::Reply::Definition { uid, locs } => {
                    if self.tabs.get(self.active).map(|t| t.uid) != Some(uid) {
                        continue;
                    }
                    match locs.first() {
                        Some(l) => {
                            if locs.len() > 1 {
                                self.set_status(format!("{} definities gevonden; de eerste is geopend", locs.len()), false);
                            }
                            let l = l.clone();
                            self.goto_lsp(&l.path, l.line, l.col);
                        }
                        None => self.set_status("Geen definitie gevonden", false),
                    }
                }
                lsp::Reply::Notice { text, error } => self.set_status(text, error),
                lsp::Reply::Rename { files, skipped } => self.apply_workspace_edit(files, skipped, None),
                lsp::Reply::ApplyEdit { label, files, skipped } => self.apply_workspace_edit(files, skipped, Some(&label)),
                lsp::Reply::Locations { uid, nav, locs } => {
                    if self.tabs.get(self.active).map(|t| t.uid) == Some(uid) {
                        self.show_locations(nav, locs);
                    }
                }
                lsp::Reply::Signature { uid, seq, sig } => {
                    if self.sig_want == Some((uid, seq)) {
                        self.sig = sig.map(|s| (uid, s));
                    }
                }
                lsp::Reply::CodeActions { uid, seq, actions } => {
                    if self.act_want == Some((uid, seq)) {
                        self.act_want = None;
                        // eigen acties (spelling) die al openstaan blijven bovenaan
                        let local_open = self.act_only.is_none() && self.actions.as_ref().map(|a| a.0 == uid).unwrap_or(false);
                        if local_open {
                            if let Some((_, items, _)) = &mut self.actions {
                                items.extend(actions);
                            }
                        } else if actions.is_empty() {
                            let msg = if self.act_only.is_some() {
                                "Geen refactorings op deze plek (selecteer eerst code; Variabele extraheren: Ctrl+Alt+V)"
                            } else {
                                "Geen quick fixes of acties op deze plek"
                            };
                            self.set_status(msg, false);
                        } else {
                            self.close_completion();
                            self.actions = Some((uid, actions, 0));
                        }
                    }
                }
                lsp::Reply::Highlights { uid, rev, ranges } => {
                    if let Some(t) = self.tabs.iter().find(|t| t.uid == uid && t.rev == rev) {
                        let pm = lsp::PosMap::new(&t.text);
                        let conv = |p: (usize, usize)| edit::line_col(&t.text, pm.to_char(p));
                        let r: Vec<_> = ranges.into_iter().map(|(a, b)| (conv(a), conv(b))).collect();
                        self.doc_hl = (!r.is_empty()).then_some((uid, rev, r));
                    }
                }
                lsp::Reply::Symbols { seq, items } => {
                    if seq == self.ws_syms.0 {
                        self.ws_syms.2.extend(items);
                        if self.palette.open && self.palette.query.trim_start().starts_with('#') {
                            self.palette.last_query = None;
                        }
                    }
                }
                lsp::Reply::Format { uid, rev, save, edits } => {
                    // `save` = antwoord op "opmaken bij opslaan" dat te laat kwam: negeren
                    if !save {
                        self.apply_format(uid, rev, edits);
                    }
                }
                lsp::Reply::Diagnostics => {}
            }
        }
    }

    /// Opent een bestand op een LSP-positie (regel, UTF-16-kolom).
    fn goto_lsp(&mut self, path: &Path, line: usize, col16: usize) {
        self.open_file(path, None);
        if let Some(t) = self.tabs.get_mut(self.active) {
            if t.path.as_deref().map(git::path_key) == Some(git::path_key(path)) {
                let ci = lsp::from_lsp_pos(&t.text, line, col16);
                t.pending_sel = Some((ci, ci));
                t.scroll_line = Some(line);
                self.focus_editor = true;
            }
        }
    }

    /// F11: bladwijzer op de huidige regel aan of uit.
    fn toggle_bookmark(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(p) = t.path.clone() else {
            self.set_status("Sla het bestand eerst op om een bladwijzer te zetten", false);
            return;
        };
        let line = edit::line_col(&t.text, t.sel.1).0;
        let k = git::path_key(&p);
        let before = self.persist.bookmarks.len();
        self.persist.bookmarks.retain(|(q, l)| !(git::path_key(q) == k && *l == line));
        if self.persist.bookmarks.len() == before {
            self.persist.bookmarks.push((p, line));
            self.set_status(format!("Bladwijzer op regel {} (Shift+F11 voor de lijst)", line + 1), false);
        } else {
            self.set_status(format!("Bladwijzer op regel {} verwijderd", line + 1), false);
        }
    }

    /// Lokale geschiedenis van het actieve bestand.
    fn open_history(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(p) = t.path.clone() else {
            self.set_status("Dit bestand is nog niet opgeslagen", false);
            return;
        };
        let Some(h) = &self.history else {
            self.set_status("Lokale geschiedenis is niet beschikbaar (geen opslagmap)", true);
            return;
        };
        let list = h.list(&p);
        self.dialog = Some(Dialog::History { uid: t.uid, list, sel: 0, old: None, sides: false });
    }

    /// Woord onder de cursor van de actieve tab: (tekenindex cursor, woord).
    fn word_at_cursor(&self) -> Option<(usize, String)> {
        let t = self.tabs.get(self.active)?;
        let ci = t.sel.1;
        let b = edit::byte_at(&t.text, ci);
        let w = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let st = t.text[..b].char_indices().rev().take_while(|(_, c)| w(*c)).last().map(|(i, _)| i).unwrap_or(b);
        let en = t.text[b..].char_indices().find(|(_, c)| !w(*c)).map(|(i, _)| b + i).unwrap_or(t.text.len());
        let word = t.text[st..en].to_string();
        (!word.is_empty()).then_some((ci, word))
    }

    /// Alt+F7: gebruik van het symbool onder de cursor (via de taalserver, anders tekstzoeken op heel woord).
    fn find_usages(&mut self, ctx: &egui::Context) {
        let Some((ci, word)) = self.word_at_cursor() else {
            self.set_status("Zet de cursor op een symbool", false);
            return;
        };
        let t = &self.tabs[self.active];
        let (uid, pos, path) = (t.uid, lsp::to_lsp_pos(&t.text, ci), t.path.clone());
        self.lsp_sync(Some(self.active));
        self.nav_word = word.clone();
        if path.as_ref().map(|p| self.lsp.references(p, pos, uid)).unwrap_or(false) {
            self.set_status(format!("Gebruik van ‘{word}’ zoeken…"), false);
            return;
        }
        // zonder taalserver: hele woorden, hoofdlettergevoelig in het hele project
        self.fif.query = word;
        self.fif.case = true;
        self.fif.word = true;
        self.fif.regex = false;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Find;
        self.fif_run(ctx);
        self.set_status("Geen taalserver voor gebruik zoeken; tekstueel gezocht op heel woord", false);
    }

    /// Ctrl+Alt+B: implementaties van een interface/abstracte methode.
    fn goto_implementation(&mut self) {
        let Some((ci, word)) = self.word_at_cursor() else { return };
        let t = &self.tabs[self.active];
        let (uid, pos, path) = (t.uid, lsp::to_lsp_pos(&t.text, ci), t.path.clone());
        self.lsp_sync(Some(self.active));
        self.nav_word = word;
        if !path.as_ref().map(|p| self.lsp.implementation(p, pos, uid)).unwrap_or(false) {
            self.set_status("De taalserver van dit bestand kan geen implementaties zoeken", false);
        }
    }

    /// Toont LSP-locaties: één implementatie direct openen, anders een lijst in het zoekpaneel.
    fn show_locations(&mut self, nav: lsp::Nav, mut locs: Vec<lsp::Location>) {
        let what = match nav {
            lsp::Nav::References => "gebruik",
            lsp::Nav::Implementation => "implementaties",
        };
        if locs.is_empty() {
            self.set_status(format!("Geen {what} gevonden voor ‘{}’", self.nav_word), false);
            return;
        }
        if nav == lsp::Nav::Implementation && locs.len() == 1 {
            let l = locs.remove(0);
            self.goto_lsp(&l.path, l.line, l.col);
            return;
        }
        locs.sort_by(|a, b| (git::path_key(&a.path), a.line, a.col).cmp(&(git::path_key(&b.path), b.line, b.col)));
        locs.dedup_by(|a, b| git::path_key(&a.path) == git::path_key(&b.path) && a.line == b.line && a.col == b.col);
        // regeltekst uit open tabs of van schijf
        let mut texts: HashMap<PathBuf, String> = HashMap::new();
        let mut hits = Vec::new();
        for l in &locs {
            let text = texts.entry(l.path.clone()).or_insert_with(|| {
                self.tabs
                    .iter()
                    .find(|t| t.path.as_deref().map(git::path_key) == Some(git::path_key(&l.path)))
                    .map(|t| t.text.clone())
                    .or_else(|| std::fs::read(&l.path).ok().map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")))
                    .unwrap_or_default()
            });
            let line = text.lines().nth(l.line).unwrap_or("");
            hits.push(project::Hit {
                path: l.path.clone(),
                line: l.line,
                col: lsp::utf16_to_char(line, l.col),
                text: line.trim().chars().take(200).collect(),
            });
        }
        let files: HashSet<&PathBuf> = hits.iter().map(|h| &h.path).collect();
        let label = format!("{} {what} van ‘{}’ in {} bestand(en)", hits.len(), self.nav_word, files.len());
        self.fif.label = Some(label.clone());
        self.fif.rx = None;
        self.fif.results = hits;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Find;
        self.set_status(label, false);
    }

    /// Parameterinfo opvragen. `trigger`: net getypt triggerteken; `retrigger`: popup staat open.
    fn param_info(&mut self, trigger: Option<char>, retrigger: bool) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(path) = t.path.clone() else { return };
        let (uid, pos) = (t.uid, lsp::to_lsp_pos(&t.text, t.sel.1));
        self.lsp_sync(Some(self.active));
        self.sig_seq += 1;
        if self.lsp.signature_help(&path, pos, uid, self.sig_seq, trigger, retrigger) {
            self.sig_want = Some((uid, self.sig_seq));
        } else if trigger.is_none() && !retrigger {
            self.set_status("Geen parameterinfo: de taalserver van dit bestand ondersteunt dat niet", false);
        }
    }

    /// Na typen: parameterinfo openen bij een triggerteken, of bijwerken als hij al open staat.
    fn param_info_after_edit(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(path) = t.path.as_deref() else { return };
        let b = edit::byte_at(&t.text, t.sel.1);
        let prev = t.text[..b].chars().next_back();
        let caps = self.lsp.caps_for(path);
        if !caps.signature {
            return;
        }
        let trig = prev.filter(|c| caps.sig_triggers.iter().any(|s| s.ends_with(*c)));
        let open = self.sig.as_ref().map(|s| s.0) == Some(t.uid);
        if trig.is_some() || open {
            self.param_info(trig, open);
        }
    }

    /// Alt+Enter: quick fixes en refactorings op de cursor of selectie.
    fn show_intentions(&mut self, ctx: &egui::Context) {
        // eerst de eigen acties (spelling), die van de taalserver komen erbij
        let local = self.spell_actions(ctx);
        if !local.is_empty() {
            if let Some(uid) = self.tabs.get(self.active).map(|t| t.uid) {
                self.close_completion();
                self.actions = Some((uid, local, 0));
            }
        }
        self.show_actions(ctx, None);
    }

    /// Vraagt code actions op (quick fixes, of met `only` bijv. alleen refactorings).
    fn show_actions(&mut self, ctx: &egui::Context, only: Option<&'static str>) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(path) = t.path.clone() else { return };
        let (a, b) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        let (lo, hi) = (a.min(b), a.max(b));
        let range = (lsp::to_lsp_pos(&t.text, lo), lsp::to_lsp_pos(&t.text, hi));
        let uid = t.uid;
        // diagnostiek die het bereik raakt (of op de regel van de cursor ligt)
        let diags: Vec<lsp::Diag> = self
            .lsp
            .diags_for(&path)
            .iter()
            .filter(|d| {
                (d.line, d.col) <= range.1 && range.0 <= (d.end_line, d.end_col) || d.line == range.0 .0
            })
            .cloned()
            .collect();
        self.lsp_sync(Some(self.active));
        self.act_seq += 1;
        if self.lsp.code_actions(&path, range, &diags, only, uid, self.act_seq) {
            self.act_want = Some((uid, self.act_seq));
            self.act_only = only;
        } else if only.is_some() {
            self.set_status("Geen refactorings: geen taalserver actief voor dit bestand (Variabele extraheren: Ctrl+Alt+V)", false);
        } else if self.actions.as_ref().map(|a| a.0 != uid).unwrap_or(true) {
            self.set_status("Geen quick fixes: geen taalserver actief voor dit bestand", false);
        }
    }

    /// Voert quick fix `i` uit de popup uit.
    fn run_intention(&mut self, i: usize) {
        let Some((_, items, _)) = self.actions.take() else { return };
        let Some(a) = items.get(i) else { return };
        if self.run_spell_action(&a.kind) {
            return;
        }
        if let Some(why) = &a.disabled {
            self.set_status(format!("‘{}’ kan nu niet: {why}", a.title), true);
            return;
        }
        self.lsp_sync(Some(self.active));
        self.lsp.run_code_action(a);
    }

    /// Markeert de andere voorkomens van het symbool onder de cursor (documentHighlight),
    /// kort nadat de cursor stilstaat.
    fn update_doc_highlight(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(path) = t.path.clone() else { return };
        let (a, c) = get_sel(ctx, t.editor_id()).unwrap_or(t.sel);
        let (uid, rev) = (t.uid, t.rev);
        if a != c {
            self.doc_hl = None;
            self.doc_hl_req = (uid, rev, c, 0.0, true);
            return;
        }
        let now = ctx.input(|i| i.time);
        let req = self.doc_hl_req;
        if (req.0, req.1, req.2) != (uid, rev, c) {
            self.doc_hl_req = (uid, rev, c, now, false);
            // oude markering alleen houden als de cursor er nog in staat
            let lc = edit::line_col(&t.text, c);
            let keep = self
                .doc_hl
                .as_ref()
                .map(|h| h.0 == uid && h.1 == rev && h.2.iter().any(|r| r.0 <= lc && lc <= r.1))
                .unwrap_or(false);
            if !keep {
                self.doc_hl = None;
            }
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        if req.4 || now - req.3 < 0.25 {
            if !req.4 {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        self.doc_hl_req.4 = true;
        let b = edit::byte_at(&t.text, c);
        let on_word = t.text[..b].chars().next_back().is_some_and(|x| x.is_alphanumeric() || x == '_')
            || t.text[b..].chars().next().is_some_and(|x| x.is_alphanumeric() || x == '_');
        if !on_word || !self.lsp.caps_for(&path).highlight {
            return;
        }
        let pos = lsp::to_lsp_pos(&t.text, c);
        self.lsp_sync(Some(self.active));
        self.lsp.document_highlight(&path, pos, uid, rev);
    }

    fn goto_definition(&mut self, ci: usize) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let Some(path) = t.path.clone() else { return };
        let pos = lsp::to_lsp_pos(&t.text, ci);
        let uid = t.uid;
        self.lsp_sync(Some(self.active));
        if !self.lsp.definition(&path, pos, uid) {
            // Zonder taalserver: zoek het symbool in de bestandsstructuur
            let t = &self.tabs[self.active];
            let (s, w) = {
                let b = edit::byte_at(&t.text, ci);
                let st = t.text[..b]
                    .char_indices()
                    .rev()
                    .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
                    .last()
                    .map(|(i, _)| i)
                    .unwrap_or(b);
                let en = t.text[b..]
                    .char_indices()
                    .find(|(_, c)| !(c.is_alphanumeric() || *c == '_'))
                    .map(|(i, _)| b + i)
                    .unwrap_or(t.text.len());
                (st, t.text[st..en].to_string())
            };
            let _ = s;
            if w.is_empty() {
                return;
            }
            let syms = structure::outline(&t.text, t.lang);
            if let Some(sym) = syms.iter().find(|x| x.name == w) {
                let line = sym.line;
                let t = &mut self.tabs[self.active];
                let ci = edit::char_of_line_col(&t.text, line, 0);
                t.pending_sel = Some((ci, ci));
                t.scroll_line = Some(line);
                self.focus_editor = true;
            } else {
                self.set_status("Geen taalserver actief; definitie niet gevonden in dit bestand", false);
            }
        }
    }

    /// Alle diagnostiek voor tab `idx` (taalserver + ingebouwde controle).
    fn tab_diags(&self, idx: usize) -> Vec<lsp::Diag> {
        let Some(t) = self.tabs.get(idx) else { return Vec::new() };
        let mut v: Vec<lsp::Diag> = Vec::new();
        if let Some(p) = &t.path {
            v.extend(self.lsp.diags_for(p).iter().cloned());
        }
        if let Some((_, m)) = &t.markup {
            v.extend(m.iter().cloned());
        }
        v.sort_by_key(|d| (d.line, d.col));
        v
    }

    fn update_markup(&mut self, idx: usize) {
        let enabled = self.persist.markup_check;
        let Some(t) = self.tabs.get_mut(idx) else { return };
        let Some(p) = &t.path else {
            t.markup = None;
            return;
        };
        if !enabled {
            t.markup = None;
            return;
        }
        // Als LemMinX draait, levert die de XML-controle.
        let xml_by_server = lsp::server_for(p).map(|x| x.0) == Some("xml") && self.lsp.has_doc(p);
        if xml_by_server {
            t.markup = None;
            return;
        }
        if t.markup.as_ref().map(|m| m.0) != Some(t.rev) {
            let d = markup::check(p, &t.text);
            t.markup = Some((t.rev, d));
        }
    }

    fn jump_problem(&mut self, ctx: &egui::Context, forward: bool) {
        if self.tabs.is_empty() {
            return;
        }
        let diags = self.tab_diags(self.active);
        if diags.is_empty() {
            self.set_status("Geen problemen in dit bestand", false);
            return;
        }
        let t = &self.tabs[self.active];
        let cur = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
        let here = lsp::to_lsp_pos(&t.text, cur);
        let d = if forward {
            diags.iter().find(|d| (d.line, d.col) > here).or(diags.first())
        } else {
            diags.iter().rev().find(|d| (d.line, d.col) < here).or(diags.last())
        };
        if let Some(d) = d.cloned() {
            let t = &mut self.tabs[self.active];
            let ci = lsp::from_lsp_pos(&t.text, d.line, d.col);
            t.pending_sel = Some((ci, ci));
            t.scroll_line = Some(d.line);
            self.focus_editor = true;
            self.set_status(format!("{} {}", sev_icon(d.severity), d.message), d.severity == 1);
        }
    }

    // ─────────── Git ───────────

    fn git_refresh(&mut self, ctx: &egui::Context) {
        if self.git.status_rx.is_some() || !self.project_trusted() {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let known = if self.git.checked_root { Some(self.git.root.clone()) } else { None };
        let (tx, rx) = channel();
        let rp = Self::repaint_fn(ctx);
        std::thread::spawn(move || {
            let repo = match known {
                Some(r) => r,
                None => git::repo_root(&root),
            };
            let res = match &repo {
                Some(r) => git::status(r),
                None => Err(String::new()),
            };
            let op = repo.as_deref().and_then(git::operation);
            let _ = tx.send((repo, res, op));
            rp();
        });
        self.git.status_rx = Some(rx);
        self.git.refreshed = Some(Instant::now());
    }

    fn poll_git(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.git.status_rx {
            if let Ok((repo, res, op)) = rx.try_recv() {
                self.git.status_rx = None;
                self.git.op = op;
                self.git.checked_root = true;
                let repo_changed = self.git.root != repo;
                self.git.root = repo.clone();
                match (repo, res) {
                    (Some(r), Ok(st)) => {
                        self.git.by_path = st
                            .files
                            .iter()
                            .map(|f| (git::path_key(&r.join(&f.path)), f.change))
                            .collect();
                        if st.oid != self.git.status.oid || repo_changed {
                            self.git.branches = git::branches(&r);
                            // andere HEAD: annotaties opnieuw ophalen
                            self.blame.clear();
                        }
                        self.git.status = st;
                    }
                    (Some(_), Err(e)) => {
                        if !e.is_empty() {
                            self.git.log.push((e, true));
                        }
                    }
                    (None, _) => {
                        self.git.status = git::Status::default();
                        self.git.by_path.clear();
                    }
                }
            }
        }
        if let Some(rx) = &self.git.diff_rx {
            if let Ok(d) = rx.try_recv() {
                self.git.diff = Some(d);
                self.git.diff_rx = None;
            }
        }
        if let Some(rx) = &self.git.log_rx {
            if let Ok(res) = rx.try_recv() {
                self.git.log_rx = None;
                match res {
                    Ok(c) => self.git.commits = c,
                    Err(e) => {
                        self.git.commits.clear();
                        self.git.log.push((format!("Log: mislukt\n{e}"), true));
                    }
                }
            }
        }
        if let Some(rx) = &self.git.stash_rx {
            if let Ok(res) = rx.try_recv() {
                self.git.stash_rx = None;
                self.git.stashes = res.unwrap_or_default();
            }
        }
        if let Some(rx) = &self.git.show_rx {
            if let Ok(d) = rx.try_recv() {
                self.git.show_rx = None;
                if self.git.commit_sel.as_deref() == Some(d.0.as_str()) {
                    self.git.show = Some(d);
                }
            }
        }
        if let Some(rx) = &self.git.head_rx {
            while let Ok((key, oid, content)) = rx.try_recv() {
                self.git.head_req.remove(&key);
                self.git.head.insert(key, (oid, content));
            }
        }
        let mut finished = None;
        if let Some((label, rx, reload)) = &self.git.busy {
            if let Ok(res) = rx.try_recv() {
                finished = Some((label.clone(), res, *reload));
            }
        }
        if let Some((label, res, reload)) = finished {
            self.git.busy = None;
            match res {
                Ok(out) => {
                    let out = out.trim();
                    self.git.log.push((format!("{label}: gelukt{}", if out.is_empty() { String::new() } else { format!("\n{out}") }), false));
                    self.set_status(format!("Git {label}: gelukt"), false);
                    if label == "Commit" || label == "Commit en push" {
                        self.git.message.clear();
                    }
                }
                Err(e) => {
                    self.git.log.push((format!("{label}: mislukt\n{e}"), true));
                    let first = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
                    self.set_status(format!("Git {label} mislukt: {first}"), true);
                }
            }
            if self.git.log.len() > 200 {
                self.git.log.drain(0..50);
            }
            if reload {
                self.reload_clean_tabs();
                self.tree_cache.clear();
            }
            self.git.checked_root = label != "Init" && self.git.checked_root;
            self.git.diff = None;
            self.git_refresh(ctx);
            self.blame.clear();
            match self.git.view {
                GitView::Log => self.git_load_log(ctx),
                GitView::Stash => self.git_load_stashes(ctx),
                GitView::Changes => {}
            }
        }
        // Automatisch vernieuwen
        let stale = self.git.refreshed.map(|t| t.elapsed() > Duration::from_secs(5)).unwrap_or(true);
        if stale && self.root.is_some() && self.git.busy.is_none() {
            self.git_refresh(ctx);
        }
    }

    fn open_git_view(&mut self, ctx: &egui::Context, view: GitView) {
        if self.git.root.is_none() {
            self.set_status("Geen git-repository", true);
            return;
        }
        self.persist.show_bottom = true;
        self.bottom = Bottom::Git;
        self.git.view = view;
        self.git.commit_sel = None;
        self.git.show = None;
        match view {
            GitView::Log => self.git_load_log(ctx),
            GitView::Stash => self.git_load_stashes(ctx),
            GitView::Changes => {}
        }
    }

    fn git_load_log(&mut self, ctx: &egui::Context) {
        let Some(root) = self.git.root.clone() else { return };
        let f = self.git.log_file.clone();
        self.git.log_rx = Some(bg(ctx, move || git::log(&root, f.as_deref(), 500)));
    }

    fn git_load_stashes(&mut self, ctx: &egui::Context) {
        let Some(root) = self.git.root.clone() else { return };
        self.git.stash_rx = Some(bg(ctx, move || git::stashes(&root)));
    }

    /// Toont een commit (hash) of stash (`stash@{n}`) rechts in het git-paneel.
    fn git_show(&mut self, ctx: &egui::Context, what: String) {
        let Some(root) = self.git.root.clone() else { return };
        self.git.commit_sel = Some(what.clone());
        self.git.show = None;
        let file = self.git.log_file.clone();
        self.git.show_rx = Some(bg(ctx, move || {
            let res = if what.starts_with("stash@") {
                git::run(&root, &["stash", "show", "-p", "--stat", "--no-color", "--no-ext-diff", "--no-textconv", &what], None)
            } else {
                let mut a = vec!["show", "--stat", "--patch", "--no-color", "--no-ext-diff", "--no-textconv", "--format=commit %H%nAuteur: %an <%ae>%nDatum:  %ad%n%n%B", what.as_str()];
                if let Some(f) = &file {
                    a.extend(["--", f.as_str()]);
                }
                git::run(&root, &a, None)
            };
            let d = match res {
                Ok(s) | Err(s) => s,
            };
            (what, d)
        }));
    }

    /// Annotaties (git blame) voor de actieve tab aan- of uitzetten.
    fn toggle_blame(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let uid = t.uid;
        if self.blame_on.remove(&uid) {
            self.blame.remove(&uid);
            return;
        }
        if t.path.is_none() || self.git.root.is_none() {
            self.set_status("Annotaties zijn alleen beschikbaar voor bestanden in een git-repository", true);
            return;
        }
        self.blame_on.insert(uid);
    }

    /// Haalt annotaties op voor de actieve tab als die aanstaan en verouderd zijn.
    fn update_blame(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.blame_rx {
            if let Ok((uid, rev, res)) = rx.try_recv() {
                self.blame_rx = None;
                match res {
                    Ok(v) => {
                        if self.blame_on.contains(&uid) {
                            self.blame.insert(uid, (rev, Arc::new(v)));
                        }
                    }
                    Err(e) => {
                        self.blame_on.remove(&uid);
                        self.blame.remove(&uid);
                        let first = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
                        self.set_status(format!("Annotaties niet beschikbaar: {first}"), true);
                    }
                }
            }
        }
        if self.blame_rx.is_some() {
            return;
        }
        let Some(t) = self.tabs.get(self.active) else { return };
        if !self.blame_on.contains(&t.uid) || self.blame.get(&t.uid).map(|b| b.0) == Some(t.rev) {
            return;
        }
        // pas annoteren als er even niet getypt is (behalve de eerste keer)
        let now = ctx.input(|i| i.time);
        if self.blame.contains_key(&t.uid) {
            if (self.blame_wait.0, self.blame_wait.1) != (t.uid, t.rev) {
                self.blame_wait = (t.uid, t.rev, now);
                ctx.request_repaint_after(Duration::from_millis(600));
                return;
            }
            if now - self.blame_wait.2 < 0.5 {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
        }
        let (Some(root), Some(path)) = (self.git.root.clone(), t.path.clone()) else { return };
        let Some(rel) = git::rel_path(&root, &path) else {
            self.blame_on.remove(&t.uid);
            self.set_status("Dit bestand staat niet in de git-repository", true);
            return;
        };
        let (uid, rev, text, crlf) = (t.uid, t.rev, t.text.clone(), t.crlf);
        self.blame_rx = Some(bg(ctx, move || (uid, rev, git::blame(&root, &rel, &text, crlf))));
    }

    /// Voert git-opdrachten na elkaar uit op de achtergrond.
    fn git_op(&mut self, ctx: &egui::Context, label: &str, cmds: Vec<Vec<String>>, input: Option<String>, reload: bool) {
        if self.git.busy.is_some() {
            self.set_status("Er loopt al een git-opdracht", true);
            return;
        }
        let Some(root) = self.git.root.clone() else {
            self.set_status("Geen git-repository", true);
            return;
        };
        let (tx, rx) = channel();
        let rp = Self::repaint_fn(ctx);
        std::thread::spawn(move || {
            let mut out = String::new();
            for (i, c) in cmds.iter().enumerate() {
                let args: Vec<&str> = c.iter().map(|s| s.as_str()).collect();
                let inp = if i == cmds.len() - 1 { input.as_deref() } else { None };
                match git::run(&root, &args, inp) {
                    Ok(s) => out.push_str(&s),
                    Err(e) => {
                        let _ = tx.send(Err(format!("git {}\n{e}", c.join(" "))));
                        rp();
                        return;
                    }
                }
            }
            let _ = tx.send(Ok(out));
            rp();
        });
        self.git.log.push((format!("{label}…"), false));
        self.git.busy = Some((label.to_string(), rx, reload));
    }

    fn push_cmd(&self) -> Vec<String> {
        if self.git.status.upstream.is_some() {
            vec!["push".into()]
        } else {
            vec!["push".into(), "-u".into(), "origin".into(), "HEAD".into()]
        }
    }

    fn git_push(&mut self, ctx: &egui::Context) {
        let c = self.push_cmd();
        self.git_op(ctx, "Push", vec![c], None, false);
    }

    fn git_commit(&mut self, ctx: &egui::Context, push: bool) {
        if !self.save_all() {
            return;
        }
        let msg = self.git.message.trim().to_string();
        if msg.is_empty() {
            self.set_status("Vul eerst een commitbericht in", true);
            self.git.focus_msg = true;
            return;
        }
        let files: Vec<&git::FileStatus> =
            self.git.status.files.iter().filter(|f| !self.git.unchecked.contains(&f.path)).collect();
        if files.is_empty() {
            self.set_status("Geen bestanden geselecteerd om te committen", true);
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        for f in &files {
            paths.push(f.path.clone());
            if let Some(o) = &f.orig {
                paths.push(o.clone());
            }
        }
        let mut add = vec!["add".to_string(), "-A".into(), "--".into()];
        add.extend(paths.iter().cloned());
        let mut commit = vec!["commit".to_string(), "-F".into(), "-".into(), "--".into()];
        commit.extend(paths.iter().cloned());
        let mut cmds = vec![add, commit];
        let label = if push {
            cmds.push(self.push_cmd());
            "Commit en push"
        } else {
            "Commit"
        };
        // Bij push zit de stdin op de laatste opdracht; zet het bericht dan via -m.
        let input = if push {
            cmds[1] = vec!["commit".into(), "-m".into(), msg.clone(), "--".into()];
            cmds[1].extend(paths.iter().cloned());
            None
        } else {
            Some(msg)
        };
        self.git_op(ctx, label, cmds, input, false);
    }

    fn git_show_diff(&mut self, ctx: &egui::Context, f: &git::FileStatus) {
        let Some(root) = self.git.root.clone() else { return };
        let f = f.clone();
        self.git.sel = Some(f.path.clone());
        let (tx, rx) = channel();
        let rp = Self::repaint_fn(ctx);
        std::thread::spawn(move || {
            let d = if f.change == git::Change::Untracked {
                match std::fs::read(root.join(&f.path)) {
                    Ok(b) if !project::is_binary(&b) => String::from_utf8_lossy(&b)
                        .replace("\r\n", "\n")
                        .lines()
                        .map(|l| format!("+{l}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    Ok(_) => "(binair bestand)".into(),
                    Err(e) => e.to_string(),
                }
            } else {
                match git::run(&root, &["diff", "HEAD", "--no-color", "--no-ext-diff", "--no-textconv", "--", &f.path], None) {
                    Ok(s) if s.trim().is_empty() => match git::run(&root, &["diff", "--cached", "--no-color", "--no-ext-diff", "--no-textconv", "--", &f.path], None) {
                        Ok(s) => s,
                        Err(e) => e,
                    },
                    Ok(s) => s,
                    Err(e) => e,
                }
            };
            let _ = tx.send((f.path.clone(), d));
            rp();
        });
        self.git.diff_rx = Some(rx);
    }

    /// Kantlijnmarkeringen voor tab `idx` bijwerken (inhoud uit HEAD wordt op de achtergrond geladen).
    fn update_git_marks(&mut self, ctx: &egui::Context, idx: usize) {
        let rp = Self::repaint_fn(ctx);
        let Some(root) = self.git.root.clone() else {
            if let Some(t) = self.tabs.get_mut(idx) {
                t.gitmarks = None;
            }
            return;
        };
        let oid = self.git.status.oid.clone();
        let Some(t) = self.tabs.get_mut(idx) else { return };
        let Some(path) = t.path.clone() else { return };
        if t.image.is_some() {
            t.gitmarks = None;
            return;
        }
        let key = git::path_key(&path);
        let change = self.git.by_path.get(&key).copied();
        if matches!(change, Some(git::Change::Untracked) | Some(git::Change::Added)) {
            t.gitmarks = None;
            return;
        }
        match self.git.head.get(&key) {
            Some((o, content)) if *o == oid => {
                let mk = hash_of(&(t.rev, &oid));
                if t.gitmarks.as_ref().map(|g| g.0) != Some(mk) {
                    let marks = match content {
                        Some(c) if t.text.len() < 3_000_000 => git::line_marks(c, &t.text),
                        _ => Vec::new(),
                    };
                    t.gitmarks = Some((mk, marks));
                }
            }
            _ => {
                if self.git.head_req.insert(key.clone()) {
                    if let (Some(tx), Some(rel)) = (self.git.head_tx.clone(), git::rel_path(&root, &path)) {
                        std::thread::spawn(move || {
                            let c = git::head_content(&root, &rel);
                            let _ = tx.send((key, oid, c));
                            rp();
                        });
                    }
                }
            }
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
        let p = terminal::quote(&path.display().to_string());
        let cmd = match ext.as_str() {
            "php" => format!("php {p}"),
            "js" | "mjs" | "cjs" => format!("node {p}"),
            "ts" => format!("npx --yes tsx {p}"),
            "py" => format!("python {p}"),
            "rs" => "cargo run".to_string(),
            "go" => format!("go run {p}"),
            "sh" => format!("bash {p}"),
            "bat" | "cmd" => p,
            "ps1" => format!("powershell -NoProfile -ExecutionPolicy Bypass -File {p}"),
            "html" | "htm" => {
                if cfg!(windows) {
                    format!("start \"\" {p}")
                } else if cfg!(target_os = "macos") {
                    format!("open {p}")
                } else {
                    format!("xdg-open {p}")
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

    /// Voert een opdracht van SuosStorm zelf uit (uitvoeren, debuggen) via cmd.
    fn term_run(&mut self, cmd: String, ctx: &egui::Context) {
        self.term_exec(cmd, ctx, false);
    }

    /// Voert een opdracht uit in de actieve terminal; `typed` = door de gebruiker getypt
    /// (dan met de shell van die terminal).
    fn term_exec(&mut self, cmd: String, ctx: &egui::Context, typed: bool) {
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
        let shell = if typed { self.term.shell.clone() } else { terminal::SHELLS[0].0.to_string() };
        self.term.feed = terminal::Feed::default();
        match terminal::spawn_in(&shell, &cmd, &self.term.cwd, Self::repaint_fn(ctx), !typed) {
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
        tab.extra.clear();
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
            Op::MoveUp | Op::MoveDown => match edit::move_lines(t, a, b, op == Op::MoveUp) {
                Some(s) => s,
                None => return,
            },
        };
        tab.dirty = true;
        tab.rev += 1;
        tab.sel = new_sel;
        set_sel(ctx, id, new_sel.0, new_sel.1);
        if matches!(op, Op::Duplicate | Op::Newline | Op::MoveUp | Op::MoveDown) {
            tab.scroll_line = Some(edit::line_col(&tab.text, new_sel.1).0);
        }
        if op != Op::Newline {
            self.completion = None;
        }
    }

    /// Ctrl+W / Ctrl+Shift+W: selectie stapsgewijs uitbreiden of terug verkleinen.
    fn expand_selection(&mut self, ctx: &egui::Context, grow: bool) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        let id = tab.editor_id();
        let cur = get_sel(ctx, id).unwrap_or(tab.sel);
        let norm = (cur.0.min(cur.1), cur.0.max(cur.1));
        // geschiedenis geldt alleen zolang de selectie niet tussendoor veranderd is
        if self.sel_hist.0 != tab.uid || self.sel_hist.2 != norm {
            self.sel_hist = (tab.uid, Vec::new(), norm);
        }
        let next = if grow {
            let n = edit::expand_selection(&tab.text, norm.0, norm.1);
            if n.is_some() {
                self.sel_hist.1.push(norm);
            }
            n
        } else {
            self.sel_hist.1.pop()
        };
        if let Some((a, b)) = next {
            self.sel_hist.2 = (a, b);
            tab.sel = (a, b);
            set_sel(ctx, id, a, b);
        }
    }

    /// Haakjes en quotes automatisch sluiten: onderschept het getypte teken vóór de editor het ziet.
    fn auto_close_keys(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        if tab.read_only {
            return;
        }
        let id = tab.editor_id();
        let (a, b) = get_sel(ctx, id).unwrap_or(tab.sel);
        let quotes = !matches!(tab.lang, Lang::Markdown | Lang::Plain);
        // precies één getypt teken in dit frame (geen plakactie of IME-invoer)
        let typed: Option<char> = ctx.input(|i| {
            let texts: Vec<&String> = i.events.iter().filter_map(|e| match e { egui::Event::Text(t) => Some(t), _ => None }).collect();
            let mut cs = match texts.as_slice() {
                [t] => t.chars(),
                _ => return None,
            };
            match (cs.next(), cs.next()) {
                (Some(c), None) if "([{)]}\"'`".contains(c) => Some(c),
                _ => None,
            }
        });
        let mut done: Option<(usize, usize)> = None;
        if let Some(ch) = typed {
            if let Some(sel) = edit::type_char(&mut tab.text, a, b, ch, quotes) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
                done = Some(sel);
            }
        } else if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Backspace)) {
            if let Some(c) = edit::backspace_pair(&mut tab.text, a, b) {
                ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace));
                done = Some((c, c));
            }
        }
        if let Some((x, y)) = done {
            tab.dirty = true;
            tab.rev += 1;
            tab.sel = (x, y);
            set_sel(ctx, id, x, y);
            self.completion = None;
        }
    }

    fn refresh_completion(&mut self, ctx: &egui::Context, force: bool) {
        if self.tabs.is_empty() {
            self.completion = None;
            return;
        }
        let idx = self.active;
        let tab = &self.tabs[idx];
        let uid = tab.uid;
        let cursor = get_sel(ctx, tab.editor_id()).map(|s| s.1).unwrap_or(tab.sel.1);
        let (_, prefix) = edit::word_prefix(&tab.text, cursor);
        let n = prefix.chars().count();
        let lsp_path = tab.path.clone().filter(|p| self.lsp.has_doc(p));
        // Triggerteken van de taalserver direct voor de cursor (bijv. "->", "::", ".", "<")
        let prev: Option<char> = if cursor > 0 {
            let b = edit::byte_at(&tab.text, cursor);
            tab.text[..b].chars().next_back()
        } else {
            None
        };
        let trigger = match (&lsp_path, prev) {
            (Some(p), Some(c)) if n == 0 => {
                let key = lsp::server_for(p).map(|x| x.0).unwrap_or("");
                self.lsp.triggers(key).iter().any(|t| t.ends_with(c)).then_some(c)
            }
            _ => None,
        };
        let auto_ok = n >= 3 || (prefix.starts_with('$') && n >= 2) || (lsp_path.is_some() && n >= 1);
        let open = self.completion.is_some() || self.comp_wanted.is_some();
        if (n == 0 && trigger.is_none() && !(force && lsp_path.is_some()))
            || (!force && !open && !auto_ok && trigger.is_none())
        {
            self.completion = None;
            self.comp_wanted = None;
            return;
        }
        if let Some(p) = lsp_path {
            self.lsp_sync(Some(idx));
            let tab = &self.tabs[idx];
            let pos = lsp::to_lsp_pos(&tab.text, cursor);
            self.comp_seq += 1;
            if self.lsp.completion(&p, pos, uid, self.comp_seq, trigger) {
                self.comp_wanted = Some((uid, self.comp_seq));
            }
            if trigger.is_some() {
                // nieuwe context (bijv. na "->"): oude resultaten zijn niet meer bruikbaar
                self.lsp_comp = None;
            }
        }
        self.rebuild_completion(ctx, force);
    }

    /// Stelt de lijst samen uit het laatste taalserver-resultaat en woorden uit het document.
    fn rebuild_completion(&mut self, ctx: &egui::Context, force: bool) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let cursor = get_sel(ctx, tab.editor_id()).map(|s| s.1).unwrap_or(tab.sel.1);
        let (wstart, prefix) = edit::word_prefix(&tab.text, cursor);
        let mut items: Vec<CompItem> = Vec::new();
        if let Some(lc) = self.lsp_comp.as_ref().filter(|l| l.uid == tab.uid) {
            let chars_before = |s: usize| -> String {
                if s > cursor || cursor - s > 200 {
                    return String::new();
                }
                let (a, b) = (edit::byte_at(&tab.text, s), edit::byte_at(&tab.text, cursor));
                tab.text[a..b].to_string()
            };
            let mut scored: Vec<(u8, &CompItem)> = Vec::new();
            for it in &lc.items {
                let typed = match it.start {
                    Some(s) if s <= cursor => chars_before(s),
                    _ => prefix.clone(),
                };
                if typed.contains('\n') {
                    continue;
                }
                let score = if typed.is_empty() {
                    Some(1)
                } else {
                    let f = it.filter.to_lowercase();
                    let t = typed.to_lowercase();
                    if it.filter.starts_with(&typed) {
                        Some(0)
                    } else if f.starts_with(&t) {
                        Some(1)
                    } else if project::fuzzy_score(&t, &f).is_some() {
                        Some(2)
                    } else {
                        None
                    }
                };
                if let Some(s) = score {
                    scored.push((s, it));
                }
            }
            scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.sort.cmp(&b.1.sort)));
            items.extend(scored.into_iter().take(150).map(|x| x.1.clone()));
        }
        // live templates: precies de afkorting bovenaan, anders achteraan
        if !prefix.is_empty() {
            for t in self.persist.templates.iter().filter(|t| t.abbr.starts_with(&prefix) && t.applies(tab.lang.name())) {
                let it = templates::comp_item(t);
                if t.abbr == prefix {
                    items.insert(0, it);
                } else {
                    items.push(it);
                }
            }
        }
        // SQL: tabellen en (opgehaalde) kolommen van de verbinding
        if !prefix.is_empty() && tab.lang == Lang::Sql {
            let lp = prefix.to_lowercase();
            for (w, kind) in self.db_words() {
                if w.to_lowercase().starts_with(&lp) && !items.iter().any(|i| i.label == w) {
                    let mut it = CompItem::word(w);
                    it.badge = if kind == "tabel" { "T" } else { "c" };
                    it.detail = kind.to_string();
                    items.push(it);
                }
            }
        }
        if !prefix.is_empty() {
            for w in edit::completions(&tab.text, &prefix, tab.lang.keywords(), 50) {
                if !items.iter().any(|i| i.label == w || i.insert == w) {
                    items.push(CompItem::word(w));
                }
            }
        }
        // Eén suggestie die precies gelijk is aan wat er al staat, heeft geen zin.
        if items.len() == 1 && items[0].insert == prefix && !items[0].snippet && !items[0].template {
            items.clear();
        }
        if items.is_empty() {
            self.completion = None;
            if force && self.comp_wanted.is_none() {
                self.set_status("Geen suggesties", false);
            }
        } else {
            let sel = self.completion.as_ref().map(|c| c.sel.min(items.len() - 1)).unwrap_or(0);
            self.completion = Some(Completion { items, sel, start: wstart });
        }
    }

    fn open_completion(&mut self, ctx: &egui::Context) {
        self.refresh_completion(ctx, true);
        self.focus_editor = true;
    }

    fn close_completion(&mut self) {
        self.completion = None;
        self.comp_wanted = None;
    }

    fn accept_completion(&mut self, ctx: &egui::Context, i: usize) {
        let Some(c) = self.completion.take() else { return };
        self.comp_wanted = None;
        self.lsp_comp = None;
        let Some(item) = c.items.get(i).cloned() else { return };
        if self.tabs.is_empty() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        if tab.read_only {
            return;
        }
        let id = tab.editor_id();
        let cursor = get_sel(ctx, id).map(|s| s.1).unwrap_or(tab.sel.1);
        let start = item.start.filter(|&s| s <= cursor && cursor - s <= 200).unwrap_or(c.start);
        if cursor < start {
            return;
        }
        let end = item.end.filter(|&e| e > cursor && e - cursor <= 200).unwrap_or(cursor);
        if item.template {
            self.expand_template_at(ctx, &item.label, start, cursor);
            return;
        }
        let (text, caret) = if item.snippet {
            lsp::strip_snippet(&item.insert)
        } else {
            (item.insert.clone(), None)
        };
        let n = text.chars().count();
        let mut edits = vec![(start, end, text)];
        edits.extend(item.extra.iter().filter(|e| e.1 <= start || e.0 >= end).cloned());
        // volg het einde van de hoofdbewerking; extra bewerkingen ervoor verschuiven het
        let pos_end = edit::apply_edits(&mut tab.text, &edits, end);
        let nc = pos_end - n + caret.unwrap_or(n);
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
        let m = match self.find.q().matcher() {
            Ok(m) => m.find_all(&tab.text),
            Err(e) => {
                self.set_status(format!("Ongeldige reguliere expressie: {e}"), true);
                return;
            }
        };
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
        let Ok(m) = self.find.q().matcher() else {
            self.set_status("Ongeldige reguliere expressie", true);
            return;
        };
        {
            let tab = &mut self.tabs[self.active];
            if tab.read_only {
                return;
            }
            let (a, b) = get_sel(ctx, tab.editor_id()).unwrap_or(tab.sel);
            let (lo, hi) = (a.min(b), a.max(b));
            let (b0, b1) = (edit::byte_at(&tab.text, lo), edit::byte_at(&tab.text, hi));
            if m.is_match_at(&tab.text, b0, b1) {
                let rep = m.replacement(&tab.text, b0, b1, &self.find.rep);
                tab.text.replace_range(b0..b1, &rep);
                let c = lo + rep.chars().count();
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
        let Ok(m) = self.find.q().matcher() else {
            self.set_status("Ongeldige reguliere expressie", true);
            return;
        };
        let (out, n) = m.replace_all(&tab.text, &self.find.rep);
        if n == 0 {
            return;
        }
        tab.text = out;
        tab.dirty = true;
        tab.rev += 1;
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
        let keys = self.persist.keys.clone();
        let action_item = |a: Action| PItem {
            label: a.label().trim_end_matches('…').to_string(),
            detail: keymap::effective(&keys, a),
            badge: "›",
            color: th().accent2,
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
            color: th().function,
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
        } else if let Some(rest) = q.strip_prefix('*') {
            let rest = rest.trim();
            for (p, l) in &self.persist.bookmarks {
                let text = self
                    .tabs
                    .iter()
                    .find(|t| t.path.as_deref().map(git::path_key) == Some(git::path_key(p)))
                    .and_then(|t| t.text.lines().nth(*l).map(|s| s.trim().to_string()))
                    .unwrap_or_default();
                let label = format!("{}:{}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), l + 1);
                if !rest.is_empty() && project::fuzzy_score(rest, &format!("{label} {text}")).is_none() {
                    continue;
                }
                items.push(PItem {
                    label,
                    detail: if text.is_empty() { rel(p) } else { text.chars().take(80).collect() },
                    badge: "★",
                    color: th().accent2,
                    target: PTarget::FileLine(p.clone(), *l),
                });
            }
        } else if let Some(rest) = q.strip_prefix('#') {
            let rest = rest.trim().to_string();
            if !rest.is_empty() && self.ws_syms.1 != rest {
                let seq = self.ws_syms.0 + 1;
                self.ws_syms = (seq, rest.clone(), Vec::new());
                if self.lsp.workspace_symbols(&rest, seq) == 0 {
                    self.set_status("Geen taalserver actief die projectsymbolen kan zoeken (open eerst een bestand)", false);
                }
            }
            if !rest.is_empty() {
                let mut v: Vec<(i64, &lsp::WsSymbol)> = self
                    .ws_syms
                    .2
                    .iter()
                    .map(|s| (project::fuzzy_score(&rest, &s.name).unwrap_or(-1_000_000), s))
                    .collect();
                v.sort_by(|a, b| b.0.cmp(&a.0));
                items.extend(v.into_iter().take(200).map(|(_, s)| PItem {
                    label: s.name.clone(),
                    detail: if s.container.is_empty() {
                        rel(&s.path)
                    } else {
                        format!("{} · {}", s.container, rel(&s.path))
                    },
                    badge: lsp::symbol_badge(s.kind),
                    color: th().function,
                    target: PTarget::Lsp(s.path.clone(), s.pos.0, s.pos.1),
                }));
            }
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
                    color: th().accent,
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
                    .fill(th().panel)
                    .inner_margin(Margin::same(10.0))
                    .stroke(Stroke::new(1.0_f32, th().separator)),
            )
            .show(ctx, |ui| {
                ui.set_width(660.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Overal zoeken").strong().color(th().heading));
                    ui.label(
                        RichText::new("bestanden · >acties · @symbolen · #projectsymbolen · *bladwijzers · :regel")
                            .small()
                            .color(th().text_dim),
                    );
                    if indexing {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.spinner();
                            ui.label(RichText::new("indexeren…").small().color(th().text_dim));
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
                        ui.label(RichText::new("Niets gevonden").color(th().text_dim));
                        ui.add_space(12.0);
                    }
                    for (i, it) in items.iter().enumerate() {
                        let h = 26.0;
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                        let p = ui.painter();
                        if i == sel {
                            p.rect_filled(rect, 4.0, th().selection);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 4.0, th().popup_hover);
                        }
                        let ic = pos2(rect.left() + 14.0, rect.center().y);
                        if it.badge.is_empty() {
                            p.rect_filled(Rect::from_center_size(ic, vec2(9.0, 11.0)), 1.5, it.color);
                        } else {
                            p.text(ic, Align2::CENTER_CENTER, it.badge, FontId::monospace(12.0), it.color);
                        }
                        let g = p.layout_no_wrap(it.label.clone(), FontId::proportional(14.0), th().heading);
                        let lw = g.size().x;
                        p.galley(pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, th().heading);
                        p.text(
                            pos2(rect.left() + 40.0 + lw, rect.center().y),
                            Align2::LEFT_CENTER,
                            &it.detail,
                            FontId::proportional(12.0),
                            th().text_dim,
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
                    PTarget::Lsp(p, l, c) => self.goto_lsp(&p, l, c),
                    PTarget::FileLine(p, l) => self.open_file(&p, Some((l, 0))),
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
        // sneltoets vastleggen in *Sneltoetsen aanpassen*: niets anders doen
        if self.capture_key(ctx) {
            return;
        }
        // eigen sneltoetsen gaan voor de standaard
        if let Some(a) = keymap::custom_action(ctx, &self.persist.keys) {
            if ctx.input(|i| i.modifiers.alt) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
            }
            self.run_action(ctx, a);
        }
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
        // egui haalt bij Esc de focus weg; de editor die net focus had, telt dan nog mee (en houdt hem)
        let esc_now = ctx.input(|i| i.key_pressed(Key::Escape));
        let esc_editor = esc_now && self.tabs.get(self.active).map(|t| ctx.memory(|m| m.had_focus_last_frame(t.editor_id()))).unwrap_or(false);
        let editor_focused = esc_editor
            || self
                .tabs
                .get(self.active)
                .map(|t| ctx.memory(|m| m.has_focus(t.editor_id())))
                .unwrap_or(false);
        if esc_editor && !self.palette.open {
            self.focus_editor = true;
        }
        if editor_focused && !self.palette.open {
            // invulplekken van een uitgeklapte template of Emmet-afkorting: Tab springt verder
            // (ook als de aanvullijst open is; buiten de template gaat Tab gewoon verder hieronder)
            if self.tpl.is_some() {
                let shift_held = ctx.input(|i| i.modifiers.shift);
                if self.completion.is_none() && k(Modifiers::NONE, Key::Escape) {
                    self.end_template(ctx);
                } else if !shift_held && ctx.input(|i| i.key_pressed(Key::Tab)) && self.template_next(ctx) {
                    k(Modifiers::NONE, Key::Tab);
                    self.close_completion();
                }
            }
            // meerdere cursors: eerst, zodat tekst en toetsen naar alle cursors gaan
            if k(Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::J) {
                self.occurrence_action(ctx, Action::SelectAllOccurrences);
            } else if k(Modifiers::ALT | Modifiers::SHIFT, Key::J) {
                self.occurrence_action(ctx, Action::RemoveOccurrence);
            } else if k(alt, Key::J) {
                self.occurrence_action(ctx, Action::AddNextOccurrence);
            } else if k(ctrl, Key::J) {
                self.run_action(ctx, Action::InsertTemplate);
            }
            self.multi_keys(ctx);
            // Alt+Enter vóór Enter: `consume_key` met NONE matcht ook Alt+Enter
            if k(alt, Key::Enter) {
                self.show_intentions(ctx);
            }
            if let Some((_, items, sel)) = &mut self.actions {
                let n = items.len().max(1);
                if k(Modifiers::NONE, Key::ArrowDown) {
                    *sel = (*sel + 1) % n;
                } else if k(Modifiers::NONE, Key::ArrowUp) {
                    *sel = (*sel + n - 1) % n;
                } else if k(Modifiers::NONE, Key::Escape) {
                    self.actions = None;
                } else if k(Modifiers::NONE, Key::Enter) || k(Modifiers::NONE, Key::Tab) {
                    let i = *sel;
                    self.run_intention(i);
                }
            }
            if self.sig.is_some() && k(Modifiers::NONE, Key::Escape) {
                self.sig = None;
            }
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
                    self.close_completion();
                } else if k(Modifiers::NONE, Key::Enter) || k(Modifiers::NONE, Key::Tab) {
                    let i = self.completion.as_ref().map(|c| c.sel).unwrap_or(0);
                    self.accept_completion(ctx, i);
                }
            }
            if k(Modifiers::NONE, Key::Escape) {
                if self.hover.quick {
                    self.hover = Hover { seq: self.hover.seq, ..Default::default() };
                } else if self.find.open {
                    self.find.open = false;
                }
            }
            if k(cs, Key::Minus) {
                self.run_action(ctx, Action::FoldCollapse);
            } else if k(cs, Key::Equals) || k(cs, Key::Plus) {
                self.run_action(ctx, Action::FoldExpand);
            } else if k(ca, Key::Minus) {
                self.run_action(ctx, Action::FoldCollapseAll);
            } else if k(ca, Key::Equals) || k(ca, Key::Plus) {
                self.run_action(ctx, Action::FoldExpandAll);
            }
            if k(ca, Key::B) {
                self.run_action(ctx, Action::GotoImplementation);
            } else if k(ctrl, Key::B) {
                self.run_action(ctx, Action::GotoDefinition);
            } else if k(ctrl, Key::P) {
                self.param_info(None, false);
            } else if k(ctrl, Key::Q) {
                self.run_action(ctx, Action::QuickDoc);
            }
            if k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowUp) {
                self.editor_op(ctx, Op::MoveUp);
            } else if k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowDown) {
                self.editor_op(ctx, Op::MoveDown);
            } else if k(cs, Key::W) {
                self.expand_selection(ctx, false);
            } else if k(ctrl, Key::W) {
                self.expand_selection(ctx, true);
            }
            if self.persist.auto_close {
                self.auto_close_keys(ctx);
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
                // live template of Emmet-afkorting vóór de cursor, anders inspringen
                if !self.try_expand(ctx) {
                    self.editor_op(ctx, Op::Indent);
                }
            } else if k(Modifiers::NONE, Key::Enter) {
                self.editor_op(ctx, Op::Newline);
            }
        }

        // Globaal (meest specifieke combinaties eerst)
        let http_tab = self
            .tabs
            .get(self.active)
            .filter(|t| is_http_file(t.path.as_deref()) && ctx.memory(|m| m.has_focus(t.editor_id())))
            .is_some();
        let sql_tab = self
            .tabs
            .get(self.active)
            .filter(|t| t.lang == Lang::Sql && ctx.memory(|m| m.has_focus(t.editor_id())))
            .is_some();
        let a = if k(Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::T) {
            Some(Action::Refactor)
        } else if k(ca, Key::V) {
            Some(Action::ExtractVariable)
        } else if http_tab && k(ctrl, Key::Enter) {
            Some(Action::RunHttp)
        } else if sql_tab && k(ctrl, Key::Enter) {
            Some(Action::RunSql)
        } else if k(cs, Key::F10) {
            Some(Action::RunTests)
        } else if k(cs, Key::F8) {
            Some(Action::EditBreakpoint)
        } else if k(Modifiers::SHIFT, Key::F6) {
            Some(Action::RenameSymbol)
        } else if k(alt, Key::F7) {
            Some(Action::FindUsages)
        } else if k(Modifiers::SHIFT, Key::F11) {
            Some(Action::ShowBookmarks)
        } else if k(Modifiers::NONE, Key::F11) {
            Some(Action::ToggleBookmark)
        } else if k(Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::N) {
            Some(Action::GotoSymbol)
        } else if k(ca, Key::L) {
            Some(Action::FormatCode)
        } else if k(ca, Key::T) {
            Some(Action::NextTheme)
        } else if k(Modifiers::SHIFT, Key::F9) {
            Some(Action::DebugFile)
        } else if k(Modifiers::SHIFT, Key::F8) {
            Some(Action::DebugStepOut)
        } else if k(ctrl, Key::F8) {
            Some(Action::ToggleBreakpoint)
        } else if k(Modifiers::NONE, Key::F9) {
            Some(Action::DebugResume)
        } else if k(Modifiers::NONE, Key::F8) {
            Some(Action::DebugStepOver)
        } else if k(Modifiers::NONE, Key::F7) {
            Some(Action::DebugStepInto)
        } else if k(alt, Key::Num5) {
            Some(Action::ToggleDebug)
        } else if k(cs, Key::K) {
            Some(Action::GitPush)
        } else if k(cs, Key::F) {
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
        } else if k(ctrl, Key::K) {
            Some(Action::GitCommit)
        } else if k(ctrl, Key::T) {
            Some(Action::GitPull)
        } else if k(Modifiers::SHIFT, Key::F2) {
            Some(Action::PrevProblem)
        } else if k(Modifiers::NONE, Key::F2) {
            Some(Action::NextProblem)
        } else if k(alt, Key::Num6) {
            Some(Action::ToggleProblems)
        } else if k(alt, Key::Num8) {
            Some(Action::ToggleDatabase)
        } else if k(alt, Key::Num9) {
            Some(Action::ToggleDeploy)
        } else if k(ctrl | alt | Modifiers::SHIFT, Key::U) {
            Some(Action::UploadFile)
        } else if k(alt, Key::Num0) {
            Some(Action::ToggleGit)
        } else if k(cs, Key::I) {
            Some(Action::ToggleClaude)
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
        } else if k(ctrl, Key::E) {
            Some(Action::RecentFiles)
        } else if k(ctrl, Key::F4) {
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
            // Alt+cijfer kan ook als teksttoets binnenkomen; die mag niet in de editor belanden.
            if ctx.input(|i| i.modifiers.alt) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
            }
            self.run_action(ctx, a);
        }

        // Ctrl + scrollwiel → lettergrootte (boven een afbeelding zoomt de afbeelding zelf)
        let zoom = ctx.input(|i| i.zoom_delta());
        let over_image = self.zoom_rect.take().zip(ctx.input(|i| i.pointer.hover_pos())).map(|(r, p)| r.contains(p)).unwrap_or(false);
        if (zoom - 1.0).abs() > 0.001 && !over_image {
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
        if let Some(rx) = &self.todo_rx {
            if let Ok(v) = rx.try_recv() {
                self.todos = v;
                self.todo_rx = None;
            }
        }
        self.term.poll();
        for t in self.term_tabs.iter_mut().flatten() {
            t.poll();
        }
        if let Some(rx) = &self.http.rx {
            if let Ok(r) = rx.try_recv() {
                self.http.rx = None;
                self.http.resp = Some(r);
            }
        }
        self.poll_tests();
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
                    let b = egui::Button::new(a.label()).shortcut_text(keymap::effective(&self.persist.keys, *a));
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
            .frame(egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(6.0, 3.0)))
            .show(ctx, |ui| {
                if th().fancy {
                    let r = ui.max_rect();
                    let line = Rect::from_min_max(pos2(r.left() - 6.0, r.bottom() + 1.0), pos2(r.right() + 6.0, r.bottom() + 3.0));
                    deco::neon_line(&ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("menu_neon"))), line, &th());
                }
                egui::menu::bar(ui, |ui| {
                    if let Some(t) = &self.brand.icon {
                        ui.add(egui::Image::new(t).fit_to_exact_size(vec2(20.0, 20.0)));
                    }
                    ui.label(RichText::new("SuosStorm").strong().color(th().brand_purple));
                    ui.add_space(6.0);
                    ui.menu_button("Bestand", |ui| {
                        self.menu_items(
                            ui,
                            &[Some(Action::NewFile), Some(Action::OpenFile), Some(Action::OpenFolder)],
                        );
                        ui.menu_button("Recente projecten", |ui| {
                            let rec = self.persist.recent_projects.clone();
                            if rec.is_empty() {
                                ui.label(RichText::new("Nog geen projecten").color(th().text_dim));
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
                                Some(Action::LocalHistory),
                                None,
                                Some(Action::CloseTab),
                                Some(Action::CloseAll),
                                None,
                                Some(Action::Settings),
                                Some(Action::EditTemplates),
                                Some(Action::EditKeymap),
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
                                Some(Action::MoveLineUp),
                                Some(Action::MoveLineDown),
                                Some(Action::ExpandSelection),
                                Some(Action::ShrinkSelection),
                                Some(Action::AddNextOccurrence),
                                Some(Action::RemoveOccurrence),
                                Some(Action::SelectAllOccurrences),
                                Some(Action::InsertTemplate),
                                Some(Action::ToggleComment),
                                Some(Action::Complete),
                                None,
                                Some(Action::ShowIntentions),
                                Some(Action::FormatCode),
                            ],
                        );
                        ui.menu_button("Refactoren", |ui| {
                            self.menu_items(ui, &[Some(Action::RenameSymbol), Some(Action::ExtractVariable), Some(Action::Refactor)]);
                        });
                        self.menu_items(
                            ui,
                            &[
                                None,
                                Some(Action::FoldCollapse),
                                Some(Action::FoldExpand),
                                Some(Action::FoldCollapseAll),
                                Some(Action::FoldExpandAll),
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
                                Some(Action::GotoSymbol),
                                Some(Action::ShowBookmarks),
                                Some(Action::ToggleBookmark),
                                None,
                                Some(Action::GotoDefinition),
                                Some(Action::GotoImplementation),
                                Some(Action::FindUsages),
                                Some(Action::QuickDoc),
                                Some(Action::ParameterInfo),
                                Some(Action::NextProblem),
                                Some(Action::PrevProblem),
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
                                Some(Action::ToggleProblems),
                                Some(Action::ToggleGit),
                                Some(Action::ToggleDebug),
                                Some(Action::ToggleTodo),
                                Some(Action::ToggleTests),
                                Some(Action::ToggleDatabase),
                                Some(Action::ToggleDeploy),
                                Some(Action::ToggleClaude),
                                None,
                                Some(Action::SplitEditor),
                                None,
                                Some(Action::ZoomIn),
                                Some(Action::ZoomOut),
                                Some(Action::ZoomReset),
                                None,
                                Some(Action::RefreshProject),
                                Some(Action::RestartLsp),
                            ],
                        );
                        ui.separator();
                        ui.menu_button("Thema", |ui| {
                            for t in theme::THEMES {
                                if ui.radio(th().id == t.id, t.name).on_hover_text(t.desc).clicked() {
                                    self.apply_theme(ui.ctx(), t.id);
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                    ui.menu_button("Git", |ui| {
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::GitCommit),
                                Some(Action::GitPush),
                                Some(Action::GitPull),
                                None,
                                Some(Action::GitNewBranch),
                                Some(Action::GitRefresh),
                                None,
                                Some(Action::GitLog),
                                Some(Action::GitFileHistory),
                                Some(Action::GitBlame),
                                None,
                                Some(Action::GitStash),
                                Some(Action::GitUnstash),
                                None,
                                Some(Action::GitInit),
                            ],
                        );
                    });
                    ui.menu_button("Uitvoeren", |ui| {
                        self.menu_items(
                            ui,
                            &[
                                Some(Action::RunFile),
                                Some(Action::StopRun),
                                None,
                                Some(Action::DebugFile),
                                Some(Action::DebugListen),
                                Some(Action::DebugAttachNode),
                                Some(Action::DebugBrowser),
                                Some(Action::ToggleBreakpoint),
                                Some(Action::EditBreakpoint),
                                Some(Action::ShowBreakpoints),
                                None,
                                Some(Action::DebugResume),
                                Some(Action::DebugStepOver),
                                Some(Action::DebugStepInto),
                                Some(Action::DebugStepOut),
                                None,
                                Some(Action::PhpServer),
                                None,
                                Some(Action::RunTests),
                                Some(Action::RunHttp),
                                Some(Action::RunSql),
                                Some(Action::UploadFile),
                            ],
                        );
                    });
                    ui.menu_button("Help", |ui| {
                        self.menu_items(ui, &[Some(Action::Shortcuts), Some(Action::CheckUpdates), Some(Action::About)]);
                    });

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let running = self.term.job.is_some();
                        if running {
                            if ui
                                .add(egui::Button::new(RichText::new("⏹ Stop").color(th().err)))
                                .on_hover_text("Ctrl+F2")
                                .clicked()
                            {
                                self.pending.push(Action::StopRun);
                            }
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("▶ Uitvoeren").color(th().ok)))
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
        let diags = self.tab_diags(self.active);
        let errs = diags.iter().filter(|d| d.severity == 1).count();
        let warns = diags.iter().filter(|d| d.severity == 2).count();
        let lsp_state = self
            .tabs
            .get(self.active)
            .and_then(|t| t.path.as_deref())
            .and_then(lsp::server_for)
            .map(|(k, _)| (k, self.lsp.state(k)));
        let mut checkout: Option<String> = None;
        let mut set_enc: Option<(Enc, bool)> = None;
        let indent = self.indent_of(self.active);
        egui::TopBottomPanel::bottom("status")
            .exact_height(24.0)
            .frame(egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(8.0, 3.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let msg = match &self.status {
                        Some((m, t, e)) if t.elapsed() < Duration::from_secs(6) => {
                            Some((m.clone(), *e))
                        }
                        _ => None,
                    };
                    if let Some((m, e)) = msg {
                        ui.label(RichText::new(m).small().color(if e { th().err } else { th().text }));
                    } else if let Some(r) = &self.root {
                        ui.label(RichText::new(r.display().to_string()).small().color(th().text_dim));
                    }
                    if self.index_rx.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("Indexeren…").small().color(th().text_dim));
                    }
                    self.update_badge(ui);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        // Git-branch (helemaal rechts, zoals in PhpStorm)
                        if self.git.root.is_some() {
                            let st = &self.git.status;
                            let mut label = format!("⎇ {}", if st.branch.is_empty() { "?" } else { &st.branch });
                            if st.ahead > 0 {
                                label.push_str(&format!(" ↑{}", st.ahead));
                            }
                            if st.behind > 0 {
                                label.push_str(&format!(" ↓{}", st.behind));
                            }
                            let branches = self.git.branches.clone();
                            let current = st.branch.clone();
                            ui.menu_button(RichText::new(label).small().color(th().text), |ui| {
                                ui.label(RichText::new("Branches").small().color(th().text_dim));
                                for b in &branches {
                                    let txt = if *b == current { format!("● {b}") } else { format!("   {b}") };
                                    if ui.button(txt).clicked() {
                                        if *b != current {
                                            checkout = Some(b.clone());
                                        }
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                for a in [Action::GitNewBranch, Action::GitPull, Action::GitPush, Action::GitCommit] {
                                    if ui.button(a.label()).clicked() {
                                        self.pending.push(a);
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                        }
                        if let Some(img) = self.tabs.get(self.active).and_then(|t| t.image.as_ref()) {
                            ui.label(RichText::new(img.info()).small().color(th().text));
                        } else if let Some(t) = self.tabs.get(self.active) {
                            let (l, c) = edit::line_col(&t.text, t.sel.1);
                            let sel_len = t.sel.0.abs_diff(t.sel.1);
                            let small = |s: String| RichText::new(s).small().color(th().text);
                            if t.read_only {
                                ui.label(RichText::new("Alleen-lezen").small().color(th().err));
                            }
                            let il = ui.label(small(if indent.1 { "Tabs".into() } else { format!("{} spaties", indent.0) }));
                            if !t.ec.is_empty() {
                                il.on_hover_text("Volgens .editorconfig");
                            }
                            let enc_name = match (t.enc, t.bom) {
                                (Enc::Win1252, _) => "Windows-1252",
                                (Enc::Utf8, true) => "UTF-8 BOM",
                                (Enc::Utf8, false) => "UTF-8",
                            };
                            ui.menu_button(small(enc_name.into()), |ui| {
                                ui.label(RichText::new("Opslaan als").small().color(th().text_dim));
                                for (label, e, b) in [("UTF-8", Enc::Utf8, false), ("UTF-8 met BOM", Enc::Utf8, true), ("Windows-1252", Enc::Win1252, false)] {
                                    if ui.radio(t.enc == e && t.bom == b, label).clicked() {
                                        set_enc = Some((e, b));
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.label(small(if t.crlf { "CRLF".into() } else { "LF".into() }));
                            ui.label(small(t.lang.name().into()));
                            if let Some((key, st)) = &lsp_state {
                                let name = lsp::spec(key).map(|s| s.name).unwrap_or(key);
                                let (dot, col, tip) = match st {
                                    lsp::State::Running => ("●", th().ok, format!("Taalserver {name} actief")),
                                    lsp::State::Starting => ("◌", th().warn, format!("Taalserver {name} start…")),
                                    lsp::State::Failed(e) => ("○", th().err, format!("Taalserver {name}: {e}\nKlik voor instellingen")),
                                    lsp::State::Off => ("○", th().text_dim, format!("Taalserver {name} niet gestart")),
                                };
                                let r = ui.add(egui::Label::new(RichText::new(dot).small().color(col)).sense(Sense::click()));
                                if r.on_hover_text(tip).clicked() {
                                    self.pending.push(Action::Settings);
                                }
                            }
                            let n = cursors::count(t);
                            if n > 1 {
                                ui.label(RichText::new(format!("{n} cursors")).small().color(th().accent));
                            }
                            if sel_len > 0 {
                                ui.label(small(format!("{l1}:{c1} ({sel_len} tekens)", l1 = l + 1, c1 = c + 1)));
                            } else {
                                ui.label(small(format!("{}:{}", l + 1, c + 1)));
                            }
                            if errs + warns > 0 {
                                let mut job = LayoutJob::default();
                                let f = FontId::proportional(11.5);
                                if errs > 0 {
                                    job.append(&format!("✖ {errs}  "), 0.0, TextFormat { font_id: f.clone(), color: th().err, ..Default::default() });
                                }
                                if warns > 0 {
                                    job.append(&format!("⚠ {warns}"), 0.0, TextFormat { font_id: f, color: th().warn, ..Default::default() });
                                }
                                let r = ui.add(egui::Label::new(job).sense(Sense::click()));
                                if r.on_hover_text("Problemen (Alt+6) — F2 springt naar het volgende").clicked() {
                                    self.persist.show_bottom = true;
                                    self.bottom = Bottom::Problems;
                                }
                            }
                        }
                    });
                });
            });
        if let Some((e, b)) = set_enc {
            if let Some(t) = self.tabs.get_mut(self.active) {
                if (t.enc, t.bom) != (e, b) {
                    t.enc = e;
                    t.bom = b;
                    t.dirty = true;
                    self.set_status("Codering gewijzigd; wordt toegepast bij opslaan", false);
                }
            }
        }
        if let Some(b) = checkout {
            if self.tabs.iter().any(|t| t.dirty) && !self.save_all() {
                return;
            }
            self.git_op(ctx, "Checkout", vec![vec!["switch".into(), b]], None, true);
        }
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
            .frame(egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(0.0, 4.0)))
            .show(ctx, |ui| {
                let mut acts: Vec<TreeAct> = Vec::new();
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Project").strong().color(th().heading));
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
                        ui.label(RichText::new("Geen project geopend").color(th().text_dim));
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
                        let key = root.display().to_string();
                        Self::tree_context(&r, &root, true, &mut acts, self.persist.deploy.get(&key).map(|v| v.as_slice()).unwrap_or(&[]));
                        if root_open {
                            self.tree_dir(ui, &root, 1, &mut acts, false);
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
            p.rect_filled(rect, 0.0, th().tree_sel);
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, th().hover);
        }
        let x = rect.left() + 8.0 + depth as f32 * 16.0;
        let cy = rect.center().y;
        if is_dir {
            paint_chevron(p, pos2(x + 4.0, cy), open, th().text_dim);
            paint_folder_icon(p, pos2(x + 18.0, cy), dim);
        } else {
            paint_file_icon(p, pos2(x + 18.0, cy), Lang::from_path(path));
        }
        let dirty = self.tabs.iter().any(|t| t.dirty && t.path.as_deref() == Some(path));
        let change = if is_dir || self.git.by_path.is_empty() {
            None
        } else {
            self.git.by_path.get(&git::path_key(path)).copied()
        };
        let col = if dim {
            th().text_dim
        } else if let Some(c) = change {
            change_color(c)
        } else if dirty {
            th().accent
        } else if is_active {
            th().heading
        } else {
            th().text
        };
        p.text(pos2(x + 30.0, cy), Align2::LEFT_CENTER, name, FontId::proportional(13.5), col);
        resp
    }

    fn tree_context(r: &egui::Response, path: &Path, is_dir: bool, acts: &mut Vec<TreeAct>, targets: &[deploy::Target]) {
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
            Self::deploy_tree_menu(targets, ui, path, is_dir, acts);
        });
    }

    fn tree_dir(&mut self, ui: &mut egui::Ui, dir: &Path, depth: usize, acts: &mut Vec<TreeAct>, parent_dim: bool) {
        self.gitignore.add_dir(dir);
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
            let dim = parent_dim
                || (e.is_dir && project::is_ignored(&e.name))
                || self.gitignore.is_ignored(&e.path, e.is_dir);
            let r = self.tree_row(ui, &e.path, &e.name, e.is_dir, depth, open, dim);
            if r.clicked() {
                if e.is_dir {
                    acts.push(TreeAct::Toggle(e.path.clone()));
                } else {
                    acts.push(TreeAct::Open(e.path.clone()));
                }
            }
            let key = self.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default();
            Self::tree_context(&r, &e.path, e.is_dir, acts, self.persist.deploy.get(&key).map(|v| v.as_slice()).unwrap_or(&[]));
            if open {
                self.tree_dir(ui, &e.path, depth + 1, acts, dim);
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
            TreeAct::Upload(t, p) => self.deploy_upload(ctx, &t, vec![p]),
            TreeAct::Download(t, p) => self.deploy_download(ctx, &t, p),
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
            .frame(egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(0.0, 4.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Structuur").strong().color(th().heading));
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
                    ui.vertical_centered(|ui| ui.label(RichText::new("Geen bestand open").color(th().text_dim)));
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
                            ui.label(RichText::new("Geen structuur gevonden").color(th().text_dim))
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
                            p.rect_filled(rect, 0.0, th().tree_sel);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, th().hover);
                        }
                        let x = rect.left() + 10.0 + s.depth as f32 * 14.0;
                        let col = match s.kind {
                            structure::SymKind::Method | structure::SymKind::Function => th().function,
                            structure::SymKind::Heading => th().accent,
                            structure::SymKind::Selector => th().tag,
                            _ => th().typ,
                        };
                        let c = pos2(x + 7.0, rect.center().y);
                        p.circle_filled(c, 7.0, col.gamma_multiply(0.25));
                        p.text(c, Align2::CENTER_CENTER, s.kind.badge(), FontId::monospace(10.0), col);
                        p.text(
                            pos2(x + 20.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &s.name,
                            FontId::proportional(13.0),
                            th().text,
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
            .frame(egui::Frame::none().fill(th().editor_bg).inner_margin(Margin::same(0.0)))
            .show(ctx, |ui| {
                egui::Frame::none().fill(th().panel).inner_margin(Margin::symmetric(6.0, 2.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.bottom, Bottom::Terminal, "Terminal");
                        ui.selectable_value(&mut self.bottom, Bottom::Find, "Zoeken in bestanden");
                        let np: usize = self.problem_count();
                        let pl = if np > 0 { format!("Problemen ({np})") } else { "Problemen".into() };
                        ui.selectable_value(&mut self.bottom, Bottom::Problems, pl);
                        let ng = self.git.status.files.len();
                        let gl = if ng > 0 { format!("Git ({ng})") } else { "Git".into() };
                        ui.selectable_value(&mut self.bottom, Bottom::Git, gl);
                        let dl = if self.dbg.paused() {
                            RichText::new("Debug ●").color(th().warn)
                        } else if self.dbg.session() {
                            RichText::new("Debug ●").color(th().ok)
                        } else {
                            RichText::new("Debug")
                        };
                        ui.selectable_value(&mut self.bottom, Bottom::Debug, dl);
                        let tl = if self.todos.is_empty() { "TODO".to_string() } else { format!("TODO ({})", self.todos.len()) };
                        ui.selectable_value(&mut self.bottom, Bottom::Todo, tl);
                        if self.http.req.is_some() || self.bottom == Bottom::Http {
                            ui.selectable_value(&mut self.bottom, Bottom::Http, "HTTP");
                        }
                        if !self.targets().is_empty() || self.bottom == Bottom::Deploy {
                            let l = if self.deploy.jobs.is_empty() { RichText::new("Deployment") } else { RichText::new("Deployment ⬆").color(th().info) };
                            ui.selectable_value(&mut self.bottom, Bottom::Deploy, l);
                        }
                        if !self.persist.db_conns.is_empty() || self.bottom == Bottom::Database {
                            let busy = self.db.live.values().any(|l| matches!(l.state, dbui::LiveState::Connected(_)));
                            let l = if busy { RichText::new("Database ●").color(th().ok) } else { RichText::new("Database") };
                            ui.selectable_value(&mut self.bottom, Bottom::Database, l);
                        }
                        if self.tests.kind.is_some() || self.bottom == Bottom::Tests {
                            let (_, f, _) = testrun::summary(&self.tests.results);
                            let l = if self.tests.running.is_some() {
                                RichText::new("Tests ●").color(th().info)
                            } else if f > 0 {
                                RichText::new(format!("Tests ({f})")).color(th().err)
                            } else {
                                RichText::new("Tests")
                            };
                            ui.selectable_value(&mut self.bottom, Bottom::Tests, l);
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text("Verbergen").clicked() {
                                self.persist.show_bottom = false;
                            }
                            if self.bottom == Bottom::Terminal {
                                if ui.small_button("Wissen").clicked() {
                                    self.term.lines.clear();
                                    self.term.feed = terminal::Feed::default();
                                }
                                if ui.small_button("Kopiëren").on_hover_text("Alle uitvoer naar het klembord").clicked() {
                                    let all: Vec<String> = self.term.lines.iter().map(|l| terminal::strip_ansi(&l.0)).collect();
                                    ui.ctx().copy_text(all.join("\n"));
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
                    Bottom::Problems => self.problems_ui(ui),
                    Bottom::Git => self.git_ui(ui),
                    Bottom::Debug => self.debug_ui(ui),
                    Bottom::Todo => self.todo_ui(ui),
                    Bottom::Http => self.http_ui(ui),
                    Bottom::Tests => self.tests_ui(ui),
                    Bottom::Database => self.database_ui(ui),
                    Bottom::Deploy => self.deploy_ui(ui),
                }
                // De rest van het paneel opvullen: egui bewaart de hoogte van de inhoud als
                // paneelhoogte, dus een tabblad dat het paneel niet vult (de terminal, Git
                // zonder repository, …) liet het paneel terugzakken.
                let rest = ui.available_height();
                if rest > 0.0 {
                    ui.add_space(rest);
                }
            });
    }

    /// Alle problemen: diagnostiek van de taalservers plus de ingebouwde controle van open tabs.
    fn all_problems(&self) -> Vec<(PathBuf, Vec<lsp::Diag>)> {
        let mut map: HashMap<String, (PathBuf, Vec<lsp::Diag>)> = HashMap::new();
        for (p, d) in self.lsp.diags.values() {
            map.entry(git::path_key(p)).or_insert_with(|| (p.clone(), Vec::new())).1.extend(d.iter().cloned());
        }
        for t in &self.tabs {
            if let (Some(p), Some((_, m))) = (&t.path, &t.markup) {
                if !m.is_empty() {
                    map.entry(git::path_key(p)).or_insert_with(|| (p.clone(), Vec::new())).1.extend(m.iter().cloned());
                }
            }
        }
        let mut v: Vec<(PathBuf, Vec<lsp::Diag>)> = map
            .into_values()
            .map(|(p, mut d)| {
                d.retain(|x| x.severity <= 3);
                d.sort_by_key(|x| (x.severity, x.line, x.col));
                (p, d)
            })
            .filter(|x| !x.1.is_empty())
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    fn problem_count(&self) -> usize {
        self.all_problems().iter().map(|x| x.1.len()).sum()
    }

    /// Zoekt TODO/FIXME/XXX in alle projectbestanden (op een achtergrondthread).
    fn todo_scan(&mut self, ctx: &egui::Context) {
        let Some(root) = self.root.clone() else { return };
        self.todo_scanned = true;
        let files = self.index.clone();
        let q = edit::Query { text: r"\b(TODO|FIXME|XXX)\b".into(), case: true, word: false, regex: true };
        let Ok(m) = q.matcher() else { return };
        let (tx, rx) = channel();
        let rp = Self::repaint_fn(ctx);
        std::thread::spawn(move || {
            let files = if files.is_empty() { project::index_files(&root, 300_000) } else { files };
            let _ = tx.send(project::search_in_files(&files, &m, 5000));
            rp();
        });
        self.todo_rx = Some(rx);
    }

    fn todo_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.todo_scanned && self.todo_rx.is_none() && self.root.is_some() {
            self.todo_scan(&ctx);
        }
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if self.todo_rx.is_some() {
                ui.spinner();
            } else if self.root.is_none() {
                ui.label(RichText::new("Open een projectmap").small().color(th().text_dim));
            } else {
                let files: HashSet<&PathBuf> = self.todos.iter().map(|h| &h.path).collect();
                ui.label(
                    RichText::new(format!("{} TODO/FIXME in {} bestand(en)", self.todos.len(), files.len()))
                        .small()
                        .color(th().text_dim),
                );
            }
            if ui.small_button("Vernieuwen").clicked() {
                self.todo_scan(&ctx);
            }
        });
        if let Some((p, l, c)) = hits_list(ui, "todo_scroll", &self.todos, self.root.as_deref()) {
            self.open_file(&p, Some((l, c)));
        }
    }

    fn problems_ui(&mut self, ui: &mut egui::Ui) {
        let all = self.all_problems();
        let mut go: Option<(PathBuf, usize, usize)> = None;
        egui::ScrollArea::vertical().id_source("problems").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            if all.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Geen problemen gevonden.").color(th().text_dim));
                });
                let off: Vec<&str> = lsp::SERVERS
                    .iter()
                    .filter(|s| matches!(self.lsp.state(s.key), lsp::State::Failed(_)))
                    .map(|s| s.name)
                    .collect();
                if !off.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Niet actief: {} — zie Instellingen → Taalservers", off.join(", ")))
                                .small()
                                .color(th().text_dim),
                        );
                    });
                }
                return;
            }
            for (path, ds) in &all {
                let name = self
                    .root
                    .as_ref()
                    .map(|r| project::rel(r, path))
                    .unwrap_or_else(|| path.display().to_string());
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    paint_file_icon(ui.painter(), ui.cursor().min + vec2(6.0, 9.0), Lang::from_path(path));
                    ui.add_space(16.0);
                    ui.label(RichText::new(name).strong().color(th().heading));
                    ui.label(RichText::new(format!("{}", ds.len())).small().color(th().text_dim));
                });
                for d in ds {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, 0.0, th().hover);
                    }
                    let p = ui.painter();
                    p.text(pos2(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, sev_icon(d.severity), FontId::proportional(12.0), sev_color(d.severity));
                    let msg: String = d.message.lines().next().unwrap_or("").chars().take(220).collect();
                    let r = p.text(pos2(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, msg, FontId::proportional(13.0), th().text);
                    p.text(
                        pos2(r.right() + 10.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{} :{}:{}", d.source, d.line + 1, d.col + 1),
                        FontId::proportional(11.5),
                        th().text_dim,
                    );
                    let resp = resp.on_hover_text(&d.message);
                    if resp.clicked() {
                        go = Some((path.clone(), d.line, d.col));
                    }
                }
                ui.add_space(4.0);
            }
        });
        if let Some((p, l, c)) = go {
            self.goto_lsp(&p, l, c);
        }
    }

    fn git_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.root.is_none() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new("Open een projectmap om git te gebruiken.").color(th().text_dim));
            });
            return;
        }
        if self.git.root.is_none() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                if !self.project_trusted() {
                    ui.label(RichText::new("Beperkte modus: git staat uit tot je dit project vertrouwt.").color(th().text_dim));
                    if ui.button("Project vertrouwen").clicked() {
                        self.trust_project(ui.ctx());
                    }
                } else if !self.git.checked_root {
                    ui.spinner();
                    ui.label(RichText::new("Git-status ophalen…").color(th().text_dim));
                } else {
                    ui.label(RichText::new("Deze map is geen git-repository.").color(th().text_dim));
                    if ui.button("Git-repository aanmaken").clicked() {
                        self.pending.push(Action::GitInit);
                    }
                }
            });
            return;
        }
        let mut diff_for: Option<git::FileStatus> = None;
        let mut compare_for: Option<git::FileStatus> = None;
        let mut open: Option<PathBuf> = None;
        let mut rollback: Option<Vec<git::FileStatus>> = None;
        let mut do_commit: Option<bool> = None;
        // (titel, tekst, opdracht) voor een bevestigingsvenster
        let mut confirm: Option<(String, String, Vec<String>)> = None;
        // direct uit te voeren git-opdrachten (label, opdrachten)
        let mut run_git: Option<(String, Vec<Vec<String>>)> = None;
        let mut view_to: Option<GitView> = None;
        let mut show_what: Option<String> = None;
        let repo = self.git.root.clone().unwrap();
        let files = self.git.status.files.clone();
        let busy = self.git.busy.as_ref().map(|b| b.0.clone());
        let avail = ui.available_size();
        ui.horizontal_top(|ui| {
            // ── links: wijzigingen + commitbericht
            let left_w = (avail.x * 0.42).clamp(280.0, 560.0);
            ui.allocate_ui_with_layout(vec2(left_w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    let st = &self.git.status;
                    let mut b = format!("⎇ {}", st.branch);
                    if let Some(u) = &st.upstream {
                        b.push_str(&format!("  → {u}"));
                    }
                    ui.label(RichText::new(b).color(th().heading));
                    if st.ahead > 0 {
                        ui.label(RichText::new(format!("↑{}", st.ahead)).color(th().ok)).on_hover_text("Commits om te pushen");
                    }
                    if st.behind > 0 {
                        ui.label(RichText::new(format!("↓{}", st.behind)).color(th().warn)).on_hover_text("Commits om te pullen");
                    }
                    if let Some((what, abort)) = self.git.op {
                        ui.label(RichText::new(format!("⚠ {what}")).color(th().git_conflict));
                        if busy.is_none() && ui.small_button("Afbreken…").clicked() {
                            confirm = Some((
                                format!("{what}: afbreken"),
                                format!("git {} zet alle bestanden terug naar de toestand van vóór de bewerking.", abort.join(" ")),
                                abort.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                            ));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(4.0);
                        if let Some(b) = &busy {
                            ui.spinner();
                            ui.label(RichText::new(format!("{b}…")).small().color(th().text_dim));
                        } else {
                            if ui.small_button("Push").on_hover_text("Ctrl+Shift+K").clicked() {
                                self.pending.push(Action::GitPush);
                            }
                            if ui.small_button("Pull").on_hover_text("Ctrl+T").clicked() {
                                self.pending.push(Action::GitPull);
                            }
                            if ui.small_button("🔄").on_hover_text("Vernieuwen").clicked() {
                                self.pending.push(Action::GitRefresh);
                            }
                        }
                    });
                });
                ui.separator();
                let list_h = (avail.y - 150.0).max(60.0);
                egui::ScrollArea::vertical().id_source("git_files").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if files.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new("Geen wijzigingen.").color(th().text_dim));
                        });
                    } else {
                        let all = self.git.unchecked.is_empty();
                        let mut all_v = all;
                        ui.horizontal(|ui| {
                            ui.add_space(4.0);
                            if ui.checkbox(&mut all_v, RichText::new(format!("Wijzigingen ({})", files.len())).color(th().text)).changed() {
                                if all_v {
                                    self.git.unchecked.clear();
                                } else {
                                    self.git.unchecked = files.iter().map(|f| f.path.clone()).collect();
                                }
                            }
                        });
                    }
                    for f in &files {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            let mut on = !self.git.unchecked.contains(&f.path);
                            if ui.checkbox(&mut on, "").changed() {
                                if on {
                                    self.git.unchecked.remove(&f.path);
                                } else {
                                    self.git.unchecked.insert(f.path.clone());
                                }
                            }
                            let col = change_color(f.change);
                            let selected = self.git.sel.as_deref() == Some(f.path.as_str());
                            let (name, dir) = match f.path.rsplit_once('/') {
                                Some((d, n)) => (n.to_string(), d.to_string()),
                                None => (f.path.clone(), String::new()),
                            };
                            let mut txt = RichText::new(format!("{}  {name}", f.change.letter())).color(col);
                            if selected {
                                txt = txt.strong();
                            }
                            let r = ui.add(egui::Label::new(txt).sense(Sense::click()));
                            if !dir.is_empty() {
                                ui.label(RichText::new(dir).small().color(th().text_dim));
                            }
                            if let Some(o) = &f.orig {
                                ui.label(RichText::new(format!("← {o}")).small().color(th().text_dim));
                            }
                            if r.clicked() {
                                diff_for = Some(f.clone());
                            }
                            if r.double_clicked() && f.change != git::Change::Deleted {
                                open = Some(repo.join(&f.path));
                            }
                            r.context_menu(|ui| {
                                if f.change != git::Change::Deleted && ui.button("Openen").clicked() {
                                    open = Some(repo.join(&f.path));
                                    ui.close_menu();
                                }
                                if ui.button("Verschillen tonen").clicked() {
                                    diff_for = Some(f.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Naast elkaar vergelijken").clicked() {
                                    compare_for = Some(f.clone());
                                    ui.close_menu();
                                }
                                if f.change != git::Change::Untracked && f.change != git::Change::Added && ui.button("Geschiedenis").clicked() {
                                    self.git.log_file = Some(f.path.clone());
                                    view_to = Some(GitView::Log);
                                    ui.close_menu();
                                }
                                if f.change == git::Change::Conflict {
                                    ui.separator();
                                    let p = f.path.clone();
                                    if ui.button("Eigen versie gebruiken (ours)").clicked() {
                                        run_git = Some(("Conflict: eigen versie".into(), vec![
                                            vec!["checkout".into(), "--ours".into(), "--".into(), p.clone()],
                                            vec!["add".into(), "--".into(), p.clone()],
                                        ]));
                                        ui.close_menu();
                                    }
                                    if ui.button("Binnenkomende versie gebruiken (theirs)").clicked() {
                                        run_git = Some(("Conflict: binnenkomende versie".into(), vec![
                                            vec!["checkout".into(), "--theirs".into(), "--".into(), p.clone()],
                                            vec!["add".into(), "--".into(), p.clone()],
                                        ]));
                                        ui.close_menu();
                                    }
                                    if ui.button("Markeren als opgelost").clicked() {
                                        run_git = Some(("Conflict opgelost".into(), vec![vec!["add".into(), "--".into(), p.clone()]]));
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                if ui.button("Wijzigingen terugdraaien…").clicked() {
                                    rollback = Some(vec![f.clone()]);
                                    ui.close_menu();
                                }
                            });
                        });
                    }
                });
                ui.add_space(4.0);
                let r = ui.add(
                    egui::TextEdit::multiline(&mut self.git.message)
                        .hint_text("Commitbericht (Ctrl+Enter = commit)")
                        .desired_rows(3)
                        .desired_width(left_w - 10.0),
                );
                if std::mem::take(&mut self.git.focus_msg) {
                    r.request_focus();
                }
                if r.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
                    do_commit = Some(false);
                }
                ui.horizontal(|ui| {
                    let n = files.iter().filter(|f| !self.git.unchecked.contains(&f.path)).count();
                    let enabled = busy.is_none() && n > 0;
                    if ui.add_enabled(enabled, egui::Button::new(RichText::new(format!("Commit ({n})")).color(Color32::WHITE)).fill(th().widget_active)).clicked() {
                        do_commit = Some(false);
                    }
                    if ui.add_enabled(enabled, egui::Button::new("Commit en push")).clicked() {
                        do_commit = Some(true);
                    }
                    if ui.add_enabled(busy.is_none() && n > 0, egui::Button::new("Terugdraaien…")).on_hover_text("Geselecteerde wijzigingen terugdraaien").clicked() {
                        rollback = Some(files.iter().filter(|f| !self.git.unchecked.contains(&f.path)).cloned().collect());
                    }
                });
            });
            ui.separator();
            // ── rechts: verschillen, log of stashes
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    for (v, name) in [(GitView::Changes, "Verschillen"), (GitView::Log, "Log"), (GitView::Stash, "Stash")] {
                        if ui.selectable_label(self.git.view == v, name).clicked() && self.git.view != v {
                            if v == GitView::Log {
                                self.git.log_file = None;
                            }
                            view_to = Some(v);
                        }
                    }
                });
                ui.separator();
                let font = FontId::monospace((self.persist.font_size - 1.5).max(9.0));
                if self.git.view != GitView::Changes {
                    self.git_history_ui(ui, &font, &busy, &mut show_what, &mut run_git, &mut confirm, &mut view_to);
                    return;
                }
                egui::ScrollArea::both().id_source("git_diff").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some((p, d)) = &self.git.diff {
                        ui.label(RichText::new(p).strong().color(th().heading));
                        ui.add_space(2.0);
                        let job = diff_job(d, &font);
                        if d.trim().is_empty() {
                            ui.label(RichText::new("Geen verschillen (bijv. alleen regeleinden of rechten).").color(th().text_dim));
                        } else {
                            ui.label(job);
                        }
                    } else if self.git.diff_rx.is_some() {
                        ui.spinner();
                    } else if self.git.log.is_empty() {
                        ui.label(RichText::new("Klik op een bestand om de verschillen te zien. Dubbelklik om het te openen.").color(th().text_dim));
                    } else {
                        for (l, err) in self.git.log.iter().rev().take(40) {
                            ui.label(RichText::new(l).monospace().color(if *err { th().err } else { th().text_dim }));
                        }
                    }
                });
            });
        });
        if let Some(f) = diff_for {
            if self.git.sel.as_deref() == Some(f.path.as_str()) && self.git.diff.is_some() {
                self.git.sel = None;
                self.git.diff = None;
            } else {
                self.git.diff = None;
                self.git_show_diff(&ctx, &f);
            }
        }
        if let Some(p) = open {
            self.open_file(&p, None);
        }
        if let Some(f) = compare_for {
            self.git_compare(&f);
        }
        if let Some(files) = rollback {
            if !files.is_empty() {
                self.dialog = Some(Dialog::GitRollback { files });
            }
        }
        if let Some(push) = do_commit {
            self.git_commit(&ctx, push);
        }
        if let Some((title, text, cmd)) = confirm {
            self.dialog = Some(Dialog::GitConfirm { title, text, button: "Doorgaan".into(), cmds: vec![cmd] });
        }
        if let Some((label, cmds)) = run_git {
            if self.save_all() {
                self.git_op(&ctx, &label, cmds, None, true);
            }
        }
        if let Some(v) = view_to {
            self.open_git_view(&ctx, v);
        }
        if let Some(w) = show_what {
            if self.git.commit_sel.as_deref() == Some(w.as_str()) {
                self.git.commit_sel = None;
                self.git.show = None;
            } else {
                self.git_show(&ctx, w);
            }
        }
    }

    /// Log- of stashweergave in het git-paneel: lijst links, inhoud van de selectie rechts.
    #[allow(clippy::too_many_arguments)]
    fn git_history_ui(
        &mut self,
        ui: &mut egui::Ui,
        font: &FontId,
        busy: &Option<String>,
        show_what: &mut Option<String>,
        run_git: &mut Option<(String, Vec<Vec<String>>)>,
        confirm: &mut Option<(String, String, Vec<String>)>,
        view_to: &mut Option<GitView>,
    ) {
        let avail = ui.available_size();
        let list_w = (avail.x * 0.45).clamp(220.0, 520.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(list_w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_width(list_w);
                if self.git.view == GitView::Log {
                    ui.horizontal(|ui| {
                        match &self.git.log_file {
                            Some(f) => {
                                ui.label(RichText::new(format!("Geschiedenis van {f}")).color(th().heading));
                                if ui.small_button("✕").on_hover_text("Hele project tonen").clicked() {
                                    self.git.log_file = None;
                                    *view_to = Some(GitView::Log);
                                }
                            }
                            None => {
                                ui.label(RichText::new(format!("{} commits", self.git.commits.len())).color(th().text_dim));
                            }
                        }
                        if self.git.log_rx.is_some() {
                            ui.spinner();
                        }
                    });
                    let commits = self.git.commits.clone();
                    egui::ScrollArea::vertical().id_source("git_log").auto_shrink([false, false]).show_rows(ui, 20.0, commits.len(), |ui, range| {
                        for c in &commits[range] {
                            let sel = self.git.commit_sel.as_deref() == Some(c.hash.as_str());
                            ui.horizontal(|ui| {
                                ui.set_height(20.0);
                                ui.label(RichText::new(c.short()).monospace().color(th().text_dim));
                                let mut t = RichText::new(&c.subject).color(th().text);
                                if sel {
                                    t = t.strong().color(th().accent);
                                }
                                let r = ui.add(egui::Label::new(t).truncate().sense(Sense::click()));
                                let date = utc_time(c.time.max(0) as u64 * 1000);
                                let r = r.on_hover_text(format!("{}\n{} — {}{}", c.hash, c.author, date, if c.refs.is_empty() { String::new() } else { format!("\n{}", c.refs) }));
                                if r.clicked() {
                                    *show_what = Some(c.hash.clone());
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Hash kopiëren").clicked() {
                                        ui.ctx().copy_text(c.hash.clone());
                                        ui.close_menu();
                                    }
                                    if busy.is_none() && ui.button("Uitchecken (losse HEAD)").clicked() {
                                        *run_git = Some(("Uitchecken".into(), vec![vec!["checkout".into(), c.hash.clone()]]));
                                        ui.close_menu();
                                    }
                                    if busy.is_none() && ui.button("Commit terugdraaien (revert)").clicked() {
                                        *run_git = Some(("Revert".into(), vec![vec!["revert".into(), "--no-edit".into(), c.hash.clone()]]));
                                        ui.close_menu();
                                    }
                                });
                            });
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.git.stash_msg).hint_text("Omschrijving (optioneel)").desired_width(list_w - 110.0));
                        if ui.add_enabled(busy.is_none(), egui::Button::new("Stash maken")).on_hover_text("Alle wijzigingen opzijzetten, ook nieuwe bestanden").clicked() {
                            self.pending.push(Action::GitStash);
                        }
                    });
                    if self.git.stash_rx.is_some() {
                        ui.spinner();
                    } else if self.git.stashes.is_empty() {
                        ui.label(RichText::new("Geen stashes.").color(th().text_dim));
                    }
                    let stashes = self.git.stashes.clone();
                    egui::ScrollArea::vertical().id_source("git_stash").auto_shrink([false, false]).show(ui, |ui| {
                        for st in &stashes {
                            let sel = self.git.commit_sel.as_deref() == Some(st.name.as_str());
                            ui.horizontal(|ui| {
                                let mut t = RichText::new(format!("{}  {}", st.name, st.message)).color(th().text);
                                if sel {
                                    t = t.strong().color(th().accent);
                                }
                                if ui.add(egui::Label::new(t).truncate().sense(Sense::click())).clicked() {
                                    *show_what = Some(st.name.clone());
                                }
                            });
                            if sel {
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    let en = busy.is_none();
                                    if ui.add_enabled(en, egui::Button::new("Toepassen").small()).on_hover_text("Wijzigingen terugzetten en de stash bewaren").clicked() {
                                        *run_git = Some(("Stash toepassen".into(), vec![vec!["stash".into(), "apply".into(), st.name.clone()]]));
                                    }
                                    if ui.add_enabled(en, egui::Button::new("Terugzetten en verwijderen").small()).on_hover_text("git stash pop").clicked() {
                                        *run_git = Some(("Stash terugzetten".into(), vec![vec!["stash".into(), "pop".into(), st.name.clone()]]));
                                    }
                                    if ui.add_enabled(en, egui::Button::new("Verwijderen…").small()).clicked() {
                                        *confirm = Some((
                                            "Stash verwijderen".into(),
                                            format!("{} ({}) wordt definitief verwijderd.", st.name, st.message),
                                            vec!["stash".into(), "drop".into(), st.name.clone()],
                                        ));
                                    }
                                });
                            }
                        }
                    });
                }
            });
            ui.separator();
            egui::ScrollArea::both().id_source("git_show").auto_shrink([false, false]).show(ui, |ui| {
                match &self.git.show {
                    Some((_, d)) => {
                        ui.label(diff_job(d, font));
                    }
                    None if self.git.show_rx.is_some() => {
                        ui.spinner();
                    }
                    None => {
                        let hint = if self.git.view == GitView::Log { "Klik op een commit om de wijzigingen te zien." } else { "Klik op een stash om de inhoud te zien." };
                        ui.label(RichText::new(hint).color(th().text_dim));
                    }
                }
            });
        });
    }

    // ─────────── Refactoren ───────────

    /// Ctrl+Alt+V: de selectie in een nieuwe variabele zetten en die meteen laten hernoemen.
    fn extract_variable(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        if t.read_only {
            return;
        }
        let style = match t.lang {
            Lang::Php => edit::VarStyle::Php,
            Lang::JavaScript | Lang::TypeScript => edit::VarStyle::Js,
            Lang::Python => edit::VarStyle::Python,
            Lang::Rust => edit::VarStyle::Rust,
            _ => {
                self.set_status("Variabele extraheren werkt in PHP, JavaScript, TypeScript, Python en Rust", true);
                return;
            }
        };
        let id = t.editor_id();
        let (a, b) = get_sel(ctx, id).unwrap_or(t.sel);
        if a == b {
            self.set_status("Selecteer eerst de uitdrukking die een variabele moet worden", false);
            return;
        }
        match edit::extract_variable(&mut t.text, a.min(b), a.max(b), style) {
            Some(at) => {
                t.dirty = true;
                t.rev += 1;
                // cursor in de nieuwe naam (na de $) en meteen hernoemen
                let ci = at + usize::from(style == edit::VarStyle::Php);
                t.sel = (ci, ci);
                set_sel(ctx, id, ci, ci);
                self.start_rename(ctx);
            }
            None => self.set_status("Selecteer een uitdrukking op één regel", false),
        }
    }

    // ─────────── Editor naast elkaar ───────────

    /// Zet een tweede editorvak aan (met de vorige tab) of uit.
    fn toggle_split(&mut self) {
        if self.split.take().is_some() {
            return;
        }
        let Some(cur) = self.tabs.get(self.active).map(|t| t.uid) else { return };
        let other = if self.split_last != cur && self.tabs.iter().any(|t| t.uid == self.split_last) {
            Some(self.split_last)
        } else {
            self.tabs.iter().map(|t| t.uid).find(|u| *u != cur)
        };
        match other {
            Some(u) => {
                self.split = Some(u);
                self.split_right = true;
            }
            None => self.set_status("Open een tweede bestand om naast elkaar te bekijken", false),
        }
    }

    /// Opent tab `i` in het andere vak.
    fn open_in_split(&mut self, i: usize) {
        let Some(u) = self.tabs.get(i).map(|t| t.uid) else { return };
        if i == self.active {
            // dezelfde tab: de vorige tab wordt actief, deze gaat naar het andere vak
            let other = self.tabs.iter().position(|t| t.uid != u && t.uid == self.split_last).or_else(|| self.tabs.iter().position(|t| t.uid != u));
            let Some(o) = other else {
                self.set_status("Open een tweede bestand om naast elkaar te bekijken", false);
                return;
            };
            self.active = o;
        }
        self.split = Some(u);
        self.split_right = true;
    }

    // ─────────── HTTP-client ───────────

    /// Voert het verzoek uit waar de cursor in staat (in een .http-bestand).
    fn run_http(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if !is_http_file(t.path.as_deref()) {
            self.set_status("HTTP-verzoeken staan in .http-bestanden", true);
            return;
        }
        let cur = get_sel(ctx, t.editor_id()).map(|s| s.1).unwrap_or(t.sel.1);
        let line = edit::line_col(&t.text, cur).0;
        let Some(req) = http::request_at(&t.text, line) else {
            self.set_status("Geen verzoek op deze plek (bijv. GET https://…)", true);
            return;
        };
        let Some(curl) = lsp::find_program("curl") else {
            self.set_status("curl niet gevonden in PATH", true);
            return;
        };
        let curl = curl.to_string_lossy().into_owned();
        let r = req.clone();
        self.http.rx = Some(bg(ctx, move || http::send(&curl, &r)));
        self.http.req = Some(req);
        self.http.resp = None;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Http;
    }

    fn http_ui(&mut self, ui: &mut egui::Ui) {
        let font = FontId::monospace((self.persist.font_size - 1.5).max(9.0));
        egui::Frame::none().inner_margin(Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
            let Some(req) = self.http.req.clone() else {
                ui.label(RichText::new("Open een .http-bestand en druk Ctrl+Enter in een verzoek.").color(th().text_dim));
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&req.method).strong().color(th().keyword));
                ui.add(egui::Label::new(RichText::new(&req.url).monospace().color(th().text)).truncate());
            });
            if self.http.rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Bezig…").color(th().text_dim));
                });
                return;
            }
            let mut open_tab: Option<String> = None;
            match &self.http.resp {
                None => {}
                Some(Err(e)) => {
                    ui.label(RichText::new(e).color(th().err));
                }
                Some(Ok(r)) => {
                    ui.horizontal(|ui| {
                        let col = match r.status {
                            200..=299 => th().ok,
                            300..=399 => th().info,
                            400..=499 => th().warn,
                            _ => th().err,
                        };
                        ui.label(RichText::new(&r.status_line).strong().color(col));
                        ui.label(RichText::new(format!("{} ms · {} bytes", r.millis, r.body.len())).small().color(th().text_dim));
                        ui.toggle_value(&mut self.http.headers, format!("Headers ({})", r.headers.len()));
                        if ui.small_button("Kopiëren").clicked() {
                            ui.ctx().copy_text(r.pretty_body());
                        }
                        if ui.small_button("In tabblad openen").clicked() {
                            open_tab = Some(r.pretty_body());
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::both().id_source("http_body").auto_shrink([false, false]).show(ui, |ui| {
                        if self.http.headers {
                            for (k, v) in &r.headers {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{k}:")).monospace().color(th().attr));
                                    ui.label(RichText::new(v).monospace().color(th().text));
                                });
                            }
                            ui.separator();
                        }
                        let body = r.pretty_body();
                        let shown: String = body.chars().take(500_000).collect();
                        ui.label(RichText::new(shown).font(font.clone()).color(th().text));
                        if body.len() > 500_000 {
                            ui.label(RichText::new("… (ingekort; open in een tabblad voor alles)").color(th().text_dim));
                        }
                    });
                }
            }
            if let Some(body) = open_tab {
                self.new_untitled();
                if let Some(t) = self.tabs.last_mut() {
                    t.text = body;
                    t.rev += 1;
                }
            }
        });
    }

    // ─────────── Tests ───────────

    /// Zoekt een terminal (actief of niet) op naam.
    fn term_named(&self, name: &str) -> Option<&Term> {
        if self.term.name == name {
            return Some(&self.term);
        }
        self.term_tabs.iter().flatten().find(|t| t.name == name)
    }

    /// Start de tests van het project in de terminal. `filter` = alleen tests met deze naam.
    fn run_tests(&mut self, ctx: &egui::Context, filter: String) {
        let Some(root) = self.root.clone() else {
            self.set_status("Open eerst een projectmap", true);
            return;
        };
        let Some(kind) = testrun::detect(&root) else {
            self.set_status("Geen tests gevonden (PHPUnit, pytest, Vitest, npm test of cargo test)", true);
            return;
        };
        if self.term.job.is_some() {
            self.set_status("Er draait al een proces in de terminal", true);
            return;
        }
        if !self.save_all() {
            return;
        }
        let junit = matches!(kind, testrun::Kind::PhpUnit | testrun::Kind::Pytest | testrun::Kind::Vitest)
            .then(|| std::env::temp_dir().join(format!("suosstorm-tests-{}.xml", std::process::id())));
        if let Some(j) = &junit {
            let _ = std::fs::remove_file(j);
        }
        let cmd = testrun::command(kind, &root, junit.as_deref().unwrap_or(Path::new("")), &filter);
        self.term.cwd = root;
        self.tests.kind = Some(kind);
        self.tests.filter = filter;
        self.tests.sel = None;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Terminal;
        let start = self.term.lines.len();
        self.term_run(cmd, ctx);
        if self.term.job.is_some() {
            self.tests.running = Some((self.term.name.clone(), start, junit));
        }
    }

    /// Leest de resultaten zodra de testrun klaar is.
    fn poll_tests(&mut self) {
        let Some((name, start, junit)) = self.tests.running.clone() else { return };
        let Some(t) = self.term_named(&name) else {
            self.tests.running = None;
            return;
        };
        if t.job.is_some() {
            return;
        }
        let root = self.root.clone().unwrap_or_default();
        let results = match (&junit, self.tests.kind) {
            (Some(j), _) => std::fs::read_to_string(j).map(|x| testrun::parse_junit(&x, &root)).unwrap_or_default(),
            (None, Some(testrun::Kind::Cargo)) => {
                let lines: Vec<String> = t.lines.iter().skip(start).map(|l| terminal::strip_ansi(&l.0)).collect();
                let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
                testrun::parse_cargo(&refs, &root)
            }
            _ => Vec::new(),
        };
        if let Some(j) = &junit {
            let _ = std::fs::remove_file(j);
        }
        self.tests.running = None;
        self.tests.no_report = results.is_empty();
        let mut results = results;
        results.sort_by(|a, b| a.status.cmp(&b.status).then_with(|| (&a.suite, &a.name).cmp(&(&b.suite, &b.name))));
        self.tests.results = results;
        let (p, f, sk) = testrun::summary(&self.tests.results);
        if !self.tests.no_report {
            self.set_status(format!("Tests: {p} geslaagd, {f} mislukt, {sk} overgeslagen"), f > 0);
            self.bottom = Bottom::Tests;
        }
    }

    fn tests_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut rerun: Option<String> = None;
        let mut goto: Option<(PathBuf, usize)> = None;
        egui::Frame::none().inner_margin(Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (p, f, sk) = testrun::summary(&self.tests.results);
                if let Some(k) = self.tests.kind {
                    ui.label(RichText::new(k.name()).strong().color(th().heading));
                }
                if self.tests.running.is_some() {
                    ui.spinner();
                    ui.label(RichText::new("Tests draaien… (uitvoer in de terminal)").color(th().text_dim));
                } else if self.tests.no_report {
                    ui.label(RichText::new("Geen leesbaar rapport; zie de uitvoer in de terminal.").color(th().text_dim));
                } else {
                    ui.label(RichText::new(format!("✓ {p}")).color(th().ok));
                    ui.label(RichText::new(format!("✗ {f}")).color(if f > 0 { th().err } else { th().text_dim }));
                    ui.label(RichText::new(format!("○ {sk}")).color(th().text_dim));
                }
                if !self.tests.filter.is_empty() {
                    ui.label(RichText::new(format!("filter: {}", self.tests.filter)).small().color(th().text_dim));
                }
                if self.tests.running.is_none() {
                    if ui.small_button("Alles opnieuw").on_hover_text("Ctrl+Shift+F10").clicked() {
                        rerun = Some(String::new());
                    }
                    ui.toggle_value(&mut self.tests.only_failed, "Alleen mislukte");
                }
            });
            ui.separator();
            let avail = ui.available_size();
            ui.horizontal_top(|ui| {
                let lw = (avail.x * 0.5).clamp(260.0, 700.0);
                ui.allocate_ui_with_layout(vec2(lw, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                    ui.set_width(lw);
                    egui::ScrollArea::vertical().id_source("tests_list").auto_shrink([false, false]).show(ui, |ui| {
                        for (i, t) in self.tests.results.iter().enumerate() {
                            let failed = matches!(t.status, testrun::Status::Failed | testrun::Status::Error);
                            if self.tests.only_failed && !failed {
                                continue;
                            }
                            let (icon, col) = match t.status {
                                testrun::Status::Passed => ("✓", th().ok),
                                testrun::Status::Failed | testrun::Status::Error => ("✗", th().err),
                                testrun::Status::Skipped => ("○", th().text_dim),
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icon).color(col));
                                let sel = self.tests.sel == Some(i);
                                let txt = RichText::new(&t.name).color(if sel { th().accent } else { th().text });
                                let r = ui.add(egui::Label::new(txt).truncate().sense(Sense::click()));
                                if !t.suite.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&t.suite).small().color(th().text_dim)).truncate());
                                }
                                if r.clicked() {
                                    self.tests.sel = Some(i);
                                }
                                if r.double_clicked() {
                                    if let (Some(f), l) = (&t.file, t.line) {
                                        goto = Some((f.clone(), l.unwrap_or(1)));
                                    }
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Alleen deze test uitvoeren").clicked() {
                                        rerun = Some(t.name.clone());
                                        ui.close_menu();
                                    }
                                    if t.file.is_some() && ui.button("Ga naar test").clicked() {
                                        goto = t.file.clone().map(|f| (f, t.line.unwrap_or(1)));
                                        ui.close_menu();
                                    }
                                });
                            });
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::both().id_source("tests_msg").auto_shrink([false, false]).show(ui, |ui| {
                    match self.tests.sel.and_then(|i| self.tests.results.get(i)) {
                        Some(t) => {
                            ui.label(RichText::new(format!("{}::{}", t.suite, t.name)).strong().color(th().heading));
                            if let Some(f) = &t.file {
                                let loc = format!("{}{}", f.display(), t.line.map(|l| format!(":{l}")).unwrap_or_default());
                                if ui.link(loc).clicked() {
                                    goto = Some((f.clone(), t.line.unwrap_or(1)));
                                }
                            }
                            if t.seconds > 0.0 {
                                ui.label(RichText::new(format!("{:.3} s", t.seconds)).small().color(th().text_dim));
                            }
                            if !t.message.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(&t.message).monospace().color(th().text));
                            }
                        }
                        None => {
                            ui.label(RichText::new("Klik op een test voor de melding; dubbelklik opent de test.").color(th().text_dim));
                        }
                    }
                });
            });
        });
        if let Some(f) = rerun {
            self.run_tests(&ctx, f);
        }
        if let Some((p, l)) = goto {
            self.open_file(&p, Some((l.saturating_sub(1), 0)));
        }
    }

    // ─────────── Vergelijken ───────────

    /// Bestand uit het git-paneel naast elkaar vergelijken: HEAD links, huidige tekst rechts.
    fn git_compare(&mut self, f: &git::FileStatus) {
        let Some(root) = self.git.root.clone() else { return };
        let path = root.join(&f.path);
        let head = if f.change == git::Change::Untracked || f.change == git::Change::Added {
            String::new()
        } else {
            git::head_content(&root, f.orig.as_deref().unwrap_or(&f.path)).unwrap_or_default()
        };
        let cur = match self.tabs.iter().find(|t| t.path.as_deref().map(git::path_key) == Some(git::path_key(&path))) {
            Some(t) => t.text.clone(),
            None if f.change == git::Change::Deleted => String::new(),
            None => match std::fs::read(&path) {
                Ok(b) if !project::is_binary(&b) => String::from_utf8_lossy(&b).replace("\r\n", "\n"),
                Ok(_) => {
                    self.set_status("Binair bestand", true);
                    return;
                }
                Err(e) => {
                    self.set_status(format!("Kan niet lezen: {e}"), true);
                    return;
                }
            },
        };
        let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
        self.compare = Some(Compare::new(name, "HEAD".into(), "Huidige versie".into(), &head, &cur));
    }

    fn compare_ui(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.compare else { return };
        let mut open = true;
        let font = FontId::monospace((self.persist.font_size - 1.5).max(9.0));
        egui::Window::new(format!("Vergelijken: {}", c.title))
            .id(Id::new("compare_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([1000.0, 600.0])
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(10.0)))
            .show(ctx, |ui| {
                let starts = change_starts(&c.rows);
                ui.horizontal(|ui| {
                    let w = ui.available_width() / 2.0;
                    ui.allocate_ui(vec2(w, 20.0), |ui| {
                        ui.label(RichText::new(&c.left_title).strong().color(th().heading));
                    });
                    ui.label(RichText::new(&c.right_title).strong().color(th().heading));
                });
                ui.horizontal(|ui| {
                    if starts.is_empty() {
                        ui.label(RichText::new("Geen verschillen").color(th().ok));
                    } else {
                        ui.label(RichText::new(format!("{} wijziging(en)", starts.len())).color(th().text_dim));
                        let cur = c.jump.unwrap_or(0);
                        if ui.small_button("▲").on_hover_text("Vorige wijziging").clicked() {
                            c.jump = starts.iter().rev().find(|&&s| s < cur).or(starts.last()).copied();
                        }
                        if ui.small_button("▼").on_hover_text("Volgende wijziging").clicked() {
                            c.jump = starts.iter().find(|&&s| s > cur || (c.jump.is_none() && s >= cur)).or(starts.first()).copied();
                        }
                    }
                });
                ui.separator();
                let h = ui.available_height().max(100.0);
                let mut j = c.jump;
                side_by_side_ui(ui, &c.rows, &font, "compare_rows", h, &mut j);
            });
        if !open {
            self.compare = None;
        }
    }

    /// Wisselt naar terminal `i` (de huidige gaat terug in zijn eigen plek).
    fn switch_term(&mut self, i: usize) {
        if i == self.term_i || i >= self.term_tabs.len() {
            return;
        }
        let Some(t) = self.term_tabs[i].take() else { return };
        let old = std::mem::replace(&mut self.term, t);
        self.term_tabs[self.term_i] = Some(old);
        self.term_i = i;
        self.term.focus = true;
    }

    fn new_term(&mut self, shell: String) {
        let n = (1..).find(|n| {
            let s = n.to_string();
            self.term.name != s && !self.term_tabs.iter().flatten().any(|t| t.name == s)
        });
        let cwd = self.term.cwd.clone();
        self.term_tabs.push(Some(Term::new(n.unwrap_or(1).to_string(), cwd, shell)));
        self.switch_term(self.term_tabs.len() - 1);
    }

    fn close_term(&mut self, i: usize) {
        if self.term_tabs.len() <= 1 || i >= self.term_tabs.len() {
            return;
        }
        if i == self.term_i {
            let other = if i == 0 { 1 } else { i - 1 };
            self.switch_term(other);
        }
        if let Some(t) = self.term_tabs.remove(i) {
            if let Some(j) = &t.job {
                j.kill();
            }
        }
        if self.term_i > i {
            self.term_i -= 1;
        }
    }

    fn terminal_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let font = FontId::monospace((self.persist.font_size - 1.0).max(9.0));
        let row_h = ui.fonts(|f| f.row_height(&font));
        // ── tabbladen
        let mut switch: Option<usize> = None;
        let mut close: Option<usize> = None;
        let mut new_shell: Option<String> = None;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            for i in 0..self.term_tabs.len() {
                let t = if i == self.term_i { &self.term } else { self.term_tabs[i].as_ref().unwrap_or(&self.term) };
                let busy = if t.job.is_some() { " ●" } else { "" };
                let label = format!("{}: {}{busy}", t.name, t.shell);
                let r = ui.selectable_label(i == self.term_i, RichText::new(label).small()).on_hover_text(terminal::shell_name(&t.shell));
                if r.clicked() {
                    switch = Some(i);
                }
                if r.middle_clicked() {
                    close = Some(i);
                }
                if self.term_tabs.len() > 1 && ui.small_button("×").on_hover_text("Terminal sluiten (stopt het proces)").clicked() {
                    close = Some(i);
                }
            }
            ui.menu_button("+", |ui| {
                for (k, n) in terminal::SHELLS {
                    if ui.button(*n).clicked() {
                        new_shell = Some(k.to_string());
                        ui.close_menu();
                    }
                }
            })
            .response
            .on_hover_text("Nieuwe terminal");
            if self.term.job.is_some() {
                ui.separator();
                if ui.small_button("Einde invoer").on_hover_text("Stdin sluiten (zoals Ctrl+Z / Ctrl+D)").clicked() {
                    if let Some(j) = &self.term.job {
                        j.close_stdin();
                    }
                }
            }
        });
        if let Some(i) = switch {
            self.switch_term(i);
        }
        if let Some(i) = close {
            self.close_term(i);
        }
        if let Some(sh) = new_shell {
            self.new_term(sh);
        }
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
                        TLine::Cmd => th().accent,
                        TLine::Out => th().text,
                        TLine::Err => th().err,
                        TLine::Info => th().text_dim,
                    };
                    if s.contains('\u{1b}') {
                        let mut job = LayoutJob::default();
                        for sp in terminal::ansi_spans(s) {
                            let mut c = sp.fg.map(|i| th().ansi[i as usize]).unwrap_or(col);
                            if sp.bold && sp.fg.is_none() {
                                c = th().heading;
                            }
                            job.append(&sp.text, 0.0, TextFormat { font_id: font.clone(), color: c, ..Default::default() });
                        }
                        ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
                    } else {
                        ui.add(
                            egui::Label::new(RichText::new(s).font(font.clone()).color(col))
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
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
            let running = self.term.job.is_some();
            if running {
                ui.label(RichText::new("invoer ›").font(font.clone()).color(th().warn));
            } else {
                ui.label(RichText::new(format!("{short}>")).font(font.clone()).color(th().accent));
            }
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
                    .hint_text(if running { "invoer voor het lopende proces…" } else { "commando…" }),
            );
            if std::mem::take(&mut self.term.focus) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let cmd = std::mem::take(&mut self.term.input);
                if running {
                    self.term.send_input(&cmd);
                } else {
                    self.term_exec(cmd, &ctx, true);
                }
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
                ui.toggle_value(&mut self.fif.word, "W").on_hover_text("Hele woorden");
                ui.toggle_value(&mut self.fif.regex, ".*").on_hover_text("Reguliere expressie ($1 in de vervangtekst)");
                if ui.button("Zoeken").clicked() {
                    run = true;
                }
                ui.toggle_value(&mut self.fif.show_replace, "Vervangen");
                if self.fif.rx.is_some() {
                    ui.spinner();
                } else if let Some(l) = &self.fif.label {
                    ui.label(RichText::new(l).small().color(th().text_dim));
                } else if let Some(q) = &self.fif.searched {
                    let n = self.fif.results.len();
                    let files: HashSet<&PathBuf> = self.fif.results.iter().map(|h| &h.path).collect();
                    ui.label(
                        RichText::new(format!("{n} resultaten voor ‘{q}’ in {} bestanden", files.len()))
                            .small()
                            .color(th().text_dim),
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
                        match self.fif_query().matcher() {
                            Ok(m) => {
                                let (nf, nr) = project::replace_in_files(&files, &m, &self.fif.rep);
                                self.reload_clean_tabs();
                                self.set_status(format!("{nr} vervangingen in {nf} bestanden"), false);
                                run = true;
                            }
                            Err(e) => self.set_status(format!("Ongeldige reguliere expressie: {e}"), true),
                        }
                    }
                });
            }
            if run {
                self.fif_run(&ctx);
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
                        p.rect_filled(rect, 0.0, th().hover);
                    }
                    let rel = root.as_ref().map(|r| project::rel(r, &h.path)).unwrap_or_default();
                    let loc = format!("{rel}:{}", h.line + 1);
                    let g = p.layout_no_wrap(loc, FontId::proportional(12.5), th().accent);
                    let w = g.size().x;
                    p.galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, th().accent);
                    p.text(
                        pos2(rect.left() + 22.0 + w, rect.center().y),
                        Align2::LEFT_CENTER,
                        &h.text,
                        FontId::monospace(12.5),
                        th().text,
                    );
                    if resp.clicked() {
                        open = Some((h.path.clone(), h.line, h.col));
                    }
                }
            });
        if let Some((p, l, c)) = open {
            self.open_file(&p, Some((l, c)));
            // zoekterm meteen markeren (niet bij gebruik/implementaties)
            if self.fif.label.is_some() {
                return;
            }
            self.find.query = self.fif.query.clone();
            self.find.case = self.fif.case;
            self.find.word = self.fif.word;
            self.find.regex = self.fif.regex;
        }
    }

    /// Start *Zoeken in bestanden* met de huidige zoekopdracht (op een achtergrondthread).
    fn fif_run(&mut self, ctx: &egui::Context) {
        if self.fif.query.is_empty() {
            return;
        }
        let m = match self.fif_query().matcher() {
            Ok(m) => m,
            Err(e) => {
                self.set_status(format!("Ongeldige reguliere expressie: {e}"), true);
                return;
            }
        };
        let Some(root) = self.root.clone() else {
            self.set_status("Open eerst een projectmap", true);
            return;
        };
        let files = self.index.clone();
        let (tx, rx) = channel();
        let rp = Self::repaint_fn(ctx);
        std::thread::spawn(move || {
            let files = if files.is_empty() { project::index_files(&root, 300_000) } else { files };
            let hits = project::search_in_files(&files, &m, 5000);
            let _ = tx.send(hits);
            rp();
        });
        self.fif.rx = Some(rx);
        self.fif.label = None;
        self.fif.searched = Some(self.fif.query.clone());
    }

    fn fif_query(&self) -> edit::Query {
        edit::Query { text: self.fif.query.clone(), case: self.fif.case, word: self.fif.word, regex: self.fif.regex }
    }

    // ─────────── UI: centraal (tabs + editor) ───────────

    fn central_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(th().editor_bg))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if self.tabs.is_empty() {
                    self.welcome_ui(ui);
                    return;
                }
                self.tabbar_ui(ui);
                // De tabbalk kan zojuist het laatste tabblad hebben gesloten.
                if self.tabs.is_empty() {
                    ui.ctx().request_repaint();
                    return;
                }
                let act_uid = self.tabs[self.active.min(self.tabs.len() - 1)].uid;
                // tab uit het andere vak aangeklikt in de tabbalk: vakken wisselen van inhoud
                if self.split == Some(act_uid) {
                    self.split = Some(self.split_last).filter(|u| *u != act_uid && self.tabs.iter().any(|t| t.uid == *u));
                    self.split_right = !self.split_right;
                }
                let other = self.split.and_then(|u| self.tabs.iter().position(|t| t.uid == u));
                if other.is_none() {
                    self.split = None;
                }
                match other {
                    None => {
                        if self.find.open {
                            self.findbar_ui(ui);
                        }
                        self.editor_ui(ui, self.active);
                    }
                    Some(o) => {
                        let avail = ui.available_size();
                        let w = ((avail.x - 1.0) / 2.0).floor();
                        let act = self.active;
                        let mut clicked_other = false;
                        ui.horizontal_top(|ui| {
                            for left in [true, false] {
                                // split_right: het andere vak staat rechts, het actieve dus links
                                let is_act = left == self.split_right;
                                ui.allocate_ui_with_layout(vec2(w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(w);
                                    ui.set_height(avail.y);
                                    self.split_rects[usize::from(!left)] = ui.max_rect();
                                    let idx = if is_act { act } else { o };
                                    // kopregel met de bestandsnaam van dit vak
                                    let title = self.tabs[idx].title();
                                    let dirty = if self.tabs[idx].dirty { " ●" } else { "" };
                                    egui::Frame::none().fill(if is_act { th().panel } else { th().panel_dark }).inner_margin(Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
                                        ui.set_width(w - 16.0);
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(format!("{title}{dirty}")).small().color(if is_act { th().heading } else { th().text_dim }))
                                                .sense(Sense::click()),
                                        );
                                        if r.clicked() && !is_act {
                                            clicked_other = true;
                                        }
                                    });
                                    if is_act && self.find.open {
                                        self.findbar_ui(ui);
                                    }
                                    if self.editor_ui(ui, idx) && !is_act {
                                        clicked_other = true;
                                    }
                                });
                                if left {
                                    let (r, _) = ui.allocate_exact_size(vec2(1.0, avail.y), Sense::hover());
                                    ui.painter().rect_filled(r, 0.0, th().separator);
                                }
                            }
                        });
                        if clicked_other {
                            // het andere vak wordt actief; de vakken blijven op hun plek
                            self.split = Some(act_uid);
                            self.active = o;
                            self.split_right = !self.split_right;
                            self.focus_editor = true;
                        }
                    }
                }
                self.split_last = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
            });
    }

    fn welcome_ui(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let full = ui.max_rect();
        // achtergrond: synthwave-zonsondergang met palmbomen (neonthema's)
        if t.fancy {
            deco::synthwave(ui.painter(), full, &t);
        }
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let avail = ui.available_size();
        ui.add_space((avail.y * 0.05).max(10.0));
        ui.vertical_centered(|ui| {
            // logo (huisstijl); de tekst "SuosStorm" staat al in het logo
            match &self.brand.logo {
                Some(tex) => {
                    let ts = tex.size_vec2();
                    let w = (avail.x * 0.5).clamp(240.0, 500.0).min((avail.y * 0.42) * ts.x / ts.y);
                    ui.add(egui::Image::new(tex).fit_to_exact_size(vec2(w, w * ts.y / ts.x)));
                }
                None => {
                    ui.label(RichText::new("SuosStorm").size(34.0).strong().color(t.heading));
                }
            }
            ui.add_space(14.0);
            // inhoud op een (half)doorzichtig paneel, zodat het leesbaar blijft boven de scène
            let frame = egui::Frame::none()
                .fill(if t.fancy { alpha(t.panel_dark, 225) } else { Color32::TRANSPARENT })
                .stroke(if t.fancy { Stroke::new(1.0_f32, alpha(t.accent, 120)) } else { Stroke::NONE })
                .rounding(14.0)
                .inner_margin(Margin::symmetric(22.0, 16.0));
            frame.show(ui, |ui| {
                ui.set_max_width(560.0);
                ui.vertical_centered(|ui| {
                    // tagline in het paneel (op de zon zelf is hij niet leesbaar)
                    let tag = RichText::new("Snel. Licht. Native.").size(16.0).strong().color(if t.fancy { t.accent2 } else { t.brand_blue });
                    ui.label(tag);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let w = 3.0 * 150.0 + 2.0 * 8.0;
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let big = |s: &str| egui::Button::new(RichText::new(s).size(14.0)).min_size(vec2(150.0, 36.0));
                        if ui.add(big("Map openen…")).clicked() {
                            self.pending.push(Action::OpenFolder);
                        }
                        if ui.add(big("Bestand openen…")).clicked() {
                            self.pending.push(Action::OpenFile);
                        }
                        if ui.add(big("Nieuw bestand")).clicked() {
                            self.pending.push(Action::NewFile);
                        }
                    });
                    let rec: Vec<PathBuf> =
                        self.persist.recent_projects.iter().filter(|p| p.is_dir()).take(6).cloned().collect();
                    if !rec.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Recente projecten").strong().color(t.heading));
                        ui.add_space(2.0);
                        for p in rec {
                            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let mut job = LayoutJob::default();
                            job.append(&name, 0.0, TextFormat { font_id: FontId::proportional(14.0), color: t.accent, ..Default::default() });
                            job.append(
                                &format!("   {}", p.display()),
                                0.0,
                                TextFormat { font_id: FontId::proportional(12.0), color: t.text_dim, ..Default::default() },
                            );
                            let r = ui.add(egui::Label::new(job).sense(Sense::click()));
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if r.clicked() {
                                self.pending_project = Some(p);
                            }
                        }
                    }
                    ui.add_space(14.0);
                    let tips = [
                        ("Overal zoeken", "Shift Shift"),
                        ("Actie zoeken", "Ctrl+Shift+A"),
                        ("Zoeken in bestanden", "Ctrl+Shift+F"),
                        ("Terminal", "Alt+F12"),
                        ("Thema wisselen", "Ctrl+Alt+T"),
                    ];
                    egui::Grid::new("tips").num_columns(2).spacing([24.0, 5.0]).show(ui, |ui| {
                        for (a, b) in tips {
                            ui.label(RichText::new(a).color(t.text_dim));
                            ui.label(RichText::new(b).color(if t.fancy { t.accent2 } else { t.accent }).monospace());
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("Tip: sleep een map of bestand op dit venster om het te openen.").small().color(t.text_dim));
                });
            });
        });
    }

    fn tabbar_ui(&mut self, ui: &mut egui::Ui) {
        enum TA {
            Activate(usize),
            Close(usize),
            CloseOthers(usize),
            CopyPath(usize),
            Reveal(usize),
            Split(usize),
        }
        let mut acts: Vec<TA> = Vec::new();
        let h = 30.0;
        egui::Frame::none().fill(th().panel).show(ui, |ui| {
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
                            let col = if active { th().heading } else { th().text };
                            let g = ui.painter().layout_no_wrap(title, font, col);
                            let w = g.size().x + 54.0;
                            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let p = ui.painter();
                            let hovered = resp.hovered();
                            let bg = if active {
                                th().editor_bg
                            } else if hovered {
                                th().popup_hover
                            } else {
                                th().panel
                            };
                            p.rect_filled(rect, 0.0, bg);
                            if active {
                                let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.5), rect.max);
                                if th().fancy {
                                    deco::hgradient(p, bar, &th().grad);
                                } else {
                                    p.rect_filled(bar, 0.0, th().accent);
                                }
                            }
                            p.line_segment(
                                [rect.right_top(), rect.right_bottom()],
                                Stroke::new(1.0_f32, th().border),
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
                                p.rect_filled(xr, 3.0, th().widget_hover);
                            }
                            if active || hovered {
                                paint_cross(p, xc, if over_x { th().heading } else { th().text_dim });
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
                                if ui.button("Naast elkaar openen").clicked() {
                                    acts.push(TA::Split(i));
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
                TA::Split(i) => self.open_in_split(i),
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
        let mut q_err: Option<String> = None;
        let (count, current) = match self.tabs.get(self.active) {
            Some(t) if !self.find.query.is_empty() => match self.find.q().matcher() {
                Ok(m) => {
                    let m = m.find_all(&t.text);
                    let lo = edit::byte_at(&t.text, t.sel.0.min(t.sel.1));
                    let cur = m.iter().position(|r| r.0 == lo).map(|p| p + 1);
                    (m.len(), cur)
                }
                Err(e) => {
                    q_err = Some(e);
                    (0, None)
                }
            },
            _ => (0, None),
        };
        let mut next = false;
        let mut prev = false;
        let mut rep1 = false;
        let mut repall = false;
        let mut close = false;
        egui::Frame::none()
            .fill(th().panel_dark)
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
                    } else if let Some(e) = &q_err {
                        format!("Ongeldige regex: {e}")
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
                            .color(if count == 0 && !self.find.query.is_empty() { th().err } else { th().text_dim }),
                    );
                    if ui.small_button("↑").on_hover_text("Vorige (Shift+Enter)").clicked() {
                        prev = true;
                    }
                    if ui.small_button("↓").on_hover_text("Volgende (Enter)").clicked() {
                        next = true;
                    }
                    ui.toggle_value(&mut self.find.case, "Aa").on_hover_text("Hoofdlettergevoelig");
                    ui.toggle_value(&mut self.find.word, "W").on_hover_text("Hele woorden");
                    ui.toggle_value(&mut self.find.regex, ".*").on_hover_text("Reguliere expressie ($1 in de vervangtekst)");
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

    /// Tekent de editor voor tab `idx`. Geeft `true` als er in dit vak met de muis is
    /// gedrukt (zo wordt het andere vak bij *naast elkaar* actief). Niet op focus afgaan:
    /// na een klik in de tabbalk heeft de editor van het andere vak die nog even.
    fn editor_ui(&mut self, ui: &mut egui::Ui, idx: usize) -> bool {
        let rect = ui.available_rect_before_wrap();
        match self.tabs.get(idx).map(viewer::kind_of) {
            Some(viewer::Kind::Image) => self.image_ui(ui, idx),
            Some(viewer::Kind::Markdown | viewer::Kind::Svg) => self.preview_split_ui(ui, idx),
            _ => {
                if self.tabs[idx].lang == Lang::Sql {
                    let ctx = ui.ctx().clone();
                    self.sql_bar(ui, &ctx);
                }
                self.editor_pane(ui, idx)
            }
        }
        ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().map(|p| rect.contains(p)).unwrap_or(false))
    }

    fn editor_pane(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let font = FontId::monospace(self.persist.font_size);
        let row_h = ui.fonts(|f| f.row_height(&font));
        let cw = ui.fonts(|f| f.glyph_width(&font, '0'));
        let find_q: Option<edit::Query> = if self.find.open && !self.find.query.is_empty() {
            Some(self.find.q())
        } else {
            None
        };
        if idx >= self.tabs.len() {
            return;
        }
        // alleen het actieve vak krijgt focus, popups en aanvullen
        let is_active = idx == self.active;
        let focus_req = is_active && std::mem::take(&mut self.focus_editor);
        let font_key = self.persist.font_size.to_bits();
        let diags: Vec<lsp::Diag> = self.tab_diags(idx).into_iter().filter(|d| d.severity <= 3).collect();
        let typos: Vec<(usize, usize, usize)> = {
            let t = &self.tabs[idx];
            if self.persist.spell_check && t.typos.rev == t.rev {
                t.typos.list.iter().map(|x| (x.line, x.col, x.end_col)).collect()
            } else {
                Vec::new()
            }
        };
        let mut line_sev: HashMap<usize, u8> = HashMap::new();
        for d in &diags {
            let e = line_sev.entry(d.line).or_insert(9);
            *e = (*e).min(d.severity);
        }
        let gmarks: HashMap<usize, git::Mark> = self.tabs[idx]
            .gitmarks
            .as_ref()
            .map(|g| g.1.iter().copied().collect())
            .unwrap_or_default();
        let ctrl_down = ctx.input(|i| i.modifiers.command);
        // (regel, utf16-kolom, woordbegin, pointer, woord)
        let mut hovered: Option<(usize, usize, usize, Pos2, String)> = None;
        // Debugger: breakpoints en uitvoeringsregel in dit bestand (0-gebaseerd)
        let tab_key = self.tabs[idx].path.as_deref().map(git::path_key);
        let bp_lines: HashSet<usize> = match &tab_key {
            Some(k) => self
                .persist
                .breakpoints
                .iter()
                .filter(|(p, _)| git::path_key(p) == *k)
                .map(|(_, l)| l.saturating_sub(1))
                .collect(),
            None => HashSet::new(),
        };
        let bp_cond_lines: HashSet<usize> = match &tab_key {
            Some(k) => self
                .persist
                .bp_opts
                .iter()
                .filter(|(p, _, o)| git::path_key(p) == *k && !o.is_empty())
                .map(|(_, l, _)| l.saturating_sub(1))
                .collect(),
            None => HashSet::new(),
        };
        let mut gutter_rclick: Option<Pos2> = None;
        let mut edit_bp: Option<usize> = None;
        let bk_lines: HashSet<usize> = match &tab_key {
            Some(k) => self.persist.bookmarks.iter().filter(|(p, _)| git::path_key(p) == *k).map(|(_, l)| *l).collect(),
            None => HashSet::new(),
        };
        let exec_line: Option<(usize, bool)> = match (&self.dbg.state, &tab_key) {
            (debug::State::Break(p, l), Some(k)) => {
                let f = self.dbg.stack.get(self.dbg.frame).filter(|_| self.dbg.frame > 0);
                match f {
                    Some(fr) if git::path_key(&fr.file) == *k => Some((fr.line.saturating_sub(1), false)),
                    Some(_) => None,
                    None if git::path_key(p) == *k => Some((l.saturating_sub(1), true)),
                    None => None,
                }
            }
            _ => None,
        };
        let mut gutter_click: Option<Pos2> = None;
        let mut toggle_bp: Option<usize> = None;
        // Code folding
        self.update_folds(idx);
        let (fold_ranges, folded_starts) = {
            let t = &self.tabs[idx];
            (t.folds.as_ref().map(|f| f.1.clone()).unwrap_or_default(), t.folded.clone())
        };
        let hidden_lines = fold::hidden_lines(&fold_ranges, &folded_starts);
        let hidden_count: usize = hidden_lines.iter().map(|(a, b)| b + 1 - a).sum();
        // beginregel → ingeklapt?
        let fold_starts: HashMap<usize, bool> = fold_ranges.iter().map(|r| (r.0, folded_starts.contains(&r.0))).collect();
        let mut toggle_fold: Option<usize> = None;
        let sym_ranges: Vec<((usize, usize), (usize, usize))> = self
            .doc_hl
            .as_ref()
            .filter(|h| h.0 == self.tabs[idx].uid && h.1 == self.tabs[idx].rev)
            .map(|h| h.2.clone())
            .unwrap_or_default();
        // Git-annotaties (blame)
        let blame_data: Option<Arc<Vec<git::BlameLine>>> = if self.blame_on.contains(&self.tabs[idx].uid) {
            self.blame.get(&self.tabs[idx].uid).map(|b| b.1.clone())
        } else {
            None
        };
        let blame_w = if blame_data.is_some() { (cw * 26.0).round() + 8.0 } else { 0.0 };
        let mut blame_click: Option<String> = None;
        let mut gutter_hover: Option<Pos2> = None;
        // Merge-conflicten
        let conflicts: Vec<git::Conflict> = {
            let t = &self.tabs[idx].text;
            if t.len() < 3_000_000 && t.contains("<<<<<<<") {
                git::conflicts(t)
            } else {
                Vec::new()
            }
        };
        let conflict_status = self.tabs[idx]
            .path
            .as_deref()
            .map(|p| self.git.by_path.get(&git::path_key(p)) == Some(&git::Change::Conflict))
            .unwrap_or(false);
        let conflict_line = {
            let t = &self.tabs[idx];
            let cur = get_sel(&ctx, t.editor_id()).unwrap_or(t.sel).1;
            edit::line_col(&t.text, cur).0
        };
        let mut conflict_act: Option<ConflictAct> = None;
        // .http-bestand: verzoek onder de cursor
        let http_req = if is_active && is_http_file(self.tabs[idx].path.as_deref()) { http::request_at(&self.tabs[idx].text, conflict_line) } else { None };
        let mut run_http = false;
        // Rechtermuisknopmenu: gekozen onderdeel (tekstacties) en acties voor `pending`
        let mut ctx_pick: Option<CtxPick> = None;
        let mut ctx_actions: Vec<Action> = Vec::new();
        let ctx_keys = self.persist.keys.clone();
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
        let gutter_w = digits as f32 * cw + 52.0 + blame_w;
        let lang = if tab.text.len() > 3_000_000 { Lang::Plain } else { tab.lang };
        let read_only = tab.read_only;
        let ro_owned = if read_only { tab.text.clone() } else { String::new() };
        let extra = tab.extra.clone();
        let old_sel = get_sel(&ctx, id).unwrap_or(tab.sel);
        let mut mouse: Option<(Arc<egui::Galley>, Pos2, Rect)> = None;
        let mut ro_view: &str = ro_owned.as_str();
        let Tab { text, hl, scroll_line, sel, dirty, rev, .. } = tab;
        let font_l = font.clone();
        let hidden_l = hidden_lines.clone();
        let mut layouter = |ui: &egui::Ui, s: &str, _w: f32| {
            let key = hash_of(&(s, lang, &find_q, font_key, &hidden_l, th().id));
            let stale = hl.as_ref().map(|(k, _)| *k != key).unwrap_or(true);
            if stale {
                // bytebereiken uit de tekst die egui nu meegeeft (kan net bewerkt zijn)
                let hidden_b = fold::hidden_bytes(s, &hidden_l);
                *hl = Some((key, build_job(s, lang, find_q.as_ref(), &font_l, &hidden_b)));
            }
            let job = hl.as_ref().map(|x| x.1.clone()).unwrap_or_default();
            ui.fonts(|f| f.layout_job(job))
        };

        let margin_y = 4.0;
        let mut changed = false;
        let mut clicked = false;
        let mut caret: Option<Pos2> = None;
        let mut new_sel: Option<(usize, usize)> = None;

        if !conflicts.is_empty() || conflict_status {
            conflict_act = conflict_bar(ui, &conflicts, conflict_line);
        }
        if let Some(req) = &http_req {
            egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("▶ Uitvoeren").color(th().ok)).on_hover_text("Ctrl+Enter").clicked() {
                        run_http = true;
                    }
                    ui.label(RichText::new(&req.method).strong().color(th().keyword));
                    ui.add(egui::Label::new(RichText::new(&req.url).monospace().color(th().text_dim)).truncate());
                });
            });
        }
        egui::ScrollArea::both()
            .id_source(("editor_scroll", uid))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let visible_rows = (ui.available_height() / row_h).ceil() as usize;
                let rows = lines.saturating_sub(hidden_count).max(visible_rows.saturating_sub(1)).max(1);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let bg_idx = ui.painter().add(Shape::Noop);
                    let multi_idx = ui.painter().add(Shape::Noop);
                    let sym_idx = ui.painter().add(Shape::Noop);
                    let exec_idx = ui.painter().add(Shape::Noop);
                    let (_space, gresp) = ui.allocate_exact_size(
                        vec2(gutter_w, rows as f32 * row_h + 2.0 * margin_y),
                        Sense::click(),
                    );
                    if gresp.clicked() {
                        gutter_click = gresp.interact_pointer_pos();
                    }
                    gutter_hover = gresp.hover_pos();
                    if gresp.secondary_clicked() {
                        gutter_rclick = gresp.interact_pointer_pos();
                    }
                    if gresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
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
                    // Rechtsklik binnen de selectie: selectie behouden (egui klapt die anders in)
                    let (rpress, rpos) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.interact_pos()));
                    if let (true, Some(rp), true) = (rpress, rpos, out.response.hovered()) {
                        let at = out.galley.cursor_from_pos(rp - out.galley_pos).ccursor.index;
                        let (lo, hi) = (old_sel.0.min(old_sel.1), old_sel.0.max(old_sel.1));
                        if lo < hi && at >= lo && at <= hi {
                            set_sel(ui.ctx(), id, old_sel.0, old_sel.1);
                            new_sel = Some(old_sel);
                        }
                    }
                    let has_sel = new_sel.map(|s| s.0 != s.1).unwrap_or(false);
                    out.response.context_menu(|ui| {
                        editor_context_menu(ui, &ctx_keys, has_sel, read_only, &mut ctx_pick, &mut ctx_actions);
                    });
                    let galley = out.galley.clone();
                    let gpos = out.galley_pos;
                    let clip = ui.clip_rect();
                    cursors::paint_extra(ui, &galley, gpos, text, &extra, multi_idx);
                    mouse = Some((galley.clone(), gpos, out.response.rect));
                    let cur = new_sel.unwrap_or(*sel);
                    let (cur_line, cur_col) = edit::line_col(text, cur.1);

                    // huidige regel (achter de tekst)
                    if let Some(row) = galley.rows.get(cur_line) {
                        let y = gpos.y + row.rect.min.y;
                        let r = Rect::from_min_max(
                            pos2(clip.left(), y),
                            pos2(clip.right().max(gpos.x + row.rect.max.x), y + row.rect.height()),
                        );
                        ui.painter().set(bg_idx, Shape::rect_filled(r, 0.0, th().cur_line));
                    }
                    // andere voorkomens van het symbool onder de cursor
                    if !sym_ranges.is_empty() {
                        let mut shapes = Vec::new();
                        for &((l0, c0), (l1, c1)) in &sym_ranges {
                            let Some(row) = galley.rows.get(l0) else { continue };
                            if row.rect.height() < 1.0 {
                                continue; // ingeklapt
                            }
                            let x = |c: usize| row.glyphs.get(c).map(|g| g.pos.x).unwrap_or(row.rect.max.x);
                            let x0 = x(c0);
                            let x1 = if l1 == l0 { x(c1) } else { row.rect.max.x };
                            let y = gpos.y + row.rect.min.y;
                            let r = Rect::from_min_max(pos2(gpos.x + x0, y), pos2(gpos.x + x1.max(x0 + 2.0), y + row.rect.height()));
                            shapes.push(Shape::rect_filled(r, 2.0, th().sym_mark));
                        }
                        ui.painter().set(sym_idx, Shape::Vec(shapes));
                    }
                    // regel waar de debugger staat
                    if let Some((el, top)) = exec_line {
                        if let Some(row) = galley.rows.get(el) {
                            let y = gpos.y + row.rect.min.y;
                            let r = Rect::from_min_max(
                                pos2(clip.left(), y),
                                pos2(clip.right().max(gpos.x + row.rect.max.x), y + row.rect.height()),
                            );
                            let c = if top { th().exec_line } else { th().exec_line_other };
                            ui.painter().set(exec_idx, Shape::rect_filled(r, 0.0, c));
                        }
                    }
                    // klik in de kantlijn: rechts (bij de pijltjes) in-/uitklappen, anders breakpoint
                    if let Some(cp) = gutter_click {
                        let ry = cp.y - gpos.y;
                        let line = galley
                            .rows
                            .iter()
                            .position(|r| ry >= r.rect.min.y && ry < r.rect.max.y)
                            .or_else(|| (ry >= 0.0).then(|| galley.rows.len().saturating_sub(1)));
                        let fold_zone = cp.x >= clip.left() + gutter_w - 24.0;
                        match line {
                            Some(l) if cp.x < clip.left() + blame_w => {
                                blame_click = blame_data.as_ref().and_then(|b| b.get(l)).filter(|b| b.committed()).map(|b| b.hash.clone());
                            }
                            Some(l) if fold_zone && fold_starts.contains_key(&l) => toggle_fold = Some(l),
                            Some(_) if fold_zone => {}
                            other => toggle_bp = other,
                        }
                    }
                    // rechtsklik in de kantlijn: voorwaarde van het breakpoint op die regel
                    if let Some(cp) = gutter_rclick {
                        let ry = cp.y - gpos.y;
                        edit_bp = galley.rows.iter().position(|r| ry >= r.rect.min.y && ry < r.rect.max.y);
                    }
                    // "⋯" achter ingeklapte regels
                    for (&s, &is_folded) in &fold_starts {
                        if !is_folded || fold::is_hidden(&hidden_lines, s) {
                            continue;
                        }
                        let Some(row) = galley.rows.get(s) else { continue };
                        let y = gpos.y + row.rect.min.y;
                        if y > clip.bottom() || y + row.rect.height() < clip.top() {
                            continue;
                        }
                        let r = Rect::from_min_size(
                            pos2(gpos.x + row.rect.max.x + 6.0, y + 2.0),
                            vec2(cw * 3.0, (row.rect.height() - 4.0).max(4.0)),
                        );
                        ui.painter().rect_filled(r, 3.0, th().widget);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "⋯", font.clone(), th().text_dim);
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
                                    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0_f32, th().bracket));
                                }
                            }
                        }
                    }

                    // diagnostiek: golflijnen onder het bereik
                    let col_x = |row: &egui::epaint::text::Row, col16: usize| -> f32 {
                        let mut c = 0;
                        for g in &row.glyphs {
                            if c >= col16 {
                                return g.pos.x;
                            }
                            c += g.chr.len_utf16();
                        }
                        row.rect.max.x
                    };
                    for d in &diags {
                        let last = d.end_line.max(d.line).min(d.line + 300);
                        for l in d.line..=last {
                            let Some(row) = galley.rows.get(l) else { break };
                            let y = gpos.y + row.rect.max.y - 1.5;
                            if y < clip.top() - 4.0 || y > clip.bottom() + row_h {
                                continue;
                            }
                            let mut x0 = if l == d.line { col_x(row, d.col) } else { row.rect.min.x };
                            let mut x1 = if l == d.end_line { col_x(row, d.end_col) } else { row.rect.max.x };
                            if x1 - x0 < cw * 0.9 {
                                if x0 >= row.rect.max.x - 0.5 && x0 > row.rect.min.x {
                                    x0 = (x0 - cw).max(row.rect.min.x);
                                }
                                x1 = x0 + cw;
                            }
                            paint_squiggle(ui.painter(), gpos.x + x0, gpos.x + x1, y, sev_color(d.severity));
                        }
                    }
                    // typfouten (spelling)
                    for &(l, c0, c1) in &typos {
                        let Some(row) = galley.rows.get(l) else { continue };
                        let y = gpos.y + row.rect.max.y - 1.5;
                        if y < clip.top() - 4.0 || y > clip.bottom() + row_h || row.rect.height() < 0.5 {
                            continue;
                        }
                        paint_squiggle(ui.painter(), gpos.x + col_x(row, c0), gpos.x + col_x(row, c1), y, th().typo);
                    }

                    // muispositie → (regel, utf16-kolom) voor hover en Ctrl+klik
                    if let Some(p) = out.response.hover_pos() {
                        let rel = p - gpos;
                        if p.x > clip.left() + gutter_w {
                            if let Some((line, row)) = galley
                                .rows
                                .iter()
                                .enumerate()
                                .find(|(_, r)| rel.y >= r.rect.min.y && rel.y < r.rect.max.y)
                            {
                                if rel.x <= row.rect.max.x && !row.glyphs.is_empty() {
                                    let k = row.glyphs.iter().rposition(|g| g.pos.x <= rel.x).unwrap_or(0);
                                    let isw = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
                                    let mut ws = k;
                                    while ws > 0 && isw(row.glyphs[ws - 1].chr) && isw(row.glyphs[k].chr) {
                                        ws -= 1;
                                    }
                                    let mut we = k;
                                    while we < row.glyphs.len() && isw(row.glyphs[we].chr) {
                                        we += 1;
                                    }
                                    let col16: usize = row.glyphs[..k].iter().map(|g| g.chr.len_utf16()).sum();
                                    let word: String = row.glyphs[ws..we.max(ws)].iter().map(|g| g.chr).collect();
                                    hovered = Some((line, col16, ws, p, word));
                                    if ctrl_down && we > ws {
                                        let x0 = gpos.x + row.glyphs[ws].pos.x;
                                        let x1 = gpos.x + row.glyphs.get(we).map(|g| g.pos.x).unwrap_or(row.rect.max.x);
                                        let y = gpos.y + row.rect.max.y - 1.0;
                                        ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0_f32, th().accent));
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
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
                    painter.rect_filled(gutter, 0.0, th().gutter);
                    painter.line_segment(
                        [gutter.right_top(), gutter.right_bottom()],
                        Stroke::new(1.0_f32, th().separator),
                    );
                    let gfont = FontId::monospace((font.size - 1.0).max(8.0));
                    let bfont = FontId::monospace((font.size - 2.0).max(8.0));
                    // linkerrand van het deel na de annotaties
                    let gl = gutter.left() + blame_w;
                    if blame_w > 0.0 {
                        painter.line_segment([pos2(gl - 3.0, gutter.top()), pos2(gl - 3.0, gutter.bottom())], Stroke::new(1.0_f32, th().separator));
                    }
                    for (i, row) in galley.rows.iter().enumerate() {
                        let y = gpos.y + row.rect.min.y;
                        if y > clip.bottom() {
                            break;
                        }
                        if y + row.rect.height() < clip.top() {
                            continue;
                        }
                        // ingeklapte (verborgen) regels hebben hoogte 0
                        if row.rect.height() < 0.5 {
                            continue;
                        }
                        // in-/uitklappijltje
                        if let Some(&is_folded) = fold_starts.get(&i) {
                            let c = pos2(gutter.right() - 15.0, y + row.rect.height() / 2.0);
                            let col = if is_folded { th().accent } else { th().gutter_text };
                            let pts = if is_folded {
                                vec![pos2(c.x - 2.5, c.y - 4.0), pos2(c.x + 3.0, c.y), pos2(c.x - 2.5, c.y + 4.0)]
                            } else {
                                vec![pos2(c.x - 4.0, c.y - 2.5), pos2(c.x + 4.0, c.y - 2.5), pos2(c.x, c.y + 3.0)]
                            };
                            painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
                        }
                        let col = match line_sev.get(&i) {
                            Some(1) => th().err,
                            Some(2) => th().warn,
                            _ if i == cur_line => th().gutter_active,
                            _ => th().gutter_text,
                        };
                        let cy = y + row.rect.height() / 2.0;
                        if let Some(b) = blame_data.as_ref().and_then(|v| v.get(i)) {
                            // alleen tonen waar een andere commit begint
                            let same = i > 0 && blame_data.as_ref().and_then(|v| v.get(i - 1)).map(|p| p.hash == b.hash).unwrap_or(false);
                            if !same {
                                let (txt, c) = if b.committed() {
                                    let d = utc_time(b.time.max(0) as u64 * 1000);
                                    (format!("{} {} {}", &d[..10], b.short(), b.author), th().gutter_text)
                                } else {
                                    ("niet vastgelegd".to_string(), th().git_modified)
                                };
                                let clip_r = Rect::from_min_max(pos2(gutter.left(), y), pos2(gl - 6.0, y + row.rect.height()));
                                painter.with_clip_rect(clip_r).text(pos2(gutter.left() + 4.0, cy), Align2::LEFT_CENTER, txt, bfont.clone(), c);
                            }
                        }
                        if bp_lines.contains(&i) {
                            painter.circle_filled(pos2(gl + 10.0, cy), 5.5, th().breakpoint);
                            if bp_cond_lines.contains(&i) {
                                // voorwaardelijk breakpoint: ring
                                painter.circle_filled(pos2(gl + 10.0, cy), 2.2, th().gutter);
                            }
                        }
                        if bk_lines.contains(&i) {
                            let r = Rect::from_min_max(pos2(gl + 1.0, y + 1.0), pos2(gl + 4.0, y + row.rect.height() - 1.0));
                            painter.rect_filled(r, 1.0, th().accent2);
                        }
                        if let Some((el, top)) = exec_line {
                            if el == i {
                                let x = gl + 5.0;
                                let c = if top { th().exec_arrow } else { th().text_dim };
                                painter.add(Shape::convex_polygon(
                                    vec![pos2(x, cy - 5.0), pos2(x + 6.0, cy - 5.0), pos2(x + 11.0, cy), pos2(x + 6.0, cy + 5.0), pos2(x, cy + 5.0)],
                                    c,
                                    Stroke::new(1.0_f32, Color32::from_black_alpha(120)),
                                ));
                            }
                        }
                        match gmarks.get(&i) {
                            Some(git::Mark::Added) | Some(git::Mark::Modified) => {
                                let c = if gmarks.get(&i) == Some(&git::Mark::Added) { th().git_added } else { th().git_modified };
                                painter.rect_filled(
                                    Rect::from_min_size(pos2(gutter.right() - 5.0, y), vec2(3.0, row.rect.height())),
                                    0.0,
                                    c,
                                );
                            }
                            Some(git::Mark::DeletedAbove) => {
                                let x = gutter.right() - 6.0;
                                painter.add(Shape::convex_polygon(
                                    vec![pos2(x, y - 3.5), pos2(x + 5.0, y), pos2(x, y + 3.5)],
                                    th().git_deleted,
                                    Stroke::NONE,
                                ));
                            }
                            None => {}
                        }
                        if conflicts.iter().any(|c| i >= c.start && i <= c.end) {
                            painter.rect_filled(
                                Rect::from_min_size(pos2(gutter.right() - 5.0, y), vec2(3.0, row.rect.height())),
                                0.0,
                                th().git_conflict,
                            );
                        }
                        painter.text(
                            pos2(gutter.right() - 26.0, y + row.rect.height() / 2.0),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            gfont.clone(),
                            col,
                        );
                    }

                    // tooltip bij de annotaties
                    if let (Some(hp), Some(bd)) = (gutter_hover, blame_data.as_ref()) {
                        if hp.x < clip.left() + blame_w {
                            let ry = hp.y - gpos.y;
                            let l = galley.rows.iter().position(|r| ry >= r.rect.min.y && ry < r.rect.max.y);
                            if let Some(b) = l.and_then(|l| bd.get(l)) {
                                egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("blame_tip"), |ui| {
                                    if b.committed() {
                                        ui.label(RichText::new(&b.summary).strong());
                                        ui.label(format!("{} — {}", b.author, utc_time(b.time.max(0) as u64 * 1000)));
                                        ui.label(RichText::new(format!("{}  (klik om de commit te tonen)", b.short())).small().color(th().text_dim));
                                    } else {
                                        ui.label("Deze regel is nog niet vastgelegd.");
                                    }
                                });
                            }
                        }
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

        if run_http {
            self.run_http(&ctx);
        }
        if let Some((_, _, r)) = &mouse {
            self.editor_rect = *r;
        }
        if let Some(pick) = ctx_pick {
            match pick {
                CtxPick::Copy | CtxPick::Cut => {
                    let t = &mut self.tabs[idx];
                    let (a, b) = new_sel.unwrap_or(t.sel);
                    let (lo, hi) = (a.min(b), a.max(b));
                    if lo < hi {
                        let (b0, b1) = (edit::byte_at(&t.text, lo), edit::byte_at(&t.text, hi));
                        ctx.copy_text(t.text[b0..b1].to_string());
                        if pick == CtxPick::Cut && !t.read_only {
                            t.text.replace_range(b0..b1, "");
                            t.dirty = true;
                            t.rev += 1;
                            t.extra.clear();
                            t.sel = (lo, lo);
                            set_sel(&ctx, t.editor_id(), lo, lo);
                        }
                    }
                    self.focus_editor = true;
                }
                CtxPick::Paste => {
                    // het systeem antwoordt met Event::Paste, dat de editor (met focus) verwerkt
                    self.focus_editor = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                CtxPick::SelectAll => {
                    let t = &mut self.tabs[idx];
                    let n = t.text.chars().count();
                    t.extra.clear();
                    t.sel = (0, n);
                    set_sel(&ctx, t.editor_id(), 0, n);
                    self.focus_editor = true;
                }
            }
        }
        self.pending.extend(ctx_actions);
        if let (true, Some((g, gp, r))) = (is_active, &mouse) {
            self.multi_mouse(&ctx, idx, g, *gp, *r, cw, old_sel);
        }
        if let (Some(l), Some(p)) = (edit_bp, self.tabs[idx].path.clone()) {
            self.edit_breakpoint(&p, l + 1);
        }
        if let Some(h) = blame_click {
            self.git.log_file = None;
            self.open_git_view(&ctx, GitView::Log);
            self.git_show(&ctx, h);
        }
        match conflict_act {
            Some(ConflictAct::Goto(l)) => {
                let t = &mut self.tabs[idx];
                let ci = edit::char_of_line_col(&t.text, l, 0);
                t.pending_sel = Some((ci, ci));
                t.scroll_line = Some(l);
                self.focus_editor = true;
            }
            Some(ConflictAct::Pick(c, pick)) => {
                let t = &mut self.tabs[idx];
                let (r, new) = git::resolve(&t.text, &c, pick);
                t.text.replace_range(r.clone(), &new);
                t.dirty = true;
                t.rev += 1;
                let ci = edit::char_at(&t.text, r.start);
                t.sel = (ci, ci);
                t.pending_sel = Some((ci, ci));
                self.focus_editor = true;
            }
            Some(ConflictAct::Resolved) => {
                if self.save_tab(idx, false) {
                    let rel = match (&self.git.root, &self.tabs[idx].path) {
                        (Some(r), Some(p)) => git::rel_path(r, p),
                        _ => None,
                    };
                    if let Some(rel) = rel {
                        self.git_op(&ctx, "Conflict opgelost", vec![vec!["add".into(), "--".into(), rel]], None, false);
                    }
                }
            }
            None => {}
        }

        // Code folding: pijltje aangeklikt, of cursor in een verborgen blok → uitklappen
        {
            let t = &mut self.tabs[idx];
            if let Some(l) = toggle_fold {
                if let Some(i) = t.folded.iter().position(|s| *s == l) {
                    t.folded.remove(i);
                } else {
                    t.folded.push(l);
                    // cursor binnen het blok? naar de beginregel
                    let cl = edit::line_col(&t.text, t.sel.1).0;
                    if let Some(r) = fold_ranges.iter().find(|r| r.0 == l) {
                        if cl > r.0 && cl <= r.1 {
                            let ci = edit::char_of_line_col(&t.text, l, usize::MAX);
                            t.sel = (ci, ci);
                            set_sel(&ctx, id, ci, ci);
                        }
                    }
                }
            } else if !t.folded.is_empty() {
                let cl = edit::line_col(&t.text, t.sel.1).0;
                let before = t.folded.len();
                t.folded.retain(|s| match fold_ranges.iter().find(|r| r.0 == *s) {
                    Some(r) => !(cl > r.0 && cl <= r.1),
                    None => false,
                });
                if t.folded.len() != before {
                    // na het uitklappen de cursor in beeld houden
                    t.scroll_line = Some(cl);
                }
            }
        }

        // Klik in de kantlijn → breakpoint aan/uit
        if let (Some(l), Some(p)) = (toggle_bp, self.tabs[idx].path.clone()) {
            self.toggle_breakpoint(&p, l + 1);
        }

        if !is_active {
            return;
        }

        // Ctrl+klik → ga naar definitie
        if clicked && ctrl_down {
            if let Some(s) = new_sel {
                self.close_completion();
                self.goto_definition(s.1);
                return;
            }
        }

        // Hover: diagnostiek en documentatie onder de muis
        let now = ctx.input(|i| i.time);
        let pointer_busy = ctx.input(|i| i.pointer.any_down());
        if self.hover.quick && (changed || clicked) {
            self.hover = Hover { seq: self.hover.seq, ..Default::default() };
        }
        if !self.hover.quick {
            match &hovered {
                Some((line, col16, ws, _, word)) if !pointer_busy => {
                    let (line, col16, ws) = (*line, *col16, *ws);
                    let key = (uid, line, ws);
                    if self.hover.key != Some(key) {
                        self.hover = Hover {
                            key: Some(key),
                            pos16: (line, col16),
                            since: now,
                            seq: self.hover.seq,
                            ..Default::default()
                        };
                    }
                    let waited = now - self.hover.since;
                    if waited < 0.5 {
                        ctx.request_repaint_after(Duration::from_secs_f64(0.5 - waited + 0.01));
                    } else if !self.hover.sent {
                        self.hover.sent = true;
                        // Debugger gepauzeerd: waarde van de variabele ophalen
                        let var_like = if self.dbg.is_node() {
                            word.chars().next().map(|c| c.is_alphabetic() || c == '_' || c == '$').unwrap_or(false)
                        } else {
                            word.starts_with('$') && word.len() > 1
                        };
                        if self.dbg.paused() && var_like {
                            self.dbg.hover_eval(word);
                        }
                        if let Some(p) = self.tabs[idx].path.clone() {
                            if self.lsp.has_doc(&p) {
                                self.lsp_sync(Some(idx));
                                self.hover.seq += 1;
                                self.lsp.hover(&p, self.hover.pos16, uid, self.hover.seq);
                            }
                        }
                    }
                }
                _ => {
                    if self.hover.key.is_some() {
                        self.hover = Hover { seq: self.hover.seq, ..Default::default() };
                    }
                }
            }
        }
        let tip_pos = if self.hover.quick { caret.map(|c| c + vec2(0.0, 4.0)) } else { hovered.as_ref().map(|h| h.3 + vec2(14.0, 18.0)) };
        // waarde uit de debugger voor het woord onder de muis
        let dbg_val: Option<debug::Var> = match (&hovered, &self.dbg.hover) {
            (Some(h), Some((name, Some(v)))) if self.dbg.paused() && h.4 == *name => {
                let mut v = v.clone();
                if v.name.is_empty() {
                    v.name = name.clone();
                }
                Some(v)
            }
            _ => None,
        };
        if let (Some(tp), Some(key)) = (tip_pos, self.hover.key) {
            let ready = self.hover.quick || now - self.hover.since >= 0.5;
            if ready && key.0 == uid && self.completion.is_none() {
                let (hl, hc) = self.hover.pos16;
                let here: Vec<&lsp::Diag> = if self.hover.quick {
                    Vec::new()
                } else {
                    diags
                        .iter()
                        .filter(|d| {
                            let s = (d.line, d.col);
                            let e = (d.end_line, d.end_col.max(if d.end_line == d.line { d.col + 1 } else { 0 }));
                            s <= (hl, hc) && (hl, hc) < e || (d.line == hl && d.col == d.end_col && hc + 1 >= d.col && hc <= d.col + 1)
                        })
                        .collect()
                };
                let doc = self.hover.text.clone().filter(|t| !t.trim().is_empty());
                if !here.is_empty() || doc.is_some() || dbg_val.is_some() {
                    egui::Area::new(Id::new("suos_hover"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(tp)
                        .interactable(false)
                        .show(&ctx, |ui| {
                            egui::Frame::popup(ui.style())
                                .fill(th().popup)
                                .inner_margin(Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.set_max_width(560.0);
                                    if let Some(v) = &dbg_val {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(&v.name).monospace().color(th().variable));
                                            ui.label(RichText::new("=").monospace().color(th().text_dim));
                                            ui.label(RichText::new(v.summary()).monospace().color(value_color(v)));
                                        });
                                        for c in v.children.iter().take(20) {
                                            ui.horizontal(|ui| {
                                                ui.add_space(14.0);
                                                ui.label(RichText::new(&c.name).monospace().color(th().variable));
                                                ui.label(RichText::new("=").monospace().color(th().text_dim));
                                                ui.label(RichText::new(c.summary()).monospace().color(value_color(c)));
                                            });
                                        }
                                        if !here.is_empty() || doc.is_some() {
                                            ui.separator();
                                        }
                                    }
                                    hover_contents(ui, &here, doc.as_deref());
                                });
                        });
                } else if self.hover.quick && self.hover.text.is_some() {
                    self.set_status("Geen documentatie gevonden", false);
                    self.hover = Hover { seq: self.hover.seq, ..Default::default() };
                }
            }
        }

        // Aanvullen bijwerken
        if clicked {
            self.close_completion();
            self.sig = None;
            self.actions = None;
        }
        if changed && !read_only {
            if self.persist.auto_complete || self.completion.is_some() || self.comp_wanted.is_some() {
                self.refresh_completion(&ctx, false);
            }
            self.actions = None;
            self.param_info_after_edit();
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
                        .fill(th().popup)
                        .inner_margin(Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.set_min_width(300.0);
                            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (i, it) in items.iter().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width().max(300.0), 22.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    if i == sel_i {
                                        p.rect_filled(rect, 3.0, th().selection);
                                    } else if resp.hovered() {
                                        p.rect_filled(rect, 3.0, th().popup_hover);
                                    }
                                    if !it.badge.is_empty() {
                                        let bc = match it.badge {
                                            "f" => th().function,
                                            "v" | "p" => th().variable,
                                            "c" | "C" | "I" | "E" | "s" => th().typ,
                                            "k" => th().keyword,
                                            _ => th().text_dim,
                                        };
                                        p.text(
                                            pos2(rect.left() + 10.0, rect.center().y),
                                            Align2::CENTER_CENTER,
                                            it.badge,
                                            FontId::monospace(11.0),
                                            bc,
                                        );
                                    }
                                    let col = if it.label.starts_with('$') { th().variable } else { th().text };
                                    let lr = p.text(
                                        pos2(rect.left() + 22.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &it.label,
                                        FontId::monospace(13.0),
                                        col,
                                    );
                                    if !it.detail.is_empty() {
                                        let mut d: String = it.detail.chars().take(48).collect();
                                        if it.detail.chars().count() > 48 {
                                            d.push('…');
                                        }
                                        let dr = p.text(
                                            pos2(rect.right() - 8.0, rect.center().y),
                                            Align2::RIGHT_CENTER,
                                            d,
                                            FontId::proportional(11.5),
                                            th().text_dim,
                                        );
                                        let _ = (lr, dr);
                                    }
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

        // Parameterinfo boven de cursor
        let sig_now = self.sig.as_ref().filter(|s| s.0 == uid).map(|s| s.1.clone());
        if let (Some(sig), Some(pos)) = (sig_now, caret) {
            egui::Area::new(Id::new("suos_sig"))
                .order(egui::Order::Foreground)
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(pos2(pos.x - 4.0, pos.y - row_h - 2.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(th().popup)
                        .inner_margin(Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            ui.set_max_width(640.0);
                            let chars: Vec<char> = sig.label.chars().collect();
                            let n = chars.len();
                            let (a, b) = sig.active.map(|(a, b)| (a.min(n), b.min(n).max(a.min(n)))).unwrap_or((n, n));
                            let mut job = LayoutJob::default();
                            job.wrap.max_width = 640.0;
                            for (x, y, act) in [(0, a, false), (a, b, true), (b, n, false)] {
                                if y > x {
                                    let t: String = chars[x..y].iter().collect();
                                    job.append(
                                        &t,
                                        0.0,
                                        TextFormat {
                                            font_id: FontId::monospace(13.0),
                                            color: if act { th().accent } else { th().text },
                                            underline: if act { Stroke::new(1.0_f32, th().accent) } else { Stroke::NONE },
                                            ..Default::default()
                                        },
                                    );
                                }
                            }
                            ui.label(job);
                            if sig.count > 1 {
                                ui.label(RichText::new(format!("{}/{} varianten", sig.index + 1, sig.count)).small().color(th().text_dim));
                            }
                            if !sig.doc.is_empty() {
                                let mut d: String = sig.doc.chars().take(400).collect();
                                if sig.doc.chars().count() > 400 {
                                    d.push('…');
                                }
                                ui.label(RichText::new(d).small().color(th().text_dim));
                            }
                        });
                });
        }

        // Quick fixes en acties (Alt+Enter)
        let mut run_act: Option<usize> = None;
        let act_now = self.actions.as_ref().filter(|a| a.0 == uid).map(|a| (a.1.clone(), a.2));
        if let (Some((items, sel_i)), Some(pos)) = (act_now, caret) {
            egui::Area::new(Id::new("suos_actions"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos + vec2(-4.0, 2.0))
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(th().popup)
                        .inner_margin(Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.set_min_width(340.0);
                            ui.label(RichText::new("  Quick fixes en acties").small().color(th().text_dim));
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (i, a) in items.iter().enumerate() {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(vec2(ui.available_width().max(340.0), 22.0), Sense::click());
                                    let p = ui.painter();
                                    if i == sel_i {
                                        p.rect_filled(rect, 3.0, th().selection);
                                    } else if resp.hovered() {
                                        p.rect_filled(rect, 3.0, th().popup_hover);
                                    }
                                    let mark = if a.preferred { "★" } else if a.kind.starts_with("quickfix") { "•" } else { "›" };
                                    p.text(pos2(rect.left() + 10.0, rect.center().y), Align2::CENTER_CENTER, mark, FontId::proportional(12.0), th().accent);
                                    let col = if a.disabled.is_some() { th().text_dim } else { th().text };
                                    p.text(pos2(rect.left() + 22.0, rect.center().y), Align2::LEFT_CENTER, &a.title, FontId::proportional(13.0), col);
                                    if i == sel_i {
                                        resp.scroll_to_me(None);
                                    }
                                    let resp = match &a.disabled {
                                        Some(why) => resp.on_hover_text(why),
                                        None => resp,
                                    };
                                    if resp.clicked() {
                                        run_act = Some(i);
                                    }
                                }
                            });
                        });
                });
        }
        if let Some(i) = run_act {
            self.run_intention(i);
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
                        .fill(th().panel)
                        .inner_margin(Margin::same(14.0)),
                )
        };
        match &mut d {
            Dialog::NewEntry { dir, name, is_dir, focus } => {
                let title = if *is_dir { "Nieuwe map" } else { "Nieuw bestand" };
                win(title).show(ctx, |ui| {
                    ui.label(RichText::new(format!("In: {}", dir.display())).small().color(th().text_dim));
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
                        ui.label(RichText::new("De map en alle inhoud worden permanent verwijderd.").color(th().err));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Verwijderen").color(th().err)).clicked() {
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
            Dialog::ExternalChange { uid } => {
                let uid = *uid;
                match self.tabs.iter().position(|t| t.uid == uid) {
                    None => keep = false,
                    Some(idx) => {
                        let name = self.tabs[idx].title();
                        win("Bestand gewijzigd op schijf").show(ctx, |ui| {
                            ui.label(format!(
                                "‘{name}’ is buiten SuosStorm gewijzigd, maar heeft hier ook niet-opgeslagen wijzigingen."
                            ));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("Herladen van schijf").on_hover_text("Je wijzigingen gaan naar de lokale geschiedenis").clicked() {
                                    if let (Some(h), Some(p)) = (&self.history, &self.tabs[idx].path) {
                                        let _ = h.record(p, &self.tabs[idx].text);
                                    }
                                    self.reload_tab(idx);
                                    keep = false;
                                }
                                if ui.button("Mijn versie houden").on_hover_text("Opslaan overschrijft de versie op schijf").clicked() {
                                    keep = false;
                                }
                            });
                        });
                    }
                }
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
            Dialog::History { uid, list, sel, old, sides } => {
                match self.tabs.iter().position(|t| t.uid == *uid) {
                    None => keep = false,
                    Some(idx) => {
                        if old.as_ref().map(|o| o.0) != Some(*sel) {
                            *old = list.get(*sel).and_then(|e| std::fs::read_to_string(&e.1).ok()).map(|t| (*sel, t));
                        }
                        let name = self.tabs[idx].title();
                        let mut restore: Option<String> = None;
                        egui::Window::new(format!("Lokale geschiedenis: {name}"))
                            .collapsible(false)
                            .resizable(true)
                            .default_size([920.0, 560.0])
                            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
                            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
                            .show(ctx, |ui| {
                                if list.is_empty() {
                                    ui.label("Nog geen versies. Bij elk opslaan wordt een versie bewaard.");
                                    if ui.button("Sluiten").clicked() {
                                        keep = false;
                                    }
                                    return;
                                }
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(190.0);
                                        egui::ScrollArea::vertical().id_source("hist_list").max_height(470.0).show(ui, |ui| {
                                            for (i, (ms, _)) in list.iter().enumerate() {
                                                if ui.selectable_label(i == *sel, ago(*ms)).on_hover_text(utc_time(*ms)).clicked() {
                                                    *sel = i;
                                                }
                                            }
                                        });
                                    });
                                    ui.separator();
                                    ui.vertical(|ui| {
                                        let Some((_, old_text)) = old.as_ref() else {
                                            ui.label(RichText::new("Deze versie kan niet gelezen worden").color(th().err));
                                            return;
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if *sides { "Links deze versie, rechts de huidige tekst" } else { "− in deze versie, + in de huidige tekst" }).small().color(th().text_dim));
                                            ui.checkbox(sides, "Naast elkaar");
                                        });
                                        let cur = &self.tabs[idx].text;
                                        if *sides {
                                            let rows = srows(old_text, cur);
                                            let font = FontId::monospace((self.persist.font_size - 1.5).max(9.0));
                                            let mut j = None;
                                            side_by_side_ui(ui, &rows, &font, "hist_sides", 430.0, &mut j);
                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                if ui.button("Deze versie terugzetten").clicked() {
                                                    restore = Some(old_text.clone());
                                                    keep = false;
                                                }
                                                if ui.button("Sluiten").clicked() {
                                                    keep = false;
                                                }
                                            });
                                            return;
                                        }
                                        let d = history::diff_lines(old_text, cur);
                                        // alleen wijzigingen met 3 regels context
                                        let changed: Vec<usize> = d.iter().enumerate().filter(|(_, x)| x.0 != history::Line::Same).map(|(i, _)| i).collect();
                                        egui::ScrollArea::both().id_source("hist_diff").max_height(430.0).auto_shrink([false, false]).show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            if changed.is_empty() {
                                                ui.label(RichText::new("Gelijk aan de huidige tekst").color(th().text_dim));
                                            }
                                            let near = |i: usize| changed.iter().any(|&c| c.abs_diff(i) <= 3);
                                            let mut gap = false;
                                            for (i, (k, l)) in d.iter().enumerate() {
                                                if !near(i) {
                                                    if !gap {
                                                        ui.label(RichText::new("⋯").monospace().color(th().text_dim));
                                                        gap = true;
                                                    }
                                                    continue;
                                                }
                                                gap = false;
                                                let (pre, col) = match k {
                                                    history::Line::Same => ("  ", th().text_dim),
                                                    history::Line::Removed => ("− ", th().err),
                                                    history::Line::Added => ("+ ", th().git_added),
                                                };
                                                ui.label(RichText::new(format!("{pre}{l}")).monospace().color(col));
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if ui.button("Deze versie terugzetten").clicked() {
                                                restore = Some(old_text.clone());
                                                keep = false;
                                            }
                                            if ui.button("Sluiten").clicked() {
                                                keep = false;
                                            }
                                        });
                                    });
                                });
                            });
                        if let Some(text) = restore {
                            let t = &mut self.tabs[idx];
                            t.text = text;
                            t.dirty = true;
                            t.rev += 1;
                            let n = t.text.chars().count();
                            t.sel = (t.sel.0.min(n), t.sel.1.min(n));
                            t.pending_sel = Some(t.sel);
                            self.set_status("Versie teruggezet (nog niet opgeslagen)", false);
                        }
                    }
                }
            }
            Dialog::GotoLine { input, focus } => {
                let total = self.tabs.get(self.active).map(|t| edit::line_count(&t.text)).unwrap_or(1);
                win("Ga naar regel").show(ctx, |ui| {
                    ui.label(RichText::new(format!("Regel[:kolom] (1–{total})")).small().color(th().text_dim));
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
            Dialog::GitRollback { files } => {
                let mut confirm = false;
                win("Wijzigingen terugdraaien").show(ctx, |ui| {
                    ui.label(format!("{} bestand(en) terugzetten naar de laatste commit:", files.len()));
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for f in files.iter() {
                            ui.label(RichText::new(format!("{}  {}", f.change.letter(), f.path)).monospace().color(change_color(f.change)));
                        }
                    });
                    if files.iter().any(|f| f.change == git::Change::Untracked) {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Let op: niet-geversioneerde bestanden (?) worden verwijderd.").color(th().warn));
                    }
                    ui.label(RichText::new("Dit kan niet ongedaan worden gemaakt.").small().color(th().text_dim));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Terugdraaien").color(th().err)).clicked() {
                            confirm = true;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
                if confirm {
                    keep = false;
                    let repo = self.git.root.clone();
                    let mut restore = vec!["restore".to_string(), "--source=HEAD".into(), "--staged".into(), "--worktree".into(), "--".into()];
                    let mut unstage = vec!["rm".to_string(), "--cached".into(), "-q".into(), "--".into()];
                    let (mut nr, mut nu) = (0, 0);
                    for f in files.iter() {
                        match f.change {
                            git::Change::Untracked => {
                                if let Some(r) = &repo {
                                    let p = r.join(&f.path);
                                    if let Err(e) = std::fs::remove_file(&p) {
                                        self.set_status(format!("Verwijderen mislukt: {e}"), true);
                                    }
                                    if let Some(i) = self.tabs.iter().position(|t| t.path.as_deref() == Some(p.as_path())) {
                                        self.tabs[i].dirty = false;
                                        self.close_tab(i, true);
                                    }
                                }
                            }
                            git::Change::Added => {
                                unstage.push(f.path.clone());
                                nu += 1;
                            }
                            _ => {
                                restore.push(f.path.clone());
                                if let Some(o) = &f.orig {
                                    restore.push(o.clone());
                                }
                                nr += 1;
                            }
                        }
                    }
                    // Open tabs van deze bestanden niet als "gewijzigd" laten staan
                    if let Some(r) = &repo {
                        for f in files.iter() {
                            let p = r.join(&f.path);
                            for t in &mut self.tabs {
                                if t.path.as_deref().map(git::path_key) == Some(git::path_key(&p)) {
                                    t.dirty = false;
                                }
                            }
                        }
                    }
                    let mut cmds = Vec::new();
                    if nu > 0 {
                        cmds.push(unstage);
                    }
                    if nr > 0 {
                        cmds.push(restore);
                    }
                    if cmds.is_empty() {
                        self.tree_cache.clear();
                        self.git.refreshed = None;
                    } else {
                        self.git_op(ctx, "Terugdraaien", cmds, None, true);
                    }
                }
            }
            Dialog::GitConfirm { title, text, button, cmds } => {
                let mut go = false;
                win(title.as_str()).show(ctx, |ui| {
                    ui.label(text.as_str());
                    ui.label(RichText::new("Dit kan niet ongedaan worden gemaakt.").small().color(th().text_dim));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(button.as_str()).color(th().err)).clicked() {
                            go = true;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
                if go {
                    keep = false;
                    let (t, c) = (title.clone(), std::mem::take(cmds));
                    if self.save_all() {
                        self.git_op(ctx, &t, c, None, true);
                    }
                }
            }
            Dialog::EditBreakpoint { path, line, cond, hits, focus } => {
                let mut save = false;
                let mut remove = false;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                win("Breakpoint").show(ctx, |ui| {
                    ui.label(RichText::new(format!("{name}:{line}")).color(th().heading));
                    ui.add_space(4.0);
                    ui.label("Voorwaarde (leeg = altijd pauzeren)");
                    let r = ui.add(
                        egui::TextEdit::singleline(cond)
                            .hint_text("bijv. $i > 10  of  user.id === 3")
                            .font(egui::TextStyle::Monospace)
                            .desired_width(360.0),
                    );
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Pauzeren vanaf de");
                        ui.add(egui::TextEdit::singleline(hits).hint_text("1").desired_width(48.0));
                        ui.label("e keer");
                    });
                    ui.label(
                        RichText::new("Bij PHP telt Xdebug de keren; bij Node.js telt SuosStorm alleen de keren dat de voorwaarde waar is.")
                            .small()
                            .color(th().text_dim),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Opslaan").clicked() || enter {
                            save = true;
                        }
                        if ui.button("Breakpoint verwijderen").clicked() {
                            remove = true;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
                let hit_n: Option<u32> = if hits.trim().is_empty() { Some(0) } else { hits.trim().parse().ok() };
                if save {
                    match hit_n {
                        Some(h) => {
                            keep = false;
                            let (p, l, o) = (path.clone(), *line, debug::BpOpts { condition: cond.trim().to_string(), hits: h });
                            self.set_bp_opts(&p, l, o);
                        }
                        None => self.set_status("Vul bij het aantal een getal in", true),
                    }
                }
                if remove {
                    keep = false;
                    let (p, l) = (path.clone(), *line);
                    self.toggle_breakpoint(&p, l);
                }
            }
            Dialog::Breakpoints => {
                let mut goto: Option<(PathBuf, usize)> = None;
                let mut edit: Option<(PathBuf, usize)> = None;
                let mut remove: Option<(PathBuf, usize)> = None;
                let mut clear = false;
                let root = self.root.clone();
                win("Breakpoints").show(ctx, |ui| {
                    if self.persist.breakpoints.is_empty() {
                        ui.label(RichText::new("Geen breakpoints. Klik in de kantlijn of druk Ctrl+F8.").color(th().text_dim));
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui::Grid::new("bp_grid").striped(true).num_columns(3).show(ui, |ui| {
                            for (p, l) in &self.persist.breakpoints {
                                let shown = root
                                    .as_deref()
                                    .and_then(|r| p.strip_prefix(r).ok())
                                    .map(|x| x.display().to_string())
                                    .unwrap_or_else(|| p.display().to_string());
                                if ui.link(format!("{shown}:{l}")).clicked() {
                                    goto = Some((p.clone(), *l));
                                }
                                let k = git::path_key(p);
                                let o = self.persist.bp_opts.iter().find(|(q, m, _)| m == l && git::path_key(q) == k).map(|x| &x.2);
                                let mut d = String::new();
                                if let Some(o) = o {
                                    if !o.condition.is_empty() {
                                        d.push_str(&format!("als {}", o.condition));
                                    }
                                    if o.hits > 1 {
                                        if !d.is_empty() {
                                            d.push_str(", ");
                                        }
                                        d.push_str(&format!("vanaf keer {}", o.hits));
                                    }
                                }
                                ui.label(RichText::new(d).monospace().small().color(th().text_dim));
                                ui.horizontal(|ui| {
                                    if ui.small_button("Voorwaarde…").clicked() {
                                        edit = Some((p.clone(), *l));
                                    }
                                    if ui.small_button("✕").on_hover_text("Verwijderen").clicked() {
                                        remove = Some((p.clone(), *l));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if !self.persist.breakpoints.is_empty() && ui.button(RichText::new("Alles wissen").color(th().err)).clicked() {
                            clear = true;
                        }
                        if ui.button("Sluiten").clicked() {
                            keep = false;
                        }
                    });
                });
                if let Some((p, l)) = goto {
                    keep = false;
                    self.open_file(&p, Some((l.saturating_sub(1), 0)));
                }
                if let Some((p, l)) = remove {
                    self.toggle_breakpoint(&p, l);
                }
                if clear {
                    for (p, l) in std::mem::take(&mut self.persist.breakpoints) {
                        self.dbg.remove_breakpoint(&p, l);
                    }
                    self.persist.bp_opts.clear();
                }
                if let Some((p, l)) = edit {
                    self.edit_breakpoint(&p, l);
                }
            }
            Dialog::NewBranch { name, focus } => {
                let mut create = false;
                win("Nieuwe branch").show(ctx, |ui| {
                    ui.label(RichText::new(format!("Vanaf: {}", self.git.status.branch)).small().color(th().text_dim));
                    let r = ui.add(egui::TextEdit::singleline(name).hint_text("bijv. feature/login").desired_width(320.0));
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if (ui.button("Aanmaken en uitchecken").clicked() || enter) && !name.trim().is_empty() {
                            create = true;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
                if create {
                    keep = false;
                    let n = name.trim().replace(' ', "-");
                    self.git_op(ctx, "Nieuwe branch", vec![vec!["switch".into(), "-c".into(), n]], None, true);
                }
            }
            Dialog::RenameSymbol { old, name, ci, uid, focus } => {
                let mut go = false;
                let via_lsp = self
                    .tabs
                    .iter()
                    .find(|t| t.uid == *uid)
                    .and_then(|t| t.path.as_deref())
                    .map(|p| self.lsp.caps(p).2)
                    .unwrap_or(false);
                win("Hernoemen").show(ctx, |ui| {
                    ui.label(RichText::new(format!("'{old}' hernoemen naar:")).color(th().text));
                    let r = ui.add(egui::TextEdit::singleline(name).font(egui::TextStyle::Monospace).desired_width(320.0));
                    if std::mem::take(focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.label(
                        RichText::new(if via_lsp {
                            "Via de taalserver: alle verwijzingen in het project."
                        } else {
                            "Geen taalserver: alleen in dit bestand (buiten strings en commentaar)."
                        })
                        .small()
                        .color(th().text_dim),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Hernoemen").clicked() || enter {
                            go = true;
                        }
                        if ui.button("Annuleren").clicked() {
                            keep = false;
                        }
                    });
                });
                if go {
                    keep = false;
                    let (o, nn, c, u) = (old.clone(), name.clone(), *ci, *uid);
                    self.do_rename(&o, &nn, c, u);
                }
            }
            Dialog::Settings => {
                let mut pick_theme: Option<&'static str> = None;
                win("Instellingen").show(ctx, |ui| {
                    // ── thema's als kaarten met een kleine voorvertoning
                    ui.label(RichText::new("Thema").strong().color(th().heading));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        for t in theme::THEMES {
                            let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 96.0), Sense::click());
                            let p = ui.painter();
                            let sel = th().id == t.id;
                            p.rect_filled(rect, 10.0, t.editor_bg);
                            // voorvertoning: gekleurde "coderegels"
                            let lines: [(f32, Color32, f32); 4] = [
                                (0.0, t.keyword, 0.30),
                                (0.38, t.function, 0.35),
                                (0.0, t.string, 0.55),
                                (0.15, t.variable, 0.40),
                            ];
                            for (i, (x, col, w)) in lines.iter().enumerate() {
                                let y = rect.top() + 14.0 + i as f32 * 11.0;
                                let x0 = rect.left() + 12.0 + x * 100.0;
                                p.rect_filled(Rect::from_min_size(pos2(x0, y), vec2(w * 110.0, 5.0)), 2.5, *col);
                            }
                            let bar = Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 34.0), pos2(rect.right() - 10.0, rect.bottom() - 31.0));
                            deco::hgradient(p, bar, &t.grad);
                            p.text(pos2(rect.left() + 12.0, rect.bottom() - 16.0), Align2::LEFT_CENTER, t.name, FontId::proportional(13.5), t.heading);
                            let stroke = if sel {
                                Stroke::new(2.0_f32, t.accent)
                            } else if resp.hovered() {
                                Stroke::new(1.0_f32, alpha(t.accent, 160))
                            } else {
                                Stroke::new(1.0_f32, th().border)
                            };
                            p.rect_stroke(rect, 10.0, stroke);
                            if resp.on_hover_text(t.desc).clicked() {
                                pick_theme = Some(t.id);
                            }
                        }
                    });
                    ui.add_space(10.0);
                    egui::Grid::new("settings").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                        ui.label("Toetsen en templates");
                        ui.horizontal(|ui| {
                            if ui.button("Sneltoetsen aanpassen…").clicked() {
                                self.pending.push(Action::EditKeymap);
                            }
                            if ui.button("Live templates…").clicked() {
                                self.pending.push(Action::EditTemplates);
                            }
                        });
                        ui.end_row();
                        ui.label("Spelling");
                        self.spell_settings_ui(ui);
                        ui.end_row();
                        ui.label("Updates");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.persist.auto_update, "Elke dag automatisch controleren");
                            if ui.button("Nu controleren").clicked() {
                                self.pending.push(Action::CheckUpdates);
                            }
                        });
                        ui.end_row();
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
                        ui.label("");
                        ui.collapsing("Per taal (.editorconfig gaat voor)", |ui| {
                            egui::Grid::new("lang_indent").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                                for l in INDENT_LANGS {
                                    let key = l.name().to_string();
                                    let mut own = self.persist.lang_indent.contains_key(&key);
                                    if ui.checkbox(&mut own, l.name()).changed() {
                                        if own {
                                            self.persist.lang_indent.insert(key.clone(), (self.persist.indent, self.persist.use_tabs));
                                        } else {
                                            self.persist.lang_indent.remove(&key);
                                        }
                                    }
                                    if let Some((n, tabs)) = self.persist.lang_indent.get_mut(&key) {
                                        ui.checkbox(tabs, "Tabs");
                                        ui.add_enabled(!*tabs, egui::DragValue::new(n).clamp_range(1..=8).suffix(" spaties"));
                                    } else {
                                        ui.label("");
                                        ui.label("");
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                        ui.end_row();
                        ui.label("Automatisch aanvullen");
                        ui.checkbox(&mut self.persist.auto_complete, "Suggesties tonen tijdens typen");
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut self.persist.auto_close, "Haakjes en quotes automatisch sluiten");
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
                        ui.label("Terminal");
                        egui::ComboBox::from_id_source("shell")
                            .selected_text(terminal::shell_name(&self.persist.shell))
                            .show_ui(ui, |ui| {
                                for (k, n) in terminal::SHELLS {
                                    if ui.selectable_label(self.persist.shell == *k, *n).clicked() {
                                        self.persist.shell = k.to_string();
                                        if self.term.job.is_none() && self.term_tabs.len() == 1 {
                                            self.term.shell = k.to_string();
                                        }
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("Foutcontrole");
                        ui.checkbox(&mut self.persist.markup_check, "Ingebouwde XML/XHTML/HTML-controle");
                        ui.end_row();
                        ui.label("Opmaken");
                        ui.checkbox(&mut self.persist.format_on_save, "Code opmaken bij opslaan (via de taalserver)");
                        ui.end_row();
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Taalservers (LSP)").strong().color(th().heading));
                        ui.checkbox(&mut self.persist.lsp_enabled, "Gebruiken");
                        if ui.button("Herstarten").on_hover_text("Na installeren of een gewijzigde opdracht").clicked() {
                            self.pending.push(Action::RestartLsp);
                        }
                    });
                    ui.label(
                        RichText::new("Slimme aanvulling, foutcontrole, documentatie (hover / Ctrl+Q) en ga-naar-definitie (Ctrl+B). De meeste servers installeer je met npm (Node.js).")
                            .small()
                            .color(th().text_dim),
                    );
                    ui.add_space(4.0);
                    let mut install: Option<String> = None;
                    egui::Grid::new("lsp_grid").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                        for s in lsp::SERVERS {
                            let st = self.lsp.state(s.key);
                            let found = lsp::split_cmd(&self.lsp.command_for(s.key))
                                .first()
                                .and_then(|p| lsp::find_program(p))
                                .is_some();
                            let (dot, col, tip) = match &st {
                                lsp::State::Running => ("●", th().ok, "Actief".to_string()),
                                lsp::State::Starting => ("◌", th().warn, "Wordt gestart…".to_string()),
                                lsp::State::Failed(e) => ("✖", th().err, e.clone()),
                                lsp::State::Off if found => ("○", th().text, "Geïnstalleerd; start zodra je een bestand opent".to_string()),
                                lsp::State::Off => ("○", th().text_dim, "Niet gevonden in PATH".to_string()),
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(dot).color(col)).on_hover_text(&tip);
                                ui.label(s.name).on_hover_text(&tip);
                            });
                            let entry = self.persist.lsp_cmds.entry(s.key.to_string()).or_default();
                            ui.add(egui::TextEdit::singleline(entry).hint_text(s.cmd).desired_width(250.0));
                            if entry.trim().is_empty() {
                                self.persist.lsp_cmds.remove(s.key);
                            }
                            if !s.install.is_empty() && !found {
                                let tip = if s.hint.is_empty() { s.install.to_string() } else { format!("{}\n\n{}", s.install, s.hint) };
                                if ui.small_button("Installeren").on_hover_text(tip).clicked() {
                                    install = Some(s.install.to_string());
                                }
                            } else if !s.hint.is_empty() && !found {
                                ui.label(RichText::new("Hoe installeren?").small().color(th().text_dim)).on_hover_text(s.hint);
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new("Debugger (PHP / Xdebug en Node.js)").strong().color(th().heading));
                    egui::Grid::new("dbg_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                        ui.label("Poort");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.persist.debug_port).clamp_range(1024..=65535));
                            ui.label(RichText::new("Xdebug 3: 9003").small().color(th().text_dim));
                        });
                        ui.end_row();
                        ui.label("Verbindingen");
                        ui.checkbox(&mut self.persist.debug_remote, "Ook van buitenaf (Docker, VM) — luistert op 0.0.0.0");
                        ui.end_row();
                        ui.label("Node.js-poort");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.persist.debug_node_port).clamp_range(1024..=65535));
                            ui.label(RichText::new("voor 'Koppelen aan Node.js' (node --inspect: 9229)").small().color(th().text_dim));
                        });
                        ui.end_row();
                        ui.label("Starten");
                        ui.checkbox(&mut self.persist.debug_first_line, "Pauzeren op de eerste regel");
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Padkoppelingen (pad op de server → lokale map)").small().color(th().text_dim));
                    let mut remove: Option<usize> = None;
                    for (i, m) in self.persist.debug_maps.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut m.remote).hint_text("/var/www/html").desired_width(200.0));
                            ui.label("→");
                            ui.add(egui::TextEdit::singleline(&mut m.local).hint_text(r"C:\projecten\site").desired_width(240.0));
                            if ui.small_button("×").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        self.persist.debug_maps.remove(i);
                    }
                    if ui.small_button("+ Koppeling toevoegen").clicked() {
                        let local = self.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default();
                        self.persist.debug_maps.push(debug::PathMap { remote: "/var/www/html".into(), local });
                    }
                    if self.dbg.listening() && (self.dbg.port != self.persist.debug_port || self.dbg.allow_remote != self.persist.debug_remote) {
                        ui.label(RichText::new("Zet 'Luisteren' uit en weer aan om de nieuwe poort te gebruiken.").small().color(th().warn));
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Intelephense-licentie").small().color(th().text));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.persist.intelephense_key)
                                .password(true)
                                .hint_text("optioneel: Premium-sleutel")
                                .desired_width(220.0),
                        )
                        .on_hover_text("Met een Intelephense Premium-licentie werkt o.a. hernoemen (Shift+F6) in PHP over alle bestanden. Daarna 'Herstarten'.");
                    });
                    if let Some(cmd) = install {
                        self.persist.show_bottom = true;
                        self.bottom = Bottom::Terminal;
                        self.term_run(cmd, ctx);
                        self.term.lines.push(("Klik na afloop op 'Herstarten' bij Instellingen → Taalservers.".into(), TLine::Info));
                    }
                    ui.separator();
                    ui.label(RichText::new("Claude Code").strong().color(th().heading));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Programma").small().color(th().text));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.persist.claude_program)
                                .hint_text("leeg = claude zoeken in PATH")
                                .desired_width(260.0),
                        );
                        match claude::find_claude(&self.persist.claude_program) {
                            Some(p) => ui.label(RichText::new("✓").color(th().ok)).on_hover_text(p.display().to_string()),
                            None => ui.label(RichText::new("niet gevonden").small().color(th().warn)),
                        };
                    });
                    ui.label(
                        RichText::new("Log één keer in met `claude` in een terminal; het paneel (Ctrl+Shift+I) gebruikt die login.")
                            .small()
                            .color(th().text_dim),
                    );
                    ui.add_space(8.0);
                    if ui.button("Sluiten").clicked() {
                        keep = false;
                    }
                });
                if let Some(id) = pick_theme {
                    self.apply_theme(ctx, id);
                }
            }
            Dialog::Templates { sel } => {
                let mut sel_v = *sel;
                keep &= self.templates_ui(ctx, &mut sel_v);
                *sel = sel_v;
            }
            Dialog::Keymap { filter } => {
                let mut f = std::mem::take(filter);
                keep &= self.keymap_ui(ctx, &mut f);
                *filter = f;
            }
            Dialog::Shortcuts => {
                win("Sneltoetsen").show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        egui::Grid::new("sc").num_columns(2).striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                            for a in ALL_ACTIONS {
                                let sc = keymap::effective(&self.persist.keys, *a);
                                if sc.is_empty() {
                                    continue;
                                }
                                ui.label(a.label().trim_end_matches('…'));
                                ui.label(RichText::new(sc).monospace().color(th().accent));
                                ui.end_row();
                            }
                            for (l, s) in [
                                ("Inspringen / uitspringen", "Tab / Shift+Tab"),
                                ("Ongedaan maken / opnieuw", "Ctrl+Z / Ctrl+Shift+Z"),
                                ("Lettergrootte", "Ctrl+scrollwiel"),
                            ] {
                                ui.label(l);
                                ui.label(RichText::new(s).monospace().color(th().accent));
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
                    self.about_ui(ui, ctx);
                    ui.add_space(6.0);
                    ui.label(RichText::new("Een lichtgewicht, native code-IDE geschreven in Rust (egui), geïnspireerd op PhpStorm.").small().color(th().text_dim));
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

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Naam (identifier, ook `$var`) rond tekenindex `ci`: (begin, eind) als tekenindexen.
fn word_bounds(text: &str, ci: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().map(is_name_char).unwrap_or(false);
    let mut s = ci.min(chars.len());
    if !at(s) && s > 0 && at(s - 1) {
        s -= 1;
    }
    if !at(s) {
        return None;
    }
    while s > 0 && at(s - 1) && chars[s] != '$' {
        s -= 1;
    }
    let mut e = s + 1;
    while e < chars.len() && at(e) && chars[e] != '$' {
        e += 1;
    }
    Some((s, e))
}

/// Hernoemt alle losse voorkomens van `old` buiten strings en commentaar. Geeft het aantal terug.
fn local_rename(text: &mut String, lang: Lang, old: &str, new: &str) -> usize {
    if old.is_empty() {
        return 0;
    }
    let spans = highlight::highlight(text, lang);
    let in_code = |b: usize| -> bool {
        let i = spans.partition_point(|s| s.1 <= b);
        spans.get(i).map(|s| !matches!(s.2, Kind::Str | Kind::Comment)).unwrap_or(true)
    };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (b, _) in text.match_indices(old) {
        let before = text[..b].chars().next_back();
        let after = text[b + old.len()..].chars().next();
        let starts_ok = old.starts_with('$') || !before.map(is_name_char).unwrap_or(false);
        let ends_ok = !after.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false);
        if starts_ok && ends_ok && in_code(b) {
            let ci = text[..b].chars().count();
            edits.push((ci, ci + old.chars().count(), new.to_string()));
        }
    }
    let n = edits.len();
    edit::apply_edits(text, &edits, 0);
    n
}

/// Schrijft tekst (intern LF) terug met de oorspronkelijke regeleinden en BOM.
/// Lijst met zoekresultaten (pad:regel + tekst). Geeft het aangeklikte resultaat terug.
/// Balk boven de editor bij merge-conflicten in het bestand. `cl` = regel van de cursor.
fn conflict_bar(ui: &mut egui::Ui, conflicts: &[git::Conflict], cl: usize) -> Option<ConflictAct> {
    let mut act = None;
    egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
        ui.horizontal(|ui| {
            if conflicts.is_empty() {
                ui.label(RichText::new("✓ Geen conflictmarkeringen meer in dit bestand.").color(th().ok));
                if ui.button("Markeren als opgelost").on_hover_text("Opslaan en git add").clicked() {
                    act = Some(ConflictAct::Resolved);
                }
                return;
            }
            let n = conflicts.len();
            let i = conflicts.iter().position(|c| c.end >= cl).unwrap_or(n - 1);
            let c = conflicts[i];
            let inside = c.start <= cl && cl <= c.end;
            ui.label(RichText::new(format!("⚠ Conflict {} van {n}", i + 1)).color(th().git_conflict));
            if ui.small_button("◀").on_hover_text("Vorig conflict").clicked() {
                act = Some(ConflictAct::Goto(conflicts[(i + n - 1) % n].start));
            }
            if ui.small_button("▶").on_hover_text("Volgend conflict").clicked() {
                let j = if inside || c.start < cl { (i + 1) % n } else { i };
                act = Some(ConflictAct::Goto(conflicts[j].start));
            }
            ui.separator();
            if !inside {
                ui.label(RichText::new("Zet de cursor in een conflict om het op te lossen.").small().color(th().text_dim));
                return;
            }
            if ui.button("Eigen versie").on_hover_text("Het deel tussen <<<<<<< en ======= houden").clicked() {
                act = Some(ConflictAct::Pick(c, git::Pick::Ours));
            }
            if ui.button("Binnenkomende versie").on_hover_text("Het deel tussen ======= en >>>>>>> houden").clicked() {
                act = Some(ConflictAct::Pick(c, git::Pick::Theirs));
            }
            if ui.button("Beide").on_hover_text("Eerst de eigen, dan de binnenkomende versie").clicked() {
                act = Some(ConflictAct::Pick(c, git::Pick::Both));
            }
        });
    });
    act
}

fn is_http_file(p: Option<&Path>) -> bool {
    p.and_then(|p| p.extension()).map(|e| e.eq_ignore_ascii_case("http") || e.eq_ignore_ascii_case("rest")).unwrap_or(false)
}

/// Kleurt de uitvoer van `git diff` / `git show` (maximaal 5000 regels).
fn diff_job(d: &str, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut in_head = d.starts_with("commit ");
    for line in d.lines().take(5000) {
        if line.starts_with("diff ") {
            in_head = false;
        }
        let col = if in_head {
            if line.starts_with("commit ") { th().heading } else { th().text }
        } else if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") || line.starts_with("index ") {
            th().text_dim
        } else if line.starts_with('+') {
            th().git_added
        } else if line.starts_with('-') {
            th().git_untracked
        } else if line.starts_with("@@") {
            th().info
        } else {
            th().text
        };
        let bg = if in_head {
            Color32::TRANSPARENT
        } else if line.starts_with('+') && !line.starts_with("+++") {
            th().diff_add_bg
        } else if line.starts_with('-') && !line.starts_with("---") {
            th().diff_del_bg
        } else {
            Color32::TRANSPARENT
        };
        job.append(&format!("{line}\n"), 0.0, TextFormat { font_id: font.clone(), color: col, background: bg, ..Default::default() });
    }
    job
}

fn hits_list(ui: &mut egui::Ui, id: &str, hits: &[project::Hit], root: Option<&Path>) -> Option<(PathBuf, usize, usize)> {
    let mut open = None;
    let row_h = 20.0;
    egui::ScrollArea::vertical().id_source(id).auto_shrink([false, false]).show_rows(ui, row_h, hits.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for h in &hits[range] {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, 0.0, th().hover);
            }
            let rel = root.map(|r| project::rel(r, &h.path)).unwrap_or_else(|| h.path.display().to_string());
            let g = p.layout_no_wrap(format!("{rel}:{}", h.line + 1), FontId::proportional(12.5), th().accent);
            let w = g.size().x;
            p.galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, th().accent);
            p.text(pos2(rect.left() + 22.0 + w, rect.center().y), Align2::LEFT_CENTER, &h.text, FontId::monospace(12.5), th().text);
            if resp.clicked() {
                open = Some((h.path.clone(), h.line, h.col));
            }
        }
    });
    open
}

/// "5 min geleden" e.d. voor een tijdstip in ms sinds 1970.
fn ago(ms: u64) -> String {
    let s = history::now_ms().saturating_sub(ms) / 1000;
    match s {
        0..=59 => "zojuist".into(),
        60..=3599 => format!("{} min geleden", s / 60),
        3600..=86_399 => format!("{} uur geleden", s / 3600),
        _ => format!("{} dagen geleden", s / 86_400),
    }
}

/// Datum en tijd (UTC) voor een tijdstip in ms sinds 1970.
fn utc_time(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    // burgerlijke datum uit dagnummer (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{d:02}-{m:02}-{y} {:02}:{:02}:{:02} UTC", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

fn write_text(path: &Path, text: &str, crlf: bool, bom: bool, enc: Enc) -> std::io::Result<()> {
    let mut out = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    match enc {
        Enc::Utf8 => {
            if bom {
                out.insert(0, '\u{feff}');
            }
            std::fs::write(path, out)
        }
        Enc::Win1252 => match project::encode_1252(&out) {
            Ok(b) => std::fs::write(path, b),
            Err(c) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("‘{c}’ past niet in Windows-1252"))),
        },
    }
}

/// Witruimte aan regeleinden weg en precies één regeleinde aan het eind.
fn tidy_whitespace(text: &str) -> String {
    let mut out: String = text.split('\n').map(|l| l.trim_end_matches([' ', '\t'])).collect::<Vec<_>>().join("\n");
    let trimmed = out.trim_end_matches('\n').len();
    out.truncate(trimmed);
    if !out.is_empty() {
        out.push('\n');
    }
    out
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

impl SuosStorm {
    /// Eén frame: achtergrondwerk ophalen, toetsen, panelen en uitgestelde acties.
    fn frame(&mut self, ctx: &egui::Context) {
        self.poll();
        // Taalserver-instellingen volgen
        self.sync_lsp_enabled();
        if self.lsp.overrides != self.persist.lsp_cmds {
            self.lsp.overrides = self.persist.lsp_cmds.clone();
        }
        if self.lsp.intelephense_key != self.persist.intelephense_key {
            self.lsp.intelephense_key = self.persist.intelephense_key.clone();
        }
        // Wijzigingen van buitenaf: bij terugkeer naar het venster en elke 2 seconden
        let focused = ctx.input(|i| i.focused);
        if (focused && !self.window_focused) || self.disk_checked.elapsed() > Duration::from_secs(2) {
            self.disk_checked = Instant::now();
            self.check_disk_changes();
        }
        self.window_focused = focused;
        if !self.tabs.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        self.handle_lsp(ctx);
        self.update_doc_highlight(ctx);
        self.poll_git(ctx);
        self.poll_updates(ctx);
        self.update_typos(ctx);
        self.poll_db();
        self.poll_deploy(ctx);
        self.poll_claude(ctx);
        self.update_blame(ctx);
        self.handle_debug(ctx);
        if !self.tabs.is_empty() {
            let a = self.active.min(self.tabs.len() - 1);
            // ingebouwde controle voor alle tabs (alleen opnieuw als de tekst veranderde)
            for i in 0..self.tabs.len() {
                self.update_markup(i);
            }
            self.update_git_marks(ctx, a);
        }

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
        self.trust_ui(ctx);
        self.status_ui(ctx);
        self.bottom_ui(ctx);
        self.project_ui(ctx);
        self.claude_ui(ctx);
        self.structure_ui(ctx);
        self.central_ui(ctx);
        self.palette_ui(ctx);
        self.dialogs_ui(ctx);
        self.compare_ui(ctx);
        self.update_ui(ctx);
        self.db_windows_ui(ctx);
        self.deploy_windows_ui(ctx);
        self.browser_debug_ui(ctx);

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

        self.lsp_sync(None);
        if self.lsp_pending_sync() {
            ctx.request_repaint_after(Duration::from_millis(160));
        }

        // Rustig verversen zolang er een proces of indexering loopt
        if self.term.job.is_some()
            || self.index_rx.is_some()
            || self.fif.rx.is_some()
            || self.git.busy.is_some()
            || self.git.status_rx.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // Git-status af en toe vernieuwen, ook als er niets gebeurt
        if self.root.is_some() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }
}

impl eframe::App for SuosStorm {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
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
        self.claude_stop();
    }
}

/// Naam van de app; ook de map waarin eframe en de lokale geschiedenis gegevens bewaren.
const APP_NAME: &str = "SuosStorm";
/// Versie van deze build: SUOS_VERSION uit de pipeline, anders VERSION + "-dev".
pub const VERSION: &str = env!("SUOS_APP_VERSION");

fn main() -> eframe::Result<()> {
    if std::env::args().skip(1).any(|a| a == "--version" || a == "-v") {
        println!("SuosStorm {VERSION}");
        return Ok(());
    }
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
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(SuosStorm::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ingeklapte regels krijgen in egui een rijhoogte van 0; de rest blijft normaal.
    #[test]
    fn folded_rows_have_zero_height() {
        let text = "function a() {\n    b();\n    c();\n}\nnext();\n";
        let ranges = fold::ranges(text, Lang::JavaScript);
        assert_eq!(ranges, vec![(0, 2)]);
        let hidden = fold::hidden_lines(&ranges, &[0]);
        let bytes = fold::hidden_bytes(text, &hidden);
        let font = FontId::monospace(14.0);
        let job = build_job(text, Lang::JavaScript, None, &font, &bytes);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let galley = ctx.fonts(|f| f.layout_job(job));
        let h: Vec<f32> = galley.rows.iter().map(|r| r.rect.height()).collect();
        assert!(h[0] > 5.0 && h[3] > 5.0 && h[4] > 5.0, "{h:?}");
        assert!(h[1] < 0.5 && h[2] < 0.5, "{h:?}");
        // regel 4 ("}") staat direct onder regel 1
        assert!((galley.rows[3].rect.min.y - galley.rows[0].rect.max.y).abs() < 0.5);
    }

    #[test]
    fn rename_and_tidy() {
        let mut t = String::from("<?php\n$naam = 'naam';\necho $naam . $naamLang; // $naam\n");
        assert_eq!(local_rename(&mut t, Lang::Php, "$naam", "$titel"), 2);
        assert_eq!(t, "<?php\n$titel = 'naam';\necho $titel . $naamLang; // $naam\n");
        let mut t = String::from("let x = 1; let xy = x + 2;\n");
        assert_eq!(local_rename(&mut t, Lang::JavaScript, "x", "waarde"), 2);
        assert_eq!(t, "let waarde = 1; let xy = waarde + 2;\n");
        assert_eq!(word_bounds("echo $naam;", 7), Some((5, 10)));
        assert_eq!(word_bounds("a $b", 1), Some((0, 1)));
        assert_eq!(word_bounds("  ", 1), None);
        assert_eq!(tidy_whitespace("a  \nb\t\n\n\n"), "a\nb\n");
    }
    // ─────────── De hele app zonder venster ───────────

    /// Een SuosStorm op een egui-context zonder venster, met een eigen tijdelijke map.
    struct Harness {
        app: SuosStorm,
        ctx: egui::Context,
        dir: PathBuf,
        events: Vec<egui::Event>,
    }

    impl Harness {
        fn new(name: &str) -> Harness {
            let dir = std::env::temp_dir().join(format!("suos_ui_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let ctx = egui::Context::default();
            let persist = Persist { lsp_enabled: false, restore_session: false, ..Default::default() };
            let mut app = SuosStorm::build(&ctx, persist);
            app.headless = true;
            app.history = Some(history::History::new(dir.join("_geschiedenis")));
            let mut h = Harness { app, ctx, dir, events: Vec::new() };
            h.frames(2);
            h
        }

        /// Maakt een bestand in de tijdelijke map en opent het.
        fn open(&mut self, name: &str, text: &str) -> PathBuf {
            let p = self.dir.join(name);
            std::fs::write(&p, text).unwrap();
            self.app.open_file(&p, None);
            self.frames(2);
            p
        }

        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))),
                    events: std::mem::take(&mut self.events),
                    ..Default::default()
                };
                let app = &mut self.app;
                let _ = self.ctx.run(input, |ctx| app.frame(ctx));
            }
        }

        fn action(&mut self, a: Action) {
            let ctx = self.ctx.clone();
            self.app.run_action(&ctx, a);
            self.frames(1);
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            for pressed in [true, false] {
                self.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
            }
            self.frames(1);
        }

        fn click(&mut self, pos: Pos2) {
            self.events.push(egui::Event::PointerMoved(pos));
            self.frames(1);
            for pressed in [true, false] {
                self.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
                self.frames(1);
            }
            self.frames(1);
        }

        fn select(&mut self, a: usize, b: usize) {
            let t = &mut self.app.tabs[self.app.active];
            t.sel = (a, b);
            set_sel(&self.ctx, t.editor_id(), a, b);
        }

        fn text(&self) -> &str {
            &self.app.tabs[self.app.active].text
        }
    }

    /// Het onderpaneel moet in elk tabblad zijn versleepte hoogte houden.
    #[test]
    fn bottom_panel_keeps_dragged_height() {
        use Bottom::*;
        for view in [Terminal, Find, Problems, Git, Debug, Todo, Http, Tests, Database, Deploy] {
            let mut h = Harness::new(&format!("paneel_{view:?}"));
            h.app.persist.show_bottom = true;
            h.app.bottom = view;
            h.frames(3);
            let state = |h: &Harness| egui::containers::panel::PanelState::load(&h.ctx, Id::new("bottom")).unwrap().rect;
            let before = state(&h);
            let edge = pos2(before.center().x, before.top());
            let to = pos2(edge.x, edge.y - 200.0);
            h.events.push(egui::Event::PointerMoved(edge));
            h.frames(1);
            h.events.push(egui::Event::PointerButton { pos: edge, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
            h.frames(1);
            for i in 1..=10 {
                h.events.push(egui::Event::PointerMoved(edge + (to - edge) * (i as f32 / 10.0)));
                h.frames(1);
            }
            h.events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
            h.frames(2);
            let dragged = state(&h).height();
            assert!(dragged > before.height() + 150.0, "{view:?}: slepen had geen effect ({} → {dragged})", before.height());
            // De terminal hertekent steeds; de hoogte mag daarbij niet langzaam terugzakken.
            h.frames(30);
            let after = state(&h).height();
            assert!((after - dragged).abs() < 0.5, "{view:?}: hoogte zakt terug ({dragged} → {after})");
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn type_text(h: &mut Harness, s: &str) {
        h.events.push(egui::Event::Text(s.into()));
        h.frames(1);
    }

    /// Een afbeelding uit de projectboom opent in een tab met de viewer, zoals in PhpStorm.
    #[test]
    fn image_opens_in_viewer() {
        let mut h = Harness::new("afbeelding");
        let p = h.dir.join("logo.png");
        std::fs::write(&p, png(40, 20)).unwrap();
        h.app.open_file(&p, None);
        h.frames(3);
        assert_eq!(h.app.tabs.len(), 1);
        let info = h.app.tabs[0].image.as_ref().expect("geen afbeeldingstab").info();
        assert!(info.starts_with("40 × 20 · PNG"), "{info}");
        // Ctrl+= zoomt de afbeelding, niet de letters
        let font = h.app.persist.font_size;
        h.action(Action::ZoomIn);
        let z = h.app.tabs[0].image.as_ref().unwrap().zoom;
        assert!(!z.fit && z.scale > 1.0, "{z:?}");
        assert_eq!(h.app.persist.font_size, font);
        // opslaan laat het bestand met rust
        h.key(Key::S, Modifiers::COMMAND);
        assert_eq!(std::fs::read(&p).unwrap(), png(40, 20));
        // gewijzigd op schijf: opnieuw laden, zoom blijft
        std::fs::write(&p, png(10, 12)).unwrap();
        assert!(h.app.reload_tab(0));
        h.frames(2);
        let img = h.app.tabs[0].image.as_ref().unwrap();
        assert!(img.info().starts_with("10 × 12"));
        assert_eq!(img.zoom, z);
        // kapotte afbeelding: melding, geen tab
        let bad = h.dir.join("kapot.png");
        std::fs::write(&bad, b"geen png").unwrap();
        h.app.open_file(&bad, None);
        assert_eq!(h.app.tabs.len(), 1);
    }

    /// Markdown en SVG tonen een voorbeeld naast de editor; de knoppen wisselen de weergave.
    #[test]
    fn markdown_and_svg_preview() {
        let mut h = Harness::new("voorbeeld");
        h.open("LEESMIJ.md", "# Kop\n\nTekst met **vet** en [link](andere.md).\n\n- een\n- [x] twee\n\n```php\necho 1;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n![logo](logo.png)\n");
        std::fs::write(h.dir.join("logo.png"), png(8, 8)).unwrap();
        h.frames(2);
        assert_eq!(h.app.tabs[0].view, viewer::View::Both);
        assert_eq!(h.app.tabs[0].preview.md_blocks(), 6);
        h.app.tabs[0].view = viewer::View::Preview;
        h.frames(2);
        h.app.tabs[0].view = viewer::View::Editor;
        h.frames(2);
        h.open("icoon.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\"><circle cx=\"12\" cy=\"12\" r=\"10\" fill=\"red\"/></svg>");
        h.frames(2);
        assert!(h.app.tabs[1].preview.svg_ready(), "geen SVG-voorbeeld");
        // fout in de SVG: oude afbeelding blijft, met melding
        h.app.tabs[1].text = "<svg".into();
        h.app.tabs[1].rev += 1;
        std::thread::sleep(Duration::from_millis(200));
        h.frames(2);
        assert!(!h.app.tabs[1].preview.svg_ready());
    }

    /// Claude Code-paneel met een nep-`claude`: selectie meesturen, Enter verstuurt,
    /// het antwoord verschijnt en een door "Claude" gewijzigd bestand wordt herladen.
    /// Een onbekend project opent in beperkte modus: geen git, geen taalservers, geen Claude.
    #[test]
    fn untrusted_project_is_restricted() {
        let mut h = Harness::new("vertrouwen");
        let proj = h.dir.join("onbekend");
        std::fs::create_dir_all(&proj).unwrap();
        h.app.persist.lsp_enabled = true;
        let ctx = h.ctx.clone();
        h.app.open_project(proj.clone(), &ctx);
        h.frames(2);
        assert!(!h.app.project_trusted());
        assert!(!h.app.lsp.enabled, "taalservers horen uit te staan");
        assert!(h.app.git.status_rx.is_none() && !h.app.git.checked_root, "git hoort niet te draaien");
        h.app.claude_send(&ctx, "hallo".into(), claude::Mode::Plan);
        assert!(matches!(h.app.claude.chat.items.last(), Some(claude::Item::Error(e)) if e.contains("Beperkte modus")));
        assert!(!h.app.claude.running());

        h.app.persist.lsp_enabled = false;
        h.app.trust_project(&ctx);
        assert!(h.app.project_trusted());
        assert!(trust::is_trusted(&h.app.persist.trusted_projects, &proj.join("sub")));
        assert!(h.app.git.refreshed.is_some(), "na vertrouwen draait git");

        // eerder geopende projecten worden eenmalig overgenomen
        let persist = Persist { lsp_enabled: false, restore_session: false, recent_projects: vec![proj.clone()], ..Default::default() };
        let app = SuosStorm::build(&h.ctx, persist);
        assert!(app.persist.trust_migrated && trust::is_trusted(&app.persist.trusted_projects, &proj));
    }

    #[test]
    fn buddy_command() {
        let mut h = Harness::new("buddy");
        h.app.persist.show_claude = true;
        h.app.claude.focus = true;
        h.frames(2);
        let send = |h: &mut Harness, t: &str| {
            h.events.push(egui::Event::Text(t.into()));
            h.frames(1);
            h.key(Key::Enter, Modifiers::NONE);
            h.frames(1);
        };
        send(&mut h, "/buddy pet");
        assert!(matches!(h.app.claude.chat.items.last(), Some(claude::Item::Assistant { text, .. }) if text.contains("nog geen maatje")));
        send(&mut h, "/buddy");
        assert!(!h.app.claude.running(), "/buddy gaat niet naar Claude");
        assert!(matches!(h.app.claude.chat.items.last(), Some(claude::Item::Buddy)));
        for _ in 0..200 {
            if h.app.persist.buddy.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            h.frames(1);
        }
        let name = h.app.persist.buddy.clone().expect("maatje uitgekomen").name;
        assert!(!name.is_empty());
        // invoerveld en maatje naast elkaar, zonder dat het invoerveld wordt platgedrukt
        h.frames(2);
        let input = h.ctx.read_response(Id::new(claudeui::INPUT_ID)).expect("invoerveld").rect;
        let sprite = h.ctx.read_response(Id::new("buddy_sprite")).expect("maatje").rect;
        assert!(input.width() > 150.0, "invoerveld te smal: {input:?}");
        assert!(sprite.left() >= input.right() - 1.0, "maatje overlapt invoer: {input:?} {sprite:?}");
        assert!(h.app.buddy_system().is_some_and(|s| s.contains(&name)));
        send(&mut h, "/buddy off");
        assert!(h.app.persist.buddy_muted && h.app.buddy_system().is_none());
        send(&mut h, "/buddy on");
        assert!(!h.app.persist.buddy_muted);
        send(&mut h, "/buddy pet");
        h.frames(3);
        assert!(h.app.claude.input.is_empty());
    }

    #[test]
    fn claude_panel() {
        let mut h = Harness::new("claude");
        let file = h.open("a.txt", "oud\n");
        h.select(0, 3);
        h.action(Action::AskClaude);
        h.frames(2);
        assert!(h.app.persist.show_claude);
        let snip = h.app.claude.snippet.clone().expect("selectie als context");
        assert_eq!((snip.text.as_str(), snip.lines), ("oud", (1, 1)));
        assert!(h.ctx.memory(|m| m.has_focus(Id::new(claudeui::INPUT_ID))), "invoerveld moet focus hebben");

        // nep-claude: wijzigt a.txt en geeft vaste stream-json-uitvoer
        let path = file.display().to_string();
        let jsonl = [
            serde_json::json!({"type":"system","subtype":"init","session_id":"sessie-1","model":"nep-model"}),
            serde_json::json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Write","input":{"file_path": path,"content":"nieuw\n"}}]}}),
            serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}),
            serde_json::json!({"type":"assistant","message":{"content":[{"type":"text","text":"Bestand **bijgewerkt**."}]}}),
            serde_json::json!({"type":"result","subtype":"success","is_error":false,"result":"Bestand bijgewerkt.","session_id":"sessie-1","num_turns":2}),
        ]
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");
        let out = h.dir.join("uit.jsonl");
        std::fs::write(&out, jsonl).unwrap();
        let script = if cfg!(windows) {
            let s = h.dir.join("nepclaude.cmd");
            std::fs::write(&s, format!("@echo off\r\n>\"{}\" echo nieuw\r\ntype \"{}\"\r\n", file.display(), out.display())).unwrap();
            s
        } else {
            let s = h.dir.join("nepclaude");
            std::fs::write(&s, format!("#!/bin/sh\necho nieuw > '{}'\ncat '{}'\n", file.display(), out.display())).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            s
        };
        h.app.persist.claude_program = script.display().to_string();
        // mtime moet zichtbaar verschillen van die bij het openen
        std::thread::sleep(Duration::from_millis(50));

        h.events.push(egui::Event::Text("Maak er nieuw van".into()));
        h.frames(1);
        h.key(Key::Enter, Modifiers::NONE);
        assert!(h.app.claude.input.is_empty(), "Enter moet versturen, niet een regel toevoegen");
        assert!(h.app.claude.snippet.is_none());
        for _ in 0..200 {
            if !h.app.claude.running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
            h.frames(1);
        }
        assert!(!h.app.claude.running(), "nep-claude stopt niet");
        let items = &h.app.claude.chat.items;
        assert!(matches!(&items[0], claude::Item::User(t) if t.contains("Maak er nieuw van") && t.contains("a.txt:1–1")), "{items:?}");
        assert!(items.iter().any(|i| matches!(i, claude::Item::Assistant { text, done: true } if text == "Bestand **bijgewerkt**.")), "{items:?}");
        assert!(!items.iter().any(|i| matches!(i, claude::Item::Error(_))), "{items:?}");
        assert_eq!(h.app.claude.chat.session.as_deref(), Some("sessie-1"));
        assert_eq!(h.app.persist.claude_sessions.get("").map(String::as_str), Some("sessie-1"));
        assert_eq!(h.app.claude.chat.changed, vec![file.clone()]);
        h.frames(2);
        assert_eq!(h.app.tabs[0].text.trim_end(), "nieuw", "tab moet herladen zijn");

        // Ctrl+Shift+I met focus in het invoerveld verbergt het paneel
        h.app.claude.focus = true;
        h.frames(2);
        h.key(Key::I, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(!h.app.persist.show_claude);
    }

    /// Rechtsklik in de editor behoudt de selectie en opent het contextmenu.
    #[test]
    fn editor_context_menu_opens() {
        let mut h = Harness::new("contextmenu");
        h.open("a.txt", "alpha beta gamma\ndelta");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(6, 10);
        h.frames(2);
        // klik in "beta": kolom 8 op de eerste regel
        let font = FontId::monospace(h.app.persist.font_size);
        let cw = h.ctx.fonts(|f| f.glyph_width(&font, '0'));
        let rh = h.ctx.fonts(|f| f.row_height(&font));
        let r = h.app.editor_rect;
        let click = pos2(r.left() + 8.0 + 8.0 * cw, r.top() + 4.0 + rh * 0.5);
        h.events.push(egui::Event::PointerMoved(click));
        h.frames(1);
        for pressed in [true, false] {
            h.events.push(egui::Event::PointerButton { pos: click, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            h.frames(1);
        }
        h.frames(2);
        assert_eq!(h.app.tabs[0].sel, (6, 10), "selectie moet blijven");
        let fg = h.ctx.memory(|m| m.areas().visible_layer_ids()).into_iter().filter(|l| l.order == egui::Order::Foreground).count();
        assert!(fg > 0, "contextmenu niet geopend");
    }

    /// Alt+J selecteert het woord en de volgende voorkomens; typen gebeurt bij alle cursors.
    #[test]
    fn multiple_cursors() {
        let mut h = Harness::new("cursors");
        h.open("a.txt", "foo bar foo\nfoo");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(1, 1);
        h.frames(1);
        h.key(Key::J, Modifiers::ALT);
        assert_eq!(h.app.tabs[0].sel, (0, 3));
        h.key(Key::J, Modifiers::ALT);
        h.key(Key::J, Modifiers::ALT);
        assert_eq!(h.app.tabs[0].extra.len(), 2);
        type_text(&mut h, "x");
        assert_eq!(h.text(), "x bar x\nx");
        h.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(h.text(), " bar \n");
        type_text(&mut h, "ab");
        h.key(Key::ArrowLeft, Modifiers::NONE);
        type_text(&mut h, "-");
        assert_eq!(h.text(), "a-b bar a-b\na-b");
        // Esc: terug naar één cursor
        h.key(Key::Escape, Modifiers::NONE);
        assert!(h.app.tabs[0].extra.is_empty());
        // Ctrl+Alt+Shift+J: alle voorkomens
        h.app.tabs[0].text = "foo bar foo\nfoo".into();
        h.app.tabs[0].rev += 1;
        h.frames(1);
        h.select(0, 0);
        h.frames(1);
        h.key(Key::J, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
        assert_eq!(h.app.tabs[0].extra.len(), 2);
        // kopiëren en plakken: één regel per cursor
        h.events.push(egui::Event::Paste("1\n2\n3".into()));
        h.frames(1);
        assert_eq!(h.text(), "1 bar 2\n3");
    }

    /// Tab klapt live templates en Emmet uit en springt daarna langs de invulplekken.
    #[test]
    fn templates_and_emmet() {
        let mut h = Harness::new("templates");
        h.open("a.php", "<?php\nfore");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(10, 10);
        h.frames(1);
        h.key(Key::Tab, Modifiers::NONE);
        assert_eq!(h.text(), "<?php\nforeach ($array as $value) {\n    \n}");
        type_text(&mut h, "items");
        h.key(Key::Tab, Modifiers::NONE);
        type_text(&mut h, "item");
        h.key(Key::Tab, Modifiers::NONE);
        type_text(&mut h, "echo $item;");
        assert_eq!(h.text(), "<?php\nforeach ($items as $item) {\n    echo $item;\n}");
        assert!(h.app.tpl.is_none());
        // gewone Tab na een onbekend woord springt in
        h.open("b.php", "<?php\nxyz");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(9, 9);
        h.frames(1);
        h.key(Key::Tab, Modifiers::NONE);
        assert_eq!(h.text(), "<?php\nxyz    ");
        // Emmet in HTML
        h.open("c.html", "ul>li*2");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(7, 7);
        h.frames(1);
        h.key(Key::Tab, Modifiers::NONE);
        assert_eq!(h.text(), "<ul>\n    <li></li>\n    <li></li>\n</ul>");
        type_text(&mut h, "A");
        h.key(Key::Tab, Modifiers::NONE);
        type_text(&mut h, "B");
        assert_eq!(h.text(), "<ul>\n    <li>A</li>\n    <li>B</li>\n</ul>");
        // Emmet in CSS
        h.open("d.css", "a {\n  m10-auto\n}");
        h.app.focus_editor = true;
        h.frames(2);
        h.open("e.css", "a {\n  df\n}");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(8, 8);
        h.frames(1);
        h.key(Key::Tab, Modifiers::NONE);
        assert_eq!(h.text(), "a {\n  display: flex;\n}");
        // Ctrl+J toont de templates voor de taal
        h.open("f.js", "lo");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(2, 2);
        h.frames(1);
        h.key(Key::J, Modifiers::COMMAND);
        let c = h.app.completion.as_ref().expect("geen lijst");
        assert_eq!(c.items[0].label, "log");
        h.key(Key::Enter, Modifiers::NONE);
        assert_eq!(h.text(), "console.log();");
    }

    /// Een eigen sneltoets werkt, en de oude standaardtoets van die actie niet meer.
    #[test]
    fn custom_shortcuts() {
        let mut h = Harness::new("sneltoetsen");
        h.app.persist.keys.insert(keymap::name_of(Action::ToggleComment), "Alt+Shift+C".into());
        h.open("a.js", "x\n");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(0, 0);
        h.frames(1);
        h.key(Key::Slash, Modifiers::COMMAND);
        assert_eq!(h.text(), "x\n");
        h.key(Key::C, Modifiers::ALT | Modifiers::SHIFT);
        assert_eq!(h.text(), "// x\n");
        // vastleggen via het venster
        h.app.key_capture = Some(Action::ToggleComment);
        h.key(Key::K, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(h.app.persist.keys.get("ToggleComment").map(String::as_str), Some("Ctrl+Shift+K"));
        assert!(h.app.key_capture.is_none());
        assert_eq!(keymap::effective(&h.app.persist.keys, Action::ToggleComment), "Ctrl+Shift+K");
    }

    /// Elke actie staat één keer in de lijst, met een eigen naam en sneltoets.
    #[test]
    fn spelling_typos_and_fixes() {
        let mut h = Harness::new("spelling");
        h.app.speller = Some(spell::Speller::fake(&["fuot", "ander"]));
        h.open("a.js", "// dit is fuot en ander\nlet fuot = 1;\n");
        h.frames(2);
        let words: Vec<String> = h.app.tabs[0].typos.list.iter().map(|t| t.word.clone()).collect();
        // alleen in commentaar, niet in code
        assert_eq!(words, vec!["fuot".to_string(), "ander".to_string()]);
        // Alt+Enter op de typfout: suggestie vervangt het woord
        h.app.focus_editor = true;
        h.select(12, 12);
        h.frames(1);
        h.key(Key::Enter, Modifiers::ALT);
        let titles: Vec<String> = h.app.actions.as_ref().map(|a| a.1.iter().map(|x| x.title.clone()).collect()).unwrap_or_default();
        assert_eq!(titles.len(), 2, "{titles:?}");
        assert!(titles[0].contains("voorbeeld") && titles[1].contains("woordenboek"), "{titles:?}");
        h.app.run_intention(0);
        assert_eq!(h.text(), "// dit is voorbeeld en ander\nlet fuot = 1;\n");
        // na een pauze opnieuw nagekeken
        h.app.tabs[0].typos.rev = 0;
        h.frames(2);
        let words: Vec<String> = h.app.tabs[0].typos.list.iter().map(|t| t.word.clone()).collect();
        assert_eq!(words, vec!["ander".to_string()]);
        // toevoegen aan het woordenboek
        let c = h.text().find("ander").unwrap();
        h.select(c + 1, c + 1);
        h.frames(1);
        h.key(Key::Enter, Modifiers::ALT);
        let n = h.app.actions.as_ref().map(|a| a.1.len()).unwrap_or(0);
        h.app.run_intention(n - 1);
        assert_eq!(h.app.persist.spell_words, vec!["ander".to_string()]);
        assert!(h.app.tabs[0].typos.list.is_empty());
        h.app.tabs[0].typos.rev = 0;
        h.frames(2);
        assert!(h.app.tabs[0].typos.list.is_empty());
        // uitzetten: geen golflijnen en geen acties
        h.app.persist.spell_check = false;
        assert!(h.app.spell_actions(&h.ctx.clone()).is_empty());
    }

    /// Deployment naar een lokale map: automatisch bij opslaan, vanuit de boom en de scripts.
    #[test]
    fn deployment_local_target() {
        let mut h = Harness::new("deploy");
        let root = h.dir.clone();
        h.app.root = Some(root.clone());
        std::fs::create_dir_all(root.join("src")).unwrap();
        let dest = h.dir.join("..").join(format!("deploy_doel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::write(root.join("package.json"), r#"{"scripts": {"build": "vite build"}}"#).unwrap();
        let key = root.display().to_string();
        h.app.persist.deploy.insert(
            key,
            vec![deploy::Target { name: "lokaal".into(), protocol: deploy::Protocol::Local, remote_root: dest.display().to_string(), on_save: true, ..Default::default() }],
        );
        let wait = |h: &mut Harness| {
            for _ in 0..200 {
                h.frames(1);
                if h.app.deploy.jobs.is_empty() && h.app.deploy.saved.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // opslaan → automatisch uploaden
        h.open("src/a.php", "<?php echo 1;");
        h.app.tabs[0].dirty = true;
        h.app.run_action(&h.ctx.clone(), Action::Save);
        wait(&mut h);
        assert_eq!(std::fs::read_to_string(dest.join("src").join("a.php")).unwrap(), "<?php echo 1;");
        assert!(h.app.deploy.log.iter().any(|(l, e)| !e && l.starts_with("Geüpload")), "{:?}", h.app.deploy.log);
        // hele project vanuit de boom (package.json komt mee)
        h.app.apply_tree_act(&h.ctx.clone(), TreeAct::Upload("lokaal".into(), root.clone()));
        wait(&mut h);
        assert!(dest.join("package.json").exists());
        // downloaden zet het serverbestand terug
        std::fs::write(dest.join("src").join("a.php"), "<?php echo 2;").unwrap();
        h.app.apply_tree_act(&h.ctx.clone(), TreeAct::Download("lokaal".into(), root.join("src").join("a.php")));
        wait(&mut h);
        assert_eq!(h.app.tabs[0].text, "<?php echo 2;");
        // paneel met scripts tekent zonder fouten
        h.app.run_action(&h.ctx.clone(), Action::ToggleDeploy);
        h.app.deploy.view = deployui::View::Scripts;
        h.frames(2);
        assert_eq!(h.app.deploy.scripts.as_ref().map(|s| s.len()), Some(1));
        let _ = std::fs::remove_dir_all(&dest);
    }

    /// Databasevenster met een echte SQLite-database: verbinden, SQL uit een .sql-bestand
    /// (Ctrl+Enter), structuur en aanvullen.
    #[test]
    #[cfg(feature = "database")]
    fn database_window() {
        let mut h = Harness::new("database");
        let file = h.dir.join("winkel.sqlite");
        h.app.persist.db_conns.push(db::ConnCfg { name: "winkel".into(), file: file.display().to_string(), ..db::ConnCfg::new(db::Driver::Sqlite) });
        h.open("q.sql", "CREATE TABLE product (id INTEGER PRIMARY KEY, naam TEXT);\nINSERT INTO product (naam) VALUES ('appel'), ('peer');\nSELECT naam FROM product ORDER BY id;\n");
        h.app.focus_editor = true;
        h.frames(2);
        let wait = |h: &mut Harness| {
            for _ in 0..200 {
                h.frames(1);
                let busy = h.app.db.live.values().any(|l| matches!(l.state, dbui::LiveState::Connecting)) || h.app.db.live.get("winkel").map(|l| l.busy_or_queued()).unwrap_or(false);
                if !busy {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // alles selecteren en uitvoeren: drie opdrachten na elkaar
        let n = h.text().chars().count();
        h.select(0, n);
        h.frames(1);
        h.key(Key::Enter, Modifiers::COMMAND);
        wait(&mut h);
        assert!(h.app.persist.show_bottom && h.app.bottom == Bottom::Database);
        let r = h.app.db.result.clone().unwrap().unwrap();
        assert_eq!(r.columns, vec!["naam"]);
        assert_eq!(r.rows, vec![vec![Some("appel".to_string())], vec![Some("peer".to_string())]]);
        // de tabel staat in de boom (na CREATE opnieuw opgehaald)
        wait(&mut h);
        let tables: Vec<String> = match &h.app.db.live["winkel"].tables {
            Some(Ok(t)) => t.iter().map(|t| t.name.clone()).collect(),
            _ => Vec::new(),
        };
        assert_eq!(tables, vec!["product".to_string()]);
        // alleen de opdracht onder de cursor
        h.app.tabs[0].text = "SELECT count(*) AS n FROM product;\nSELECT 1;\n".into();
        h.app.tabs[0].rev += 1;
        h.frames(1);
        h.select(5, 5);
        h.frames(1);
        h.key(Key::Enter, Modifiers::COMMAND);
        wait(&mut h);
        let r = h.app.db.result.clone().unwrap().unwrap();
        assert_eq!(r.rows, vec![vec![Some("2".to_string())]]);
        // fout wordt getoond
        h.app.db_run(&h.ctx.clone(), "winkel", vec!["SELECT * FROM bestaat_niet".into()]);
        wait(&mut h);
        assert!(h.app.db.result.as_ref().unwrap().is_err());
        // aanvullen met tabelnamen
        h.app.tabs[0].text = "SELECT * FROM pro".into();
        h.app.tabs[0].rev += 1;
        h.frames(1);
        h.select(17, 17);
        h.frames(1);
        h.app.rebuild_completion(&h.ctx.clone(), true);
        let labels: Vec<String> = h.app.completion.as_ref().map(|c| c.items.iter().map(|i| i.label.clone()).collect()).unwrap_or_default();
        assert!(labels.contains(&"product".to_string()), "{labels:?}");
        // verbreken
        h.app.db_disconnect("winkel");
        assert!(matches!(h.app.db.live["winkel"].state, dbui::LiveState::Off));
    }

    #[test]
    fn actions_are_consistent() {
        let mut labels = HashSet::new();
        let mut keys: HashMap<&str, Action> = HashMap::new();
        for a in ALL_ACTIONS {
            assert!(!a.label().is_empty(), "{a:?} heeft geen naam");
            assert!(labels.insert(a.label()), "naam dubbel: {}", a.label());
            let k = a.shortcut();
            if !k.is_empty() {
                if let Some(b) = keys.insert(k, *a) {
                    // stoppen werkt voor uitvoeren en debuggen
                    let same = matches!((a, b), (Action::DebugStop, Action::StopRun) | (Action::StopRun, Action::DebugStop));
                    assert!(same, "sneltoets {k} dubbel: {a:?} en {b:?}");
                }
            }
        }
    }

    /// Typen in de editor via echte egui-invoer, en opslaan met behoud van CRLF en BOM.
    #[test]
    fn type_and_save_keeps_line_endings() {
        let mut h = Harness::new("opslaan");
        let p = h.open("a.php", "\u{feff}<?php\r\necho 1;\r\n");
        assert_eq!(h.text(), "<?php\necho 1;\n");
        h.app.focus_editor = true;
        h.frames(2);
        h.events.push(egui::Event::Text("x".into()));
        h.frames(2);
        assert!(h.app.tabs[0].dirty);
        assert!(h.text().contains('x'), "{:?}", h.text());
        h.key(Key::S, Modifiers::COMMAND);
        assert!(!h.app.tabs[0].dirty, "Ctrl+S slaat niet op");
        let bytes = std::fs::read(&p).unwrap();
        let s = String::from_utf8(bytes).unwrap();
        assert!(s.starts_with('\u{feff}'), "BOM weg");
        assert_eq!(s.matches("\r\n").count(), 2, "{s:?}");
        assert_eq!(s.matches('\n').count(), 2);
        // de opgeslagen versie staat in de lokale geschiedenis
        assert_eq!(h.app.history.as_ref().unwrap().list(&p).len(), 1);
    }

    /// Ctrl+Alt+V: variabele extraheren, daarna hernoemen (zonder taalserver binnen het bestand).
    #[test]
    fn extract_variable_then_rename() {
        let mut h = Harness::new("extraheren");
        h.open("a.php", "<?php\nfunction f($user) {\n    echo strtoupper($user->getNaam());\n}\n");
        let lo = h.text().find("$user->").unwrap();
        let lo = h.text()[..lo].chars().count();
        h.select(lo, lo + "$user->getNaam()".len());
        h.key(Key::V, Modifiers::COMMAND | Modifiers::ALT);
        assert_eq!(h.text(), "<?php\nfunction f($user) {\n    $naam = $user->getNaam();\n    echo strtoupper($naam);\n}\n");
        let Some(Dialog::RenameSymbol { old, ci, uid, .. }) = h.app.dialog.take() else {
            panic!("geen hernoemvenster");
        };
        assert_eq!(old, "$naam");
        h.app.do_rename(&old, "$titel", ci, uid);
        h.frames(1);
        assert_eq!(h.text(), "<?php\nfunction f($user) {\n    $titel = $user->getNaam();\n    echo strtoupper($titel);\n}\n");
        // zonder selectie: niets veranderd
        let before = h.text().to_string();
        h.select(3, 3);
        h.action(Action::ExtractVariable);
        assert_eq!(h.text(), before);
    }

    /// Editor naast elkaar: aanzetten, van vak wisselen via tabbalk en klik, uitzetten.
    #[test]
    fn split_editor() {
        let mut h = Harness::new("naast");
        h.open("a.txt", "aaa\n");
        h.open("b.txt", "bbb\n");
        let (ua, ub) = (h.app.tabs[0].uid, h.app.tabs[1].uid);
        assert_eq!(h.app.active, 1);
        h.action(Action::SplitEditor);
        assert_eq!(h.app.split, Some(ua), "het vorige bestand gaat naar het andere vak");
        assert!(h.app.split_right);
        h.frames(2);
        // b (actief) links, a rechts
        let [l, r] = h.app.split_rects;
        assert!(l.max.x <= r.min.x && l.width() > 100.0, "{l:?} {r:?}");
        // tab a in de tabbalk aanklikken: a wordt actief, b gaat naar het andere vak (links)
        h.app.active = 0;
        h.frames(1);
        assert_eq!((h.app.active, h.app.split, h.app.split_right), (0, Some(ub), false));
        // in het linkervak (b) klikken maakt dat vak weer actief
        let left = h.app.split_rects[0];
        assert!(left.width() > 100.0, "{left:?}");
        h.click(left.center());
        assert_eq!(h.app.tabs[h.app.active].uid, ub, "klik in het andere vak");
        assert_eq!(h.app.split, Some(ua));
        assert!(h.app.split_right, "de vakken blijven op hun plek");
        // tab sluiten die in het andere vak staat: weer één vak
        h.app.close_tab(0, true);
        h.frames(1);
        assert_eq!(h.app.split, None);
        h.action(Action::SplitEditor);
        assert_eq!(h.app.split, None, "met één bestand kan niet");
    }

    /// Sneltoetsen in de editor gaan via `handle_keys` naar `edit.rs`.
    #[test]
    fn editor_keys() {
        let mut h = Harness::new("toetsen");
        h.open("a.js", "een();\ntwee();\n");
        h.app.focus_editor = true;
        h.frames(2);
        h.select(0, 0);
        h.key(Key::D, Modifiers::COMMAND);
        assert_eq!(h.text(), "een();\neen();\ntwee();\n");
        // de cursor staat op de kopie; na Ctrl+/ gaat hij een regel omlaag (zoals PhpStorm)
        h.key(Key::Slash, Modifiers::COMMAND);
        assert_eq!(h.text(), "een();\n// een();\ntwee();\n");
        h.key(Key::Slash, Modifiers::COMMAND);
        assert_eq!(h.text(), "een();\n// een();\n// twee();\n");
        // regel 2 weer aan
        h.select(7, 7);
        h.key(Key::Slash, Modifiers::COMMAND);
        assert_eq!(h.text(), "een();\neen();\n// twee();\n");
        // regel 3 omhoog verplaatsen
        h.select(16, 16);
        h.key(Key::ArrowUp, Modifiers::ALT | Modifiers::SHIFT);
        assert_eq!(h.text(), "een();\n// twee();\neen();\n");
    }

    /// Ctrl+Shift+A, naam typen, Enter: de gekozen actie wordt uitgevoerd.
    #[test]
    fn palette_runs_action() {
        let mut h = Harness::new("palet");
        h.open("a.txt", "a\n");
        h.open("b.txt", "b\n");
        h.key(Key::A, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(h.app.palette.open);
        assert!(h.app.palette.query.starts_with('>'), "{:?}", h.app.palette.query);
        h.frames(1);
        h.events.push(egui::Event::Text("naast elkaar aan".into()));
        h.frames(2);
        assert!(!h.app.palette.items.is_empty(), "geen resultaten voor {:?}", h.app.palette.query);
        h.key(Key::Enter, Modifiers::NONE);
        h.frames(1);
        assert!(!h.app.palette.open);
        assert!(h.app.split.is_some(), "Editor naast elkaar is niet uitgevoerd");
    }

    /// Alle acties zonder processen of netwerk (dialogen van Windows zijn uit): geen paniek,
    /// ook niet met twee open tabs en daarna zonder tabs.
    #[test]
    fn actions_do_not_panic() {
        let mut h = Harness::new("acties");
        h.open("a.php", "<?php\nfunction f() {\n    return 1;\n}\n// TODO iets\n");
        h.open("b.js", "const a = [1, 2];\n");
        let skip = [
            Action::Quit, Action::RunFile, Action::PhpServer, Action::DebugFile, Action::DebugAttachNode, Action::DebugBrowser, Action::DebugListen,
            Action::RunTests, Action::GitInit, Action::GitPush, Action::GitPull,
        ];
        // waakhond: blijft een actie hangen (bijv. op een venster), dan stopt de test met de naam
        // in plaats van de CI eindeloos te laten wachten
        let now: std::sync::Arc<std::sync::Mutex<(String, Instant)>> =
            std::sync::Arc::new(std::sync::Mutex::new((String::new(), Instant::now())));
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let (now, done) = (now.clone(), done.clone());
            std::thread::spawn(move || {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                    let (name, since) = now.lock().unwrap().clone();
                    if since.elapsed() > Duration::from_secs(30) {
                        use std::io::Write;
                        let _ = writeln!(std::io::stderr(), "actions_do_not_panic: {name} blijft hangen (>30 s)");
                        std::process::exit(101);
                    }
                }
            });
        }
        for round in 0..2 {
            for &a in ALL_ACTIONS {
                if skip.contains(&a) {
                    continue;
                }
                *now.lock().unwrap() = (format!("{a:?} (ronde {round})"), Instant::now());
                h.action(a);
                h.frames(1);
                h.app.dialog = None;
                h.app.palette.open = false;
                h.app.find.open = false;
            }
            if round == 0 {
                for i in (0..h.app.tabs.len()).rev() {
                    h.app.close_tab(i, true);
                }
                h.frames(1);
            }
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
