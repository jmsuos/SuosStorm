//! Thema's. Alle kleuren van de UI en de syntax highlighting komen uit het actieve
//! thema (`th()`). Het standaardthema "Vice City" is geïnspireerd op Miami Vice en
//! het SuosStorm-logo: neonroze (de bandana), bliksemcyaan, zonsondergang-oranje en
//! paars op diep storm-indigo.

use eframe::egui::Color32;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub dark: bool,
    /// synthwave-decoratie (zonsondergang op het welkomstscherm, neonlijnen)
    pub fancy: bool,

    // basis
    pub editor_bg: Color32,
    pub panel: Color32,
    pub panel_dark: Color32,
    pub border: Color32,
    pub gutter: Color32,
    pub gutter_text: Color32,
    pub gutter_active: Color32,
    pub cur_line: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub heading: Color32,

    // syntax
    pub keyword: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub function: Color32,
    pub variable: Color32,
    pub typ: Color32,
    pub tag: Color32,
    pub attr: Color32,
    pub meta: Color32,
    pub punct: Color32,

    // UI
    pub mark_bg: Color32,
    /// achtergrond van het symbool onder de cursor en zijn andere voorkomens (documentHighlight)
    pub sym_mark: Color32,
    pub selection: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub err: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub info: Color32,
    /// golflijn onder typfouten (spellingcontrole)
    pub typo: Color32,
    pub git_added: Color32,
    pub git_modified: Color32,
    pub git_untracked: Color32,
    pub git_deleted: Color32,
    pub git_conflict: Color32,
    pub brand_purple: Color32,
    pub brand_blue: Color32,
    pub tree_sel: Color32,
    pub hover: Color32,
    pub popup: Color32,
    pub popup_hover: Color32,
    pub widget: Color32,
    pub widget_hover: Color32,
    pub widget_active: Color32,
    pub exec_line: Color32,
    pub exec_line_other: Color32,
    pub exec_arrow: Color32,
    pub breakpoint: Color32,
    pub diff_add_bg: Color32,
    pub diff_del_bg: Color32,
    pub separator: Color32,
    pub bracket: Color32,
    /// ANSI-kleuren voor de terminal: 0–7 normaal, 8–15 fel
    pub ansi: [Color32; 16],
    /// kleurstops voor neon-verlooplijnen (menubalk, actieve tab)
    pub grad: [Color32; 4],
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const VICE: Theme = Theme {
    id: "vice",
    name: "Vice City",
    desc: "Miami Vice in de storm: neonroze, bliksemcyaan, zonsondergang en palmbomen",
    dark: true,
    fancy: true,
    editor_bg: c(0x121331),
    panel: c(0x181A40),
    panel_dark: c(0x0E0F29),
    border: c(0x080918),
    gutter: c(0x121331),
    gutter_text: c(0x55579A),
    gutter_active: c(0x7FE3FF),
    cur_line: c(0x1C1E4C),
    text: c(0xE8EAFF),
    text_dim: c(0x8D8FC6),
    heading: c(0xFFFFFF),
    keyword: c(0xFF4D8D),
    string: c(0xFFA45C),
    number: c(0xFFD166),
    comment: c(0x6A6CAE),
    function: c(0x3CD7FF),
    variable: c(0xB9A6FF),
    typ: c(0x7FB2FF),
    tag: c(0xFF5C9A),
    attr: c(0xFFC48A),
    meta: c(0xF9E27D),
    punct: c(0xACB0E2),
    mark_bg: c(0x5A2452),
    sym_mark: c(0x26306A),
    selection: c(0x35368A),
    accent: c(0xFF3D7F),
    accent2: c(0x3CD7FF),
    err: c(0xFF4F6E),
    ok: c(0x3DF5A7),
    warn: c(0xFFB347),
    info: c(0x63D3FF),
    typo: c(0x7FD18B),
    git_added: c(0x3DF5A7),
    git_modified: c(0x63D3FF),
    git_untracked: c(0xFF7AA8),
    git_deleted: c(0x8C82B5),
    git_conflict: c(0xFF4F6E),
    brand_purple: c(0x9B6BFF),
    brand_blue: c(0x3CD7FF),
    tree_sel: c(0x2E2A6E),
    hover: c(0x23265A),
    popup: c(0x1F2150),
    popup_hover: c(0x2D3074),
    widget: c(0x262A62),
    widget_hover: c(0x33397E),
    widget_active: c(0xC72E66),
    exec_line: c(0x123B57),
    exec_line_other: c(0x262A58),
    exec_arrow: c(0xFFD166),
    breakpoint: c(0xFF4F6E),
    diff_add_bg: c(0x153A35),
    diff_del_bg: c(0x4A1832),
    separator: c(0x2A2D62),
    bracket: c(0x3CD7FF),
    ansi: [c(0x3A2F5E), c(0xFF5C8A), c(0x5CF2B0), c(0xFFD166), c(0x6CA8FF), c(0xFF6AD5), c(0x2DE2E6), c(0xD8CFF5), c(0x7A6BAB), c(0xFF85A6), c(0x8AFFC9), c(0xFFE08F), c(0x98C2FF), c(0xFF99E3), c(0x7AF0F2), c(0xFFFFFF)],
    grad: [c(0xFF3D7F), c(0xFF8A4C), c(0x9B6BFF), c(0x3CD7FF)],
};

pub const NEON: Theme = Theme {
    id: "neon",
    name: "Neon Nacht",
    desc: "Cyberpunk: zwart-blauw met elektrisch cyaan en magenta",
    dark: true,
    fancy: true,
    editor_bg: c(0x0A0E1C),
    panel: c(0x0F1528),
    panel_dark: c(0x080B17),
    border: c(0x04060E),
    gutter: c(0x0A0E1C),
    gutter_text: c(0x3A4A72),
    gutter_active: c(0x00F0FF),
    cur_line: c(0x111A33),
    text: c(0xD8E4FF),
    text_dim: c(0x6E7FA8),
    heading: c(0xFFFFFF),
    keyword: c(0xFF2BD6),
    string: c(0x39FFB0),
    number: c(0xFFE14D),
    comment: c(0x4A5A85),
    function: c(0x00F0FF),
    variable: c(0xB58CFF),
    typ: c(0x5AA9FF),
    tag: c(0xFF2BD6),
    attr: c(0x7CF7FF),
    meta: c(0xFFE14D),
    punct: c(0x9AA8D0),
    mark_bg: c(0x3B1752),
    sym_mark: c(0x1A2B4A),
    selection: c(0x1F3266),
    accent: c(0x00F0FF),
    accent2: c(0xFF2BD6),
    err: c(0xFF3366),
    ok: c(0x39FFB0),
    warn: c(0xFFB020),
    info: c(0x5AA9FF),
    typo: c(0x6BE38F),
    git_added: c(0x39FFB0),
    git_modified: c(0x5AA9FF),
    git_untracked: c(0xFF5C9D),
    git_deleted: c(0x6E7FA8),
    git_conflict: c(0xFF3366),
    brand_purple: c(0xFF2BD6),
    brand_blue: c(0x00F0FF),
    tree_sel: c(0x16285A),
    hover: c(0x15203F),
    popup: c(0x121B36),
    popup_hover: c(0x1C2A55),
    widget: c(0x17213F),
    widget_hover: c(0x213058),
    widget_active: c(0x0094A8),
    exec_line: c(0x0E3446),
    exec_line_other: c(0x1A2340),
    exec_arrow: c(0xFFE14D),
    breakpoint: c(0xFF3366),
    diff_add_bg: c(0x0D3328),
    diff_del_bg: c(0x40102A),
    separator: c(0x1A2444),
    bracket: c(0xFF2BD6),
    ansi: [c(0x3A3F5A), c(0xFF4D6D), c(0x39FF88), c(0xFFE14D), c(0x4DA6FF), c(0xFF4DFF), c(0x00F0FF), c(0xD0D0E0), c(0x6B7290), c(0xFF7A90), c(0x7DFFB0), c(0xFFEC85), c(0x85C2FF), c(0xFF85FF), c(0x66F7FF), c(0xFFFFFF)],
    grad: [c(0x00F0FF), c(0x5AA9FF), c(0xB58CFF), c(0xFF2BD6)],
};

pub const OCEAN: Theme = Theme {
    id: "ocean",
    name: "Ocean Drive",
    desc: "Licht: pastel art-deco Miami bij daglicht",
    dark: false,
    fancy: false,
    editor_bg: c(0xFFFBF5),
    panel: c(0xFBEEE6),
    panel_dark: c(0xF3E1D7),
    border: c(0xE2CFC4),
    gutter: c(0xFDF4EC),
    gutter_text: c(0xB9A6A8),
    gutter_active: c(0xD6247A),
    cur_line: c(0xFCEFE8),
    text: c(0x2B1E3A),
    text_dim: c(0x8A7A8E),
    heading: c(0x1C1129),
    keyword: c(0xD6247A),
    string: c(0xB8601A),
    number: c(0x9A6A00),
    comment: c(0xA796A8),
    function: c(0x00838F),
    variable: c(0x7A3FC4),
    typ: c(0x1F6FB2),
    tag: c(0xD6247A),
    attr: c(0x00838F),
    meta: c(0x9A6A00),
    punct: c(0x5E4E6A),
    mark_bg: c(0xFFE08A),
    sym_mark: c(0xDCEBF7),
    selection: c(0xFFC9E3),
    accent: c(0xE0338A),
    accent2: c(0x00A3AD),
    err: c(0xD32F4F),
    ok: c(0x1E9E6A),
    warn: c(0xC77700),
    info: c(0x1F6FB2),
    typo: c(0x2E8B57),
    git_added: c(0x1E9E6A),
    git_modified: c(0x1F6FB2),
    git_untracked: c(0xD6247A),
    git_deleted: c(0x9A8A9E),
    git_conflict: c(0xD32F4F),
    brand_purple: c(0xC2187A),
    brand_blue: c(0x00838F),
    tree_sel: c(0xFFD6EA),
    hover: c(0xF7E3DA),
    popup: c(0xFFF6F0),
    popup_hover: c(0xFCE3EE),
    widget: c(0xF5E2D8),
    widget_hover: c(0xF0D2C6),
    widget_active: c(0xE0338A),
    exec_line: c(0xD8F1F3),
    exec_line_other: c(0xEDE6F0),
    exec_arrow: c(0xE0338A),
    breakpoint: c(0xD32F4F),
    diff_add_bg: c(0xDDF5E8),
    diff_del_bg: c(0xFBDDE3),
    separator: c(0xE8D6CC),
    bracket: c(0x00A3AD),
    ansi: [c(0x1E2A35), c(0xB03A2E), c(0x1D7A45), c(0x8A5D00), c(0x1F5FBF), c(0x8E2A8E), c(0x0B6F78), c(0x5E6A78), c(0x45525F), c(0xC4402F), c(0x1F8A4C), c(0x9A6800), c(0x2A6BCB), c(0xA0349F), c(0x0E7F89), c(0x2E3943)],
    grad: [c(0xFF6FB5), c(0xFFB074), c(0xC79BFF), c(0x4FD8DE)],
};

pub const DARCULA: Theme = Theme {
    id: "darcula",
    name: "Darcula",
    desc: "Klassiek, zoals PhpStorm",
    dark: true,
    fancy: false,
    editor_bg: c(0x2B2B2B),
    panel: c(0x3C3F41),
    panel_dark: c(0x313335),
    border: c(0x282828),
    gutter: c(0x313335),
    gutter_text: c(0x606366),
    gutter_active: c(0xA4A3A3),
    cur_line: c(0x323232),
    text: c(0xA9B7C6),
    text_dim: c(0x787C80),
    heading: c(0xFFFFFF),
    keyword: c(0xCC7832),
    string: c(0x6A8759),
    number: c(0x6897BB),
    comment: c(0x808080),
    function: c(0xFFC66D),
    variable: c(0x9876AA),
    typ: c(0x8AB4D8),
    tag: c(0xE8BF6A),
    attr: c(0xBABABA),
    meta: c(0xBBB529),
    punct: c(0xA9B7C6),
    mark_bg: c(0x32593D),
    sym_mark: c(0x344134),
    selection: c(0x214283),
    accent: c(0x4A9EFF),
    accent2: c(0x9B6BFF),
    err: c(0xFF6B68),
    ok: c(0x6AAB73),
    warn: c(0xE0A83E),
    info: c(0x7AA7D6),
    typo: c(0x659C6B),
    git_added: c(0x629655),
    git_modified: c(0x6897BB),
    git_untracked: c(0xD1675A),
    git_deleted: c(0x8A8A8A),
    git_conflict: c(0xD5756C),
    brand_purple: c(0xC85CF5),
    brand_blue: c(0x3E8EF7),
    tree_sel: c(0x0D293E),
    hover: c(0x45494A),
    popup: c(0x3C3F41),
    popup_hover: c(0x464A4D),
    widget: c(0x4C5052),
    widget_hover: c(0x555A5E),
    widget_active: c(0x365880),
    exec_line: c(0x2D4B73),
    exec_line_other: c(0x3A3F4E),
    exec_arrow: c(0xF2C55C),
    breakpoint: c(0xDB5C5C),
    diff_add_bg: c(0x2C3A2C),
    diff_del_bg: c(0x402C2C),
    separator: c(0x3A3C3E),
    bracket: c(0x7A8896),
    ansi: [c(0x5A5D60), c(0xFF6B68), c(0xA8C023), c(0xD6BF55), c(0x5394EC), c(0xAE8ABE), c(0x299999), c(0xA9B7C6), c(0x7A7E82), c(0xFF8785), c(0xC0D73F), c(0xE6CF67), c(0x7EAEF1), c(0xC9A5D9), c(0x6CB8B8), c(0xFFFFFF)],
    grad: [c(0x4A9EFF), c(0x4A9EFF), c(0x9B6BFF), c(0x9B6BFF)],
};

pub const THEMES: &[Theme] = &[VICE, NEON, OCEAN, DARCULA];

thread_local! {
    static CURRENT: Cell<Theme> = const { Cell::new(VICE) };
}

/// Het actieve thema.
pub fn th() -> Theme {
    CURRENT.with(|c| c.get())
}

pub fn by_id(id: &str) -> Theme {
    THEMES.iter().copied().find(|t| t.id == id).unwrap_or(VICE)
}

pub fn set(id: &str) {
    let t = by_id(id);
    CURRENT.with(|c| c.set(t));
}

/// Kleur met alfa (0–255).
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Lineaire mix van twee kleuren (t = 0 → a, 1 → b).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eenvoudige contrastcontrole (WCAG-luminantie) voor tekst op de editorachtergrond.
    fn lum(c: Color32) -> f32 {
        let f = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn readable_themes() {
        for t in THEMES {
            assert!(contrast(t.text, t.editor_bg) >= 6.5, "{}: tekst {}", t.id, contrast(t.text, t.editor_bg));
            for (n, col) in [("keyword", t.keyword), ("string", t.string), ("function", t.function), ("number", t.number), ("variable", t.variable), ("type", t.typ)] {
                assert!(contrast(col, t.editor_bg) >= 3.0, "{}: {n} {}", t.id, contrast(col, t.editor_bg));
            }
            assert!(contrast(t.comment, t.editor_bg) >= 2.0, "{}: comment", t.id);
            assert!(contrast(t.text, t.panel) >= 4.5, "{}: paneeltekst", t.id);
            // terminalkleuren (behalve zwart en de felle tegenhanger ervan) leesbaar op het paneel
            for (i, col) in t.ansi.iter().enumerate() {
                if i != 0 && i != 8 {
                    assert!(contrast(*col, t.panel) >= 2.5, "{}: ansi {i} {}", t.id, contrast(*col, t.panel));
                }
            }
        }
    }

    #[test]
    fn switching() {
        set("neon");
        assert_eq!(th().id, "neon");
        set("bestaat-niet");
        assert_eq!(th().id, "vice");
        assert_eq!(mix(c(0x000000), c(0xFFFFFF), 0.5), Color32::from_rgb(128, 128, 128));
    }
}
