//! `/buddy`: een klein ASCII-maatje naast de invoer van het Claude-paneel, nagebouwd naar
//! de companion van Claude Code (1 april 2026). Geen egui; de UI zit in `buddyui.rs`.
//!
//! Het uiterlijk ("botten": soort, zeldzaamheid, ogen, hoed, glans, stats) wordt elke keer
//! opnieuw en deterministisch afgeleid uit je Claude-account-id, net als in Claude Code:
//! `hash(id + "friend-2026-401")` → mulberry32 → dezelfde volgorde van trekkingen. De native
//! `claude.exe` draait op Bun en hasht met wyhash (`Bun.hash`); de npm-versie op Node valt
//! terug op FNV-1a. Alleen de "ziel" (naam, persoonlijkheid) wordt bewaard; die wordt bij het
//! uitkomen door een model bedacht.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const SALT: &str = "friend-2026-401";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

pub const RARITIES: [Rarity; 5] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Epic, Rarity::Legendary];

impl Rarity {
    pub fn weight(self) -> u32 {
        match self {
            Rarity::Common => 60,
            Rarity::Uncommon => 25,
            Rarity::Rare => 10,
            Rarity::Epic => 4,
            Rarity::Legendary => 1,
        }
    }

    pub fn stars(self) -> &'static str {
        match self {
            Rarity::Common => "★",
            Rarity::Uncommon => "★★",
            Rarity::Rare => "★★★",
            Rarity::Epic => "★★★★",
            Rarity::Legendary => "★★★★★",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
            Rarity::Legendary => "legendary",
        }
    }

    /// ondergrens van de stats
    fn floor(self) -> u32 {
        match self {
            Rarity::Common => 5,
            Rarity::Uncommon => 15,
            Rarity::Rare => 25,
            Rarity::Epic => 35,
            Rarity::Legendary => 50,
        }
    }
}

/// Soorten, in de volgorde van Claude Code (de index telt mee voor de trekking).
pub const SPECIES: [&str; 18] = [
    "duck", "goose", "blob", "cat", "dragon", "octopus", "owl", "penguin", "turtle", "snail", "ghost", "axolotl", "capybara", "cactus",
    "robot", "rabbit", "mushroom", "chonk",
];

pub const EYES: [&str; 6] = ["·", "✦", "×", "◉", "@", "°"];

pub const HATS: [&str; 8] = ["none", "crown", "tophat", "propeller", "halo", "wizard", "beanie", "tinyduck"];

pub const STATS: [&str; 5] = ["DEBUGGING", "PATIENCE", "CHAOS", "WISDOM", "SNARK"];

/// Het afgeleide uiterlijk.
#[derive(Clone, Debug, PartialEq)]
pub struct Bones {
    pub rarity: Rarity,
    pub species: &'static str,
    pub eye: &'static str,
    pub hat: &'static str,
    pub shiny: bool,
    /// in de volgorde van `STATS`
    pub stats: [u32; 5],
    /// zaadje voor de inspiratie bij het bedenken van de ziel
    pub inspiration: u32,
}

/// Wat bewaard wordt (zoals `companion` in `~/.claude.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Soul {
    pub name: String,
    pub personality: String,
    /// Unix-milliseconden
    #[serde(rename = "hatchedAt")]
    pub hatched_at: u64,
}

// ───────────────────────────── Hash en PRNG ─────────────────────────────

/// FNV-1a over UTF-16-code-eenheden (zoals `charCodeAt` in JavaScript).
pub fn fnv1a(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for c in s.encode_utf16() {
        h ^= c as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

const SECRET: [u64; 4] = [0xa0761d6478bd642f, 0xe7037ed1a0b428db, 0x8ebc6af09c88c6e3, 0x589965cc75374cc3];

fn mum(a: u64, b: u64) -> (u64, u64) {
    let r = (a as u128) * (b as u128);
    (r as u64, (r >> 64) as u64)
}

fn mix(a: u64, b: u64) -> u64 {
    let (lo, hi) = mum(a, b);
    lo ^ hi
}

fn r8(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn r4(b: &[u8], i: usize) -> u64 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as u64
}

/// wyhash (final v4), zoals Zig's `std.hash.Wyhash` en dus `Bun.hash`.
pub fn wyhash(seed: u64, input: &[u8]) -> u64 {
    let n = input.len();
    let mut s0 = seed ^ mix(seed ^ SECRET[0], SECRET[1]);
    let (mut a, mut b);
    if n <= 16 {
        if n >= 4 {
            let end = n - 4;
            let quarter = (n >> 3) << 2;
            a = (r4(input, 0) << 32) | r4(input, quarter);
            b = (r4(input, end) << 32) | r4(input, end - quarter);
        } else if n > 0 {
            a = ((input[0] as u64) << 16) | ((input[n >> 1] as u64) << 8) | input[n - 1] as u64;
            b = 0;
        } else {
            a = 0;
            b = 0;
        }
    } else {
        let mut i = 0;
        if n >= 48 {
            let (mut s1, mut s2) = (s0, s0);
            while i + 48 < n {
                s0 = mix(r8(input, i) ^ SECRET[1], r8(input, i + 8) ^ s0);
                s1 = mix(r8(input, i + 16) ^ SECRET[2], r8(input, i + 24) ^ s1);
                s2 = mix(r8(input, i + 32) ^ SECRET[3], r8(input, i + 40) ^ s2);
                i += 48;
            }
            s0 ^= s1 ^ s2;
        }
        let rest = &input[i..];
        let mut j = 0;
        while j + 16 < rest.len() {
            s0 = mix(r8(rest, j) ^ SECRET[1], r8(rest, j + 8) ^ s0);
            j += 16;
        }
        a = r8(input, n - 16);
        b = r8(input, n - 8);
    }
    a ^= SECRET[1];
    b ^= s0;
    let (a, b) = mum(a, b);
    mix(a ^ SECRET[0] ^ n as u64, b ^ SECRET[1])
}

/// Welke hash de draaiende Claude Code gebruikt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    /// native build (`claude.exe` / binary): `Bun.hash`
    Bun,
    /// npm-pakket op Node: FNV-1a
    Node,
}

impl Runtime {
    /// npm zet een `claude.cmd`/script neer dat `cli.js` start; de installer een echt programma.
    pub fn of(program: Option<&Path>) -> Runtime {
        let Some(p) = program else { return Runtime::Bun };
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "cmd" | "bat" | "ps1" | "js") {
            return Runtime::Node;
        }
        let s = p.to_string_lossy().replace('\\', "/").to_lowercase();
        if s.contains("node_modules") || s.contains("/npm/") {
            return Runtime::Node;
        }
        Runtime::Bun
    }
}

pub fn hash_string(s: &str, rt: Runtime) -> u32 {
    match rt {
        Runtime::Bun => wyhash(0, s.as_bytes()) as u32,
        Runtime::Node => fnv1a(s),
    }
}

/// mulberry32, de PRNG van Claude Code.
pub struct Mulberry(u32);

impl Mulberry {
    pub fn new(seed: u32) -> Self {
        Mulberry(seed)
    }

    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64).floor() as usize).min(n - 1)
    }

    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())]
    }
}

fn roll_rarity(r: &mut Mulberry) -> Rarity {
    let total: u32 = RARITIES.iter().map(|x| x.weight()).sum();
    let mut roll = r.next() * total as f64;
    for x in RARITIES {
        roll -= x.weight() as f64;
        if roll < 0.0 {
            return x;
        }
    }
    Rarity::Common
}

fn roll_stats(r: &mut Mulberry, rarity: Rarity) -> [u32; 5] {
    let floor = rarity.floor();
    let peak = r.below(STATS.len());
    let mut dump = r.below(STATS.len());
    while dump == peak {
        dump = r.below(STATS.len());
    }
    let mut out = [0; 5];
    for (i, v) in out.iter_mut().enumerate() {
        *v = if i == peak {
            (floor + 50 + (r.next() * 30.0).floor() as u32).min(100)
        } else if i == dump {
            (floor as i64 - 10 + (r.next() * 15.0).floor() as i64).max(1) as u32
        } else {
            floor + (r.next() * 40.0).floor() as u32
        };
    }
    out
}

/// Het uiterlijk voor een account-id.
pub fn roll(user_id: &str, rt: Runtime) -> Bones {
    let mut r = Mulberry::new(hash_string(&format!("{user_id}{SALT}"), rt));
    let rarity = roll_rarity(&mut r);
    let species = r.pick(&SPECIES);
    let eye = r.pick(&EYES);
    let hat = if rarity == Rarity::Common { "none" } else { r.pick(&HATS) };
    let shiny = r.next() < 0.01;
    let stats = roll_stats(&mut r, rarity);
    let inspiration = (r.next() * 1e9).floor() as u32;
    Bones { rarity, species, eye, hat, shiny, stats, inspiration }
}

// ───────────────────────────── Claude Code-config ─────────────────────────────

/// Pad van `~/.claude.json` (of `$CLAUDE_CONFIG_DIR/.claude.json`).
pub fn config_path() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        let p = PathBuf::from(d).join(".claude.json");
        if p.is_file() {
            return Some(p);
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude.json"))
}

/// Wat SuosStorm uit de config van Claude Code haalt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClaudeConfig {
    /// `oauthAccount.accountUuid`, anders `userID`, anders "anon"
    pub user_id: String,
    /// een in Claude Code zelf uitgekomen maatje
    pub soul: Option<Soul>,
    pub muted: bool,
}

pub fn parse_config(json: &str) -> ClaudeConfig {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let s = |x: &Value| x.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let user_id = s(&v["oauthAccount"]["accountUuid"]).or_else(|| s(&v["userID"])).unwrap_or_else(|| "anon".into());
    let soul = serde_json::from_value::<Soul>(v["companion"].clone()).ok().filter(|s| !s.name.is_empty());
    ClaudeConfig { user_id, soul, muted: v["companionMuted"].as_bool().unwrap_or(false) }
}

pub fn read_config() -> ClaudeConfig {
    // ~/.claude.json kan groot worden (projectgeschiedenis); niet onbeperkt inlezen
    let text = config_path()
        .and_then(|p| std::fs::File::open(p).ok())
        .and_then(|f| {
            let mut s = String::new();
            f.take(64 << 20).read_to_string(&mut s).ok().map(|_| s)
        })
        .unwrap_or_default();
    parse_config(&text)
}

// ───────────────────────────── Sprites ─────────────────────────────

/// Drie frames van vijf regels van 12 tekens; `{E}` = oog. Regel 0 is de plek van de hoed.
fn bodies(species: &str) -> [[&'static str; 5]; 3] {
    match species {
        "duck" => [
            ["            ", "    __      ", "  <({E} )___  ", "   (  ._>   ", "    `--´    "],
            ["            ", "    __      ", "  <({E} )___  ", "   (  ._>   ", "    `--´~   "],
            ["            ", "    __      ", "  <({E} )___  ", "   (  .__>  ", "    `--´    "],
        ],
        "goose" => [
            ["            ", "     ({E}>    ", "     ||     ", "   _(__)_   ", "    ^^^^    "],
            ["            ", "    ({E}>     ", "     ||     ", "   _(__)_   ", "    ^^^^    "],
            ["            ", "     ({E}>>   ", "     ||     ", "   _(__)_   ", "    ^^^^    "],
        ],
        "blob" => [
            ["            ", "   .----.   ", "  ( {E}  {E} )  ", "  (      )  ", "   `----´   "],
            ["            ", "  .------.  ", " (  {E}  {E}  ) ", " (        ) ", "  `------´  "],
            ["            ", "    .--.    ", "   ({E}  {E})   ", "   (    )   ", "    `--´    "],
        ],
        "cat" => [
            ["            ", "   /\\_/\\    ", "  ( {E}   {E})  ", "  (  ω  )   ", "  (\")_(\")   "],
            ["            ", "   /\\_/\\    ", "  ( {E}   {E})  ", "  (  ω  )   ", "  (\")_(\")~  "],
            ["            ", "   /\\-/\\    ", "  ( {E}   {E})  ", "  (  ω  )   ", "  (\")_(\")   "],
        ],
        "dragon" => [
            ["            ", "  /^\\  /^\\  ", " <  {E}  {E}  > ", " (   ~~   ) ", "  `-vvvv-´  "],
            ["            ", "  /^\\  /^\\  ", " <  {E}  {E}  > ", " (        ) ", "  `-vvvv-´  "],
            ["   ~    ~   ", "  /^\\  /^\\  ", " <  {E}  {E}  > ", " (   ~~   ) ", "  `-vvvv-´  "],
        ],
        "octopus" => [
            ["            ", "   .----.   ", "  ( {E}  {E} )  ", "  (______)  ", "  /\\/\\/\\/\\  "],
            ["            ", "   .----.   ", "  ( {E}  {E} )  ", "  (______)  ", "  \\/\\/\\/\\/  "],
            ["     o      ", "   .----.   ", "  ( {E}  {E} )  ", "  (______)  ", "  /\\/\\/\\/\\  "],
        ],
        "owl" => [
            ["            ", "   /\\  /\\   ", "  (({E})({E}))  ", "  (  ><  )  ", "   `----´   "],
            ["            ", "   /\\  /\\   ", "  (({E})({E}))  ", "  (  ><  )  ", "   .----.   "],
            ["            ", "   /\\  /\\   ", "  (({E})(-))  ", "  (  ><  )  ", "   `----´   "],
        ],
        "penguin" => [
            ["            ", "  .---.     ", "  ({E}>{E})     ", " /(   )\\    ", "  `---´     "],
            ["            ", "  .---.     ", "  ({E}>{E})     ", " |(   )|    ", "  `---´     "],
            ["  .---.     ", "  ({E}>{E})     ", " /(   )\\    ", "  `---´     ", "   ~ ~      "],
        ],
        "turtle" => [
            ["            ", "   _,--._   ", "  ( {E}  {E} )  ", " /[______]\\ ", "  ``    ``  "],
            ["            ", "   _,--._   ", "  ( {E}  {E} )  ", " /[______]\\ ", "   ``  ``   "],
            ["            ", "   _,--._   ", "  ( {E}  {E} )  ", " /[======]\\ ", "  ``    ``  "],
        ],
        "snail" => [
            ["            ", " {E}    .--.  ", "  \\  ( @ )  ", "   \\_`--´   ", "  ~~~~~~~   "],
            ["            ", "  {E}   .--.  ", "  |  ( @ )  ", "   \\_`--´   ", "  ~~~~~~~   "],
            ["            ", " {E}    .--.  ", "  \\  ( @  ) ", "   \\_`--´   ", "   ~~~~~~   "],
        ],
        "ghost" => [
            ["            ", "   .----.   ", "  / {E}  {E} \\  ", "  |      |  ", "  ~`~``~`~  "],
            ["            ", "   .----.   ", "  / {E}  {E} \\  ", "  |      |  ", "  `~`~~`~`  "],
            ["    ~  ~    ", "   .----.   ", "  / {E}  {E} \\  ", "  |      |  ", "  ~~`~~`~~  "],
        ],
        "axolotl" => [
            ["            ", "}~(______)~{", "}~({E} .. {E})~{", "  ( .--. )  ", "  (_/  \\_)  "],
            ["            ", "~}(______){~", "~}({E} .. {E}){~", "  ( .--. )  ", "  (_/  \\_)  "],
            ["            ", "}~(______)~{", "}~({E} .. {E})~{", "  (  --  )  ", "  ~_/  \\_~  "],
        ],
        "capybara" => [
            ["            ", "  n______n  ", " ( {E}    {E} ) ", " (   oo   ) ", "  `------´  "],
            ["            ", "  n______n  ", " ( {E}    {E} ) ", " (   Oo   ) ", "  `------´  "],
            ["    ~  ~    ", "  u______n  ", " ( {E}    {E} ) ", " (   oo   ) ", "  `------´  "],
        ],
        "cactus" => [
            ["            ", " n  ____  n ", " | |{E}  {E}| | ", " |_|    |_| ", "   |    |   "],
            ["            ", "    ____    ", " n |{E}  {E}| n ", " |_|    |_| ", "   |    |   "],
            [" n        n ", " |  ____  | ", " | |{E}  {E}| | ", " |_|    |_| ", "   |    |   "],
        ],
        "robot" => [
            ["            ", "   .[||].   ", "  [ {E}  {E} ]  ", "  [ ==== ]  ", "  `------´  "],
            ["            ", "   .[||].   ", "  [ {E}  {E} ]  ", "  [ -==- ]  ", "  `------´  "],
            ["     *      ", "   .[||].   ", "  [ {E}  {E} ]  ", "  [ ==== ]  ", "  `------´  "],
        ],
        "rabbit" => [
            ["            ", "   (\\__/)   ", "  ( {E}  {E} )  ", " =(  ..  )= ", "  (\")__(\")  "],
            ["            ", "   (|__/)   ", "  ( {E}  {E} )  ", " =(  ..  )= ", "  (\")__(\")  "],
            ["            ", "   (\\__/)   ", "  ( {E}  {E} )  ", " =( .  . )= ", "  (\")__(\")  "],
        ],
        "mushroom" => [
            ["            ", " .-o-OO-o-. ", "(__________)", "   |{E}  {E}|   ", "   |____|   "],
            ["            ", " .-O-oo-O-. ", "(__________)", "   |{E}  {E}|   ", "   |____|   "],
            ["   . o  .   ", " .-o-OO-o-. ", "(__________)", "   |{E}  {E}|   ", "   |____|   "],
        ],
        _ => [
            // chonk
            ["            ", "  /\\    /\\  ", " ( {E}    {E} ) ", " (   ..   ) ", "  `------´  "],
            ["            ", "  /\\    /|  ", " ( {E}    {E} ) ", " (   ..   ) ", "  `------´  "],
            ["            ", "  /\\    /\\  ", " ( {E}    {E} ) ", " (   ..   ) ", "  `------´~ "],
        ],
    }
}

pub fn hat_line(hat: &str) -> &'static str {
    match hat {
        "crown" => "   \\^^^/    ",
        "tophat" => "   [___]    ",
        "propeller" => "    -+-     ",
        "halo" => "   (   )    ",
        "wizard" => "    /^\\     ",
        "beanie" => "   (___)    ",
        "tinyduck" => "    ,>      ",
        _ => "",
    }
}

pub const FRAMES: usize = 3;

/// Het sprite voor een frame (0..3). `blink` vervangt de ogen door `-`.
pub fn render(b: &Bones, frame: usize, blink: bool) -> Vec<String> {
    let frames = bodies(b.species);
    let eye = if blink { "-" } else { b.eye };
    let mut lines: Vec<String> = frames[frame % FRAMES].iter().map(|l| l.replace("{E}", eye)).collect();
    if b.hat != "none" && lines[0].trim().is_empty() {
        lines[0] = hat_line(b.hat).to_string();
    }
    // lege hoedregel weglaten als geen enkel frame hem gebruikt
    if lines[0].trim().is_empty() && frames.iter().all(|f| f[0].trim().is_empty()) {
        lines.remove(0);
    }
    lines
}

/// Compact gezichtje voor een smal paneel.
pub fn face(b: &Bones) -> String {
    let e = b.eye;
    match b.species {
        "duck" | "goose" => format!("({e}>"),
        "blob" => format!("({e}{e})"),
        "cat" => format!("={e}ω{e}="),
        "dragon" => format!("<{e}~{e}>"),
        "octopus" => format!("~({e}{e})~"),
        "owl" => format!("({e})({e})"),
        "penguin" => format!("({e}>)"),
        "turtle" => format!("[{e}_{e}]"),
        "snail" => format!("{e}(@)"),
        "ghost" => format!("/{e}{e}\\"),
        "axolotl" => format!("}}{e}.{e}{{"),
        "capybara" => format!("({e}oo{e})"),
        "cactus" | "mushroom" => format!("|{e}  {e}|"),
        "robot" => format!("[{e}{e}]"),
        "rabbit" => format!("({e}..{e})"),
        _ => format!("({e}.{e})"),
    }
}

/// Ei tijdens het uitkomen (wiebelend, met barsten).
pub fn egg(frame: usize) -> [&'static str; 5] {
    match frame % 4 {
        0 => ["            ", "    .--.    ", "   /    \\   ", "  |      |  ", "   `----´   "],
        1 => ["            ", "   .--.     ", "  /  , \\    ", " |   /  |   ", "  `----´    "],
        2 => ["            ", "    .--.    ", "   / /\\ \\   ", "  |  \\/  |  ", "   `----´   "],
        _ => ["            ", "     .--.   ", "    / ,/ \\  ", "   | /\\   | ", "    `----´  "],
    }
}

/// Animatiestap per tik van 500 ms in rust: 0..2 = frame, -1 = knipperen.
pub const IDLE: [i8; 15] = [0, 0, 0, 0, 1, 0, 0, 0, -1, 0, 0, 2, 0, 0, 0];
pub const TICK_MS: u64 = 500;
/// tikken dat een tekstballon zichtbaar is, waarvan de laatste `FADE_TICKS` vervagen
pub const BUBBLE_TICKS: u64 = 20;
pub const FADE_TICKS: u64 = 6;
pub const PET_MS: u64 = 2500;

const H: char = '♥';

/// Hartjes boven het hoofd na `/buddy pet` (één regel per tik).
pub fn hearts(tick: usize) -> String {
    let rows = [
        format!("   {H}    {H}   "),
        format!("  {H}  {H}   {H}  "),
        format!(" {H}   {H}  {H}   "),
        format!("{H}  {H}      {H} "),
        "·    ·   ·  ".to_string(),
    ];
    rows[tick.min(rows.len() - 1)].clone()
}

/// Statbalk van tien vakjes.
pub fn bar(v: u32) -> String {
    let full = ((v.min(100) + 5) / 10) as usize;
    format!("{}{}", "█".repeat(full), "░".repeat(10 - full))
}

/// Tekst in regels van hoogstens `width` tekens (woordgrenzen).
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        let wl = w.chars().count();
        let cl = cur.chars().count();
        if cl > 0 && cl + 1 + wl > width {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ───────────────────────────── Ziel en reacties ─────────────────────────────

const INSPIRATION: &[&str] = &[
    "thunder", "biscuit", "void", "accordion", "moss", "velvet", "rust", "pickle", "crumb", "whisper", "gravy", "frost", "jazz", "pebble",
    "zephyr", "noodle", "ember", "fog", "tangerine", "static", "marble", "sprocket", "lantern", "comet", "tofu", "quill", "nebula", "waffle",
    "cobalt", "thistle", "pudding", "glitch", "saffron", "drizzle", "pixel", "barnacle",
];

/// Inspiratiewoorden uit het zaadje (deterministisch).
pub fn inspiration_words(seed: u32) -> Vec<&'static str> {
    let mut r = Mulberry::new(seed);
    let mut out: Vec<&str> = Vec::new();
    while out.len() < 4 {
        let w = r.pick(INSPIRATION);
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

fn stat_line(b: &Bones) -> String {
    STATS.iter().zip(b.stats).map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(", ")
}

/// Prompt om naam en persoonlijkheid te bedenken.
pub fn soul_prompt(b: &Bones) -> String {
    format!(
        "You are naming a tiny ASCII companion creature that will live next to a programmer's input box.\n\
         Species: {}. Rarity: {}{}. Hat: {}. Stats (0-100): {}.\n\
         Inspiration words (use loosely, do not list them): {}.\n\n\
         Invent a short, memorable name (one word, at most 12 characters) and a personality of one sentence \
         (at most 20 words) that fits the species and leans on its highest and lowest stat.\n\
         Answer with only a JSON object, no markdown: {{\"name\": \"...\", \"personality\": \"...\"}}",
        b.species,
        b.rarity.name(),
        if b.shiny { ", shiny" } else { "" },
        b.hat,
        stat_line(b),
        inspiration_words(b.inspiration).join(", "),
    )
}

/// Haalt de ziel uit het antwoord van het model.
pub fn parse_soul(text: &str, now_ms: u64) -> Option<Soul> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    let v: Value = serde_json::from_str(text.get(a..=b)?).ok()?;
    let name: String = v["name"].as_str()?.trim().chars().filter(|c| !c.is_control()).take(20).collect();
    let personality: String = v["personality"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(200).collect();
    (!name.is_empty()).then_some(Soul { name, personality, hatched_at: now_ms })
}

const FALLBACK_NAMES: &[&str] = &["Pip", "Mochi", "Biscuit", "Nib", "Sprocket", "Pebble", "Quill", "Waffle", "Ziggy", "Tofu", "Crumb", "Bean"];

/// Als het model niet bereikbaar is.
pub fn fallback_soul(b: &Bones, now_ms: u64) -> Soul {
    let name = FALLBACK_NAMES[b.inspiration as usize % FALLBACK_NAMES.len()].to_string();
    let hi = STATS[(0..5).max_by_key(|&i| b.stats[i]).unwrap_or(0)].to_lowercase();
    let personality = format!("A {} with a lot of {hi} who quietly watches you code.", b.species);
    Soul { name, personality, hatched_at: now_ms }
}

/// Systeemprompt-aanvulling voor de hoofdbeurten: Claude weet dat het maatje meekijkt.
pub fn intro(b: &Bones, s: &Soul) -> String {
    format!(
        "A small {species} named {name} sits beside the user's input box and occasionally comments in a speech bubble. \
         You're not {name}: it's a separate watcher. When the user addresses {name} directly (by name), its bubble will answer. \
         Your job in that moment is to stay out of the way: respond in one short line or less, or just answer any part of the \
         message meant for you. Don't explain that you're not {name}, and don't narrate what {name} might say.",
        species = b.species,
        name = s.name
    )
}

/// Wat het maatje van de laatste beurt vond.
pub fn reaction_prompt(b: &Bones, s: &Soul, user: &str, answer: &str) -> String {
    let clip = |t: &str, n: usize| -> String {
        let c: String = t.chars().take(n).collect();
        if t.chars().count() > n {
            format!("{c}…")
        } else {
            c
        }
    };
    format!(
        "You are {name}, a tiny {rarity} {species} companion sitting next to a programmer's input box in their IDE. \
         Personality: {pers}\nStats (0-100): {stats}.\n\n\
         Here is the latest exchange between the programmer and their AI coding assistant (Claude):\n\
         <user>\n{user}\n</user>\n<assistant>\n{answer}\n</assistant>\n\n\
         Write the speech bubble you say now: one short in-character remark of at most 12 words, \
         in the language the programmer uses. If the programmer spoke to you by name, answer them. \
         If there is nothing worth reacting to, answer with exactly: -\n\
         Output only the remark, no quotes, no name prefix.",
        name = s.name,
        rarity = b.rarity.name(),
        species = b.species,
        pers = s.personality,
        stats = stat_line(b),
        user = clip(user, 1500),
        answer = clip(answer, 2500),
    )
}

/// Maakt van het modelantwoord een ballontekst (`None` = zwijgen).
pub fn parse_reaction(text: &str) -> Option<String> {
    let first = text.trim().lines().next().unwrap_or("");
    let t = first.trim().trim_matches(|c| c == '"' || c == '“' || c == '”').trim();
    if t.is_empty() || t == "-" || t == "—" {
        return None;
    }
    Some(t.chars().filter(|c| !c.is_control()).take(120).collect())
}

/// Eén losse modelvraag zonder tools en zonder sessie, buiten het project (geen hooks of
/// projectinstellingen). Blokkeert: draai op een achtergrondthread.
pub fn ask(program: &Path, model: &str, prompt: &str) -> Result<String, String> {
    let mut c = Command::new(program);
    c.env("NoDefaultCurrentDirectoryInExePath", "1")
        .env_remove("CLAUDECODE")
        .env("CLAUDE_CODE_ENTRYPOINT", "sdk-suosstorm")
        .args(["-p", "--output-format", "text", "--tools", "", "--no-session-persistence", "--model", model])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    if let Some(mut si) = child.stdin.take() {
        let p = prompt.to_string();
        std::thread::spawn(move || {
            let _ = si.write_all(p.as_bytes());
        });
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>();
        return Err(if err.is_empty() { format!("claude stopte met {}", out.status) } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Wat er na `/buddy` in de invoer staat.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// uitkomen of de kaart tonen
    Show,
    Pet,
    Off,
    On,
    Help,
}

/// `Some` als de invoer een `/buddy`-opdracht is.
pub fn parse_cmd(input: &str) -> Option<Cmd> {
    let t = input.trim();
    let rest = t.strip_prefix("/buddy")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(match rest.trim().to_lowercase().as_str() {
        "" => Cmd::Show,
        "pet" | "aai" | "aaien" => Cmd::Pet,
        "off" | "uit" | "mute" => Cmd::Off,
        "on" | "aan" | "unmute" => Cmd::On,
        _ => Cmd::Help,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Echt maatje uit `~/.claude.json` en een echte modelvraag (`claude` in PATH).
    #[test]
    #[ignore]
    fn real_claude() {
        let cfg = read_config();
        let program = crate::claude::find_claude("").expect("claude niet gevonden");
        let b = roll(&cfg.user_id, Runtime::of(Some(&program)));
        println!("{b:?}\n{}", render(&b, 0, false).join("\n"));
        let out = ask(&program, "haiku", &soul_prompt(&b)).expect("modelvraag");
        println!("{out}");
        assert!(parse_soul(&out, 0).is_some(), "{out}");
    }

    #[test]
    fn wyhash_vectors() {
        // officiële testvectoren van wyhash final v4 (ook in Zig's std.hash.Wyhash)
        let v: [(u64, &str, u64); 7] = [
            (0, "", 0x0409638ee2bde459),
            (1, "a", 0xa8412d091b5fe0a9),
            (2, "abc", 0x32dd92e4b2915153),
            (3, "message digest", 0x8619124089a3a16b),
            (4, "abcdefghijklmnopqrstuvwxyz", 0x7a43afb61d7f5f40),
            (5, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789", 0xff42329b90e50d58),
            (6, "12345678901234567890123456789012345678901234567890123456789012345678901234567890", 0xc39cab13b115aad3),
        ];
        for (seed, s, want) in v {
            assert_eq!(wyhash(seed, s.as_bytes()), want, "wyhash({seed}, {s:?})");
        }
    }

    #[test]
    fn fnv_and_mulberry() {
        assert_eq!(fnv1a(""), 2166136261);
        assert_eq!(fnv1a("a"), 0xe40c292c);
        // mulberry32(1) in JavaScript: 0.6270739405881613, 0.002735721180215478
        let mut r = Mulberry::new(1);
        assert!((r.next() - 0.6270739405881613).abs() < 1e-15);
        assert!((r.next() - 0.002735721180215478).abs() < 1e-15);
    }

    #[test]
    fn roll_is_stable_and_valid() {
        for rt in [Runtime::Bun, Runtime::Node] {
            for id in ["anon", "0b7c2a7e-1111-4c4c-9a9a-123456789abc", "x"] {
                let a = roll(id, rt);
                assert_eq!(a, roll(id, rt));
                assert!(a.stats.iter().all(|&s| (1..=100).contains(&s)), "{a:?}");
                if a.rarity == Rarity::Common {
                    assert_eq!(a.hat, "none");
                }
            }
        }
        // ongeveer de verdeling van Claude Code
        let n = 4000;
        let common = (0..n).filter(|i| roll(&format!("id-{i}"), Runtime::Bun).rarity == Rarity::Common).count();
        assert!((2100..2700).contains(&common), "{common}");
    }

    #[test]
    fn sprites_are_twelve_wide() {
        for sp in SPECIES {
            for f in 0..FRAMES {
                for eye in EYES {
                    let b = Bones { rarity: Rarity::Rare, species: sp, eye, hat: "crown", shiny: false, stats: [50; 5], inspiration: 0 };
                    let lines = render(&b, f, f == 1);
                    assert!((4..=5).contains(&lines.len()), "{sp}");
                    for l in &lines {
                        assert_eq!(l.chars().count(), 12, "{sp} frame {f}: {l:?}");
                    }
                }
            }
            for h in HATS.iter().skip(1) {
                assert_eq!(hat_line(h).chars().count(), 12, "{h}");
            }
        }
        for f in 0..4 {
            assert!(egg(f).iter().all(|l| l.chars().count() == 12));
        }
    }

    #[test]
    fn commands_and_parsing() {
        assert_eq!(parse_cmd("/buddy"), Some(Cmd::Show));
        assert_eq!(parse_cmd("  /buddy pet "), Some(Cmd::Pet));
        assert_eq!(parse_cmd("/buddy off"), Some(Cmd::Off));
        assert_eq!(parse_cmd("/buddy on"), Some(Cmd::On));
        assert_eq!(parse_cmd("/buddy wat"), Some(Cmd::Help));
        assert_eq!(parse_cmd("/buddyx"), None);
        assert_eq!(parse_cmd("hoi /buddy"), None);

        let s = parse_soul("Sure! {\"name\": \"Mochi\", \"personality\": \"Calm.\"}", 7).unwrap();
        assert_eq!((s.name.as_str(), s.personality.as_str(), s.hatched_at), ("Mochi", "Calm.", 7));
        assert!(parse_soul("geen json", 0).is_none());
        assert_eq!(parse_reaction(" - "), None);
        assert_eq!(parse_reaction("\"Nice fix!\"\nextra"), Some("Nice fix!".into()));

        let c = parse_config(r#"{"userID":"u1","oauthAccount":{"accountUuid":"acc"},"companion":{"name":"Pip","personality":"p","hatchedAt":5},"companionMuted":true}"#);
        assert_eq!(c.user_id, "acc");
        assert_eq!(c.soul.unwrap().name, "Pip");
        assert!(c.muted);
        assert_eq!(parse_config(r#"{"userID":"u1"}"#).user_id, "u1");
        assert_eq!(parse_config("").user_id, "anon");

        assert_eq!(wrap("een twee drie vier", 9), vec!["een twee", "drie vier"]);
        assert_eq!(bar(64), "██████░░░░");
        assert_eq!(Runtime::of(Some(Path::new("C:/x/npm/claude.cmd"))), Runtime::Node);
        assert_eq!(Runtime::of(Some(Path::new("C:/Users/x/.local/bin/claude.exe"))), Runtime::Bun);
    }
}
