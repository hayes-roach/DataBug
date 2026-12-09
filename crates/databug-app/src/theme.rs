//! Colors, fonts and widget styling. The dark theme follows the look of
//! JetBrains' "Islands" UI: rounded panels floating on a darker canvas.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals};
use std::sync::Arc;

/// Built-in color themes. `Dark` is the default.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum ThemeKind {
    #[default]
    Dark,
    Light,
    Midnight,
    Forest,
    Paper,
    HighContrast,
    Pink,
    Purple,
    /// Green phosphor on black, like an old terminal.
    Terminal,
    /// Animated: twinkling stars, drifting clouds and shooting stars.
    NightSky,
    /// Animated: columns of green code falling down the window.
    Hacker,
    /// Animated: a striped sunset over a scrolling neon grid.
    Synthwave,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 12] = [
        ThemeKind::Dark,
        ThemeKind::Light,
        ThemeKind::Midnight,
        ThemeKind::Forest,
        ThemeKind::Pink,
        ThemeKind::Purple,
        ThemeKind::Paper,
        ThemeKind::HighContrast,
        ThemeKind::Terminal,
        ThemeKind::NightSky,
        ThemeKind::Hacker,
        ThemeKind::Synthwave,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "Dark",
            ThemeKind::Light => "Light",
            ThemeKind::Midnight => "Midnight",
            ThemeKind::Forest => "Forest",
            ThemeKind::Paper => "Paper",
            ThemeKind::HighContrast => "High contrast",
            ThemeKind::Pink => "Pink",
            ThemeKind::Purple => "Purple",
            ThemeKind::Terminal => "Terminal",
            ThemeKind::NightSky => "Night sky",
            ThemeKind::Hacker => "Hacker",
            ThemeKind::Synthwave => "Synthwave",
        }
    }

    /// Themes with a moving background behind see-through panels.
    pub fn animated(self) -> bool {
        matches!(self, ThemeKind::NightSky | ThemeKind::Hacker | ThemeKind::Synthwave)
    }

    pub fn is_dark(self) -> bool {
        !matches!(self, ThemeKind::Light | ThemeKind::Paper)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub canvas: Color32,
    pub island: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub selection: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub grid_alt: Color32,
    pub edited: Color32,
    /// Background of the selected explorer row: darker than the panel.
    pub tree_selected: Color32,
    pub syn_keyword: Color32,
    pub syn_string: Color32,
    pub syn_number: Color32,
    pub syn_comment: Color32,
    pub syn_ident: Color32,
    pub syn_quoted: Color32,
    pub syn_function: Color32,
    pub syn_param: Color32,
    pub syn_operator: Color32,
}

pub const DARK: Palette = Palette {
    canvas: Color32::from_rgb(0x14, 0x15, 0x17),
    island: Color32::from_rgb(0x1E, 0x1F, 0x22),
    raised: Color32::from_rgb(0x2B, 0x2D, 0x30),
    hover: Color32::from_rgb(0x2E, 0x30, 0x35),
    selection: Color32::from_rgb(0x2E, 0x43, 0x6E),
    border: Color32::from_rgb(0x39, 0x3B, 0x40),
    text: Color32::from_rgb(0xDF, 0xE1, 0xE5),
    muted: Color32::from_rgb(0x8C, 0x8F, 0x96),
    faint: Color32::from_rgb(0x5A, 0x5D, 0x63),
    accent: Color32::from_rgb(0x35, 0x74, 0xF0),
    success: Color32::from_rgb(0x5F, 0xB8, 0x65),
    danger: Color32::from_rgb(0xF7, 0x54, 0x64),
    warning: Color32::from_rgb(0xE0, 0xB0, 0x4A),
    grid_alt: Color32::from_rgb(0x22, 0x23, 0x26),
    edited: Color32::from_rgb(0x3D, 0x3A, 0x22),
    tree_selected: Color32::from_rgb(0x0E, 0x0F, 0x11),
    syn_keyword: Color32::from_rgb(0xCF, 0x8E, 0x6D),
    syn_string: Color32::from_rgb(0x6A, 0xAB, 0x73),
    syn_number: Color32::from_rgb(0x2A, 0xAC, 0xB8),
    syn_comment: Color32::from_rgb(0x7A, 0x7E, 0x85),
    syn_ident: Color32::from_rgb(0xBC, 0xBE, 0xC4),
    syn_quoted: Color32::from_rgb(0xC7, 0x7D, 0xBB),
    syn_function: Color32::from_rgb(0x56, 0xA8, 0xF5),
    syn_param: Color32::from_rgb(0xC7, 0x7D, 0xBB),
    syn_operator: Color32::from_rgb(0xA9, 0xB7, 0xC6),
};

pub const LIGHT: Palette = Palette {
    canvas: Color32::from_rgb(0xE6, 0xE8, 0xEC),
    island: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    raised: Color32::from_rgb(0xF2, 0xF3, 0xF5),
    hover: Color32::from_rgb(0xE9, 0xEB, 0xEF),
    selection: Color32::from_rgb(0xD4, 0xE2, 0xFF),
    border: Color32::from_rgb(0xD3, 0xD5, 0xDB),
    text: Color32::from_rgb(0x1E, 0x1F, 0x22),
    muted: Color32::from_rgb(0x6C, 0x70, 0x7E),
    faint: Color32::from_rgb(0xA8, 0xAD, 0xBD),
    accent: Color32::from_rgb(0x35, 0x74, 0xF0),
    success: Color32::from_rgb(0x20, 0x8A, 0x3C),
    danger: Color32::from_rgb(0xDB, 0x3B, 0x4B),
    warning: Color32::from_rgb(0xB8, 0x80, 0x10),
    grid_alt: Color32::from_rgb(0xF7, 0xF8, 0xFA),
    edited: Color32::from_rgb(0xFF, 0xF4, 0xC9),
    tree_selected: Color32::from_rgb(0xD5, 0xD8, 0xDF),
    syn_keyword: Color32::from_rgb(0x00, 0x33, 0xB3),
    syn_string: Color32::from_rgb(0x06, 0x7D, 0x17),
    syn_number: Color32::from_rgb(0x17, 0x50, 0xEB),
    syn_comment: Color32::from_rgb(0x8C, 0x8C, 0x8C),
    syn_ident: Color32::from_rgb(0x08, 0x08, 0x08),
    syn_quoted: Color32::from_rgb(0x87, 0x10, 0x94),
    syn_function: Color32::from_rgb(0x00, 0x62, 0x7A),
    syn_param: Color32::from_rgb(0x87, 0x10, 0x94),
    syn_operator: Color32::from_rgb(0x08, 0x08, 0x08),
};

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A see-through color for the animated themes' panels: `a` is the opacity
/// (0–255), stored premultiplied as egui expects.
const fn glass(v: u32, a: u8) -> Color32 {
    const fn m(c: u32, a: u8) -> u8 {
        ((c & 0xFF) * a as u32 / 255) as u8
    }
    Color32::from_rgba_premultiplied(m(v >> 16, a), m(v >> 8, a), m(v, a), a)
}

/// Deep navy with cool blues and teal accents.
pub const MIDNIGHT: Palette = Palette {
    canvas: rgb(0x0B1020),
    island: rgb(0x121A2E),
    raised: rgb(0x1C2640),
    hover: rgb(0x223050),
    selection: rgb(0x26407A),
    border: rgb(0x2B3756),
    text: rgb(0xE3E8F4),
    muted: rgb(0x8B97B5),
    faint: rgb(0x56617E),
    accent: rgb(0x5A8DFF),
    success: rgb(0x4FC08D),
    danger: rgb(0xFF6B7F),
    warning: rgb(0xF2C14E),
    grid_alt: rgb(0x151E34),
    edited: rgb(0x3A3620),
    tree_selected: rgb(0x080C18),
    syn_keyword: rgb(0x82AAFF),
    syn_string: rgb(0xC3E88D),
    syn_number: rgb(0xF78C6C),
    syn_comment: rgb(0x637196),
    syn_ident: rgb(0xD0D7EA),
    syn_quoted: rgb(0xC792EA),
    syn_function: rgb(0x7FDBCA),
    syn_param: rgb(0xFFCB6B),
    syn_operator: rgb(0x89DDFF),
};

/// Dark greens and warm earth tones.
pub const FOREST: Palette = Palette {
    canvas: rgb(0x111612),
    island: rgb(0x18201A),
    raised: rgb(0x243026),
    hover: rgb(0x2A372C),
    selection: rgb(0x2F5236),
    border: rgb(0x34413A),
    text: rgb(0xDDE5D8),
    muted: rgb(0x8E9E8A),
    faint: rgb(0x5B6A5A),
    accent: rgb(0x6CBF6A),
    success: rgb(0x8FD16B),
    danger: rgb(0xE5675D),
    warning: rgb(0xE3B45A),
    grid_alt: rgb(0x1C251E),
    edited: rgb(0x3D3A1F),
    tree_selected: rgb(0x0B0F0C),
    syn_keyword: rgb(0xD9A35B),
    syn_string: rgb(0xA8CF7A),
    syn_number: rgb(0x7FC8B5),
    syn_comment: rgb(0x6F7F6B),
    syn_ident: rgb(0xCBD5C3),
    syn_quoted: rgb(0xD39BC0),
    syn_function: rgb(0x8CC4E8),
    syn_param: rgb(0xE8C07D),
    syn_operator: rgb(0xB6C4AE),
};

/// Warm off-white paper with ink-dark text.
pub const PAPER: Palette = Palette {
    canvas: rgb(0xE9E2D3),
    island: rgb(0xFBF7EE),
    raised: rgb(0xF1EBDD),
    hover: rgb(0xEAE2D0),
    selection: rgb(0xF2DFAE),
    border: rgb(0xD8CFBB),
    text: rgb(0x2B2620),
    muted: rgb(0x6E6455),
    faint: rgb(0xA89D8A),
    accent: rgb(0xB5651D),
    success: rgb(0x4E7D2B),
    danger: rgb(0xB8352F),
    warning: rgb(0x9C6A00),
    grid_alt: rgb(0xF5F0E4),
    edited: rgb(0xFFEFB8),
    tree_selected: rgb(0xE3D9C3),
    syn_keyword: rgb(0x8A3B12),
    syn_string: rgb(0x3D6B1F),
    syn_number: rgb(0x1F5E8A),
    syn_comment: rgb(0x9A8E78),
    syn_ident: rgb(0x2B2620),
    syn_quoted: rgb(0x7A2E73),
    syn_function: rgb(0x0F5C6E),
    syn_param: rgb(0x7A2E73),
    syn_operator: rgb(0x3E372E),
};

/// Black background, bright text and saturated syntax colors.
pub const HIGH_CONTRAST: Palette = Palette {
    canvas: rgb(0x000000),
    island: rgb(0x0A0A0A),
    raised: rgb(0x1E1E1E),
    hover: rgb(0x2A2A2A),
    selection: rgb(0x0050C8),
    border: rgb(0x6F6F6F),
    text: rgb(0xFFFFFF),
    muted: rgb(0xC8C8C8),
    faint: rgb(0x9A9A9A),
    accent: rgb(0x3FA9FF),
    success: rgb(0x4CE07A),
    danger: rgb(0xFF5C5C),
    warning: rgb(0xFFD33F),
    grid_alt: rgb(0x141414),
    edited: rgb(0x4A4200),
    tree_selected: rgb(0x003A8C),
    syn_keyword: rgb(0x5CC8FF),
    syn_string: rgb(0x7CFF8A),
    syn_number: rgb(0xFFB45C),
    syn_comment: rgb(0xB0B0B0),
    syn_ident: rgb(0xFFFFFF),
    syn_quoted: rgb(0xFF8CF0),
    syn_function: rgb(0xFFE66B),
    syn_param: rgb(0xFF8CF0),
    syn_operator: rgb(0xFFFFFF),
};

/// Dark plum-rose background with pink accents.
pub const PINK: Palette = Palette {
    canvas: rgb(0x1A1217),
    island: rgb(0x22181F),
    raised: rgb(0x30222C),
    hover: rgb(0x382833),
    selection: rgb(0x6A2E52),
    border: rgb(0x43303D),
    text: rgb(0xF2E4EC),
    muted: rgb(0xAE95A5),
    faint: rgb(0x766170),
    accent: rgb(0xFF6FAE),
    success: rgb(0x7FD6A4),
    danger: rgb(0xFF6B6B),
    warning: rgb(0xF5C26B),
    grid_alt: rgb(0x271C24),
    edited: rgb(0x40361E),
    tree_selected: rgb(0x120C10),
    syn_keyword: rgb(0xFF79B8),
    syn_string: rgb(0xB8E2A0),
    syn_number: rgb(0xF7A76C),
    syn_comment: rgb(0x8A7083),
    syn_ident: rgb(0xEBDCE5),
    syn_quoted: rgb(0xD4A5FF),
    syn_function: rgb(0x7FD8E6),
    syn_param: rgb(0xFFD08A),
    syn_operator: rgb(0xF4A6CF),
};

/// Deep violet background with lavender accents.
pub const PURPLE: Palette = Palette {
    canvas: rgb(0x14111F),
    island: rgb(0x1B1729),
    raised: rgb(0x272139),
    hover: rgb(0x2E2744),
    selection: rgb(0x4B3A8C),
    border: rgb(0x362E4F),
    text: rgb(0xE8E3F7),
    muted: rgb(0x9C94B8),
    faint: rgb(0x655D80),
    accent: rgb(0x9D7BFF),
    success: rgb(0x6FD3A0),
    danger: rgb(0xFF6E8A),
    warning: rgb(0xF0C46A),
    grid_alt: rgb(0x1F1A30),
    edited: rgb(0x3C3720),
    tree_selected: rgb(0x0D0B16),
    syn_keyword: rgb(0xB59CFF),
    syn_string: rgb(0xA6E3A1),
    syn_number: rgb(0xFAB387),
    syn_comment: rgb(0x6F6790),
    syn_ident: rgb(0xDCD6F0),
    syn_quoted: rgb(0xF5A6D8),
    syn_function: rgb(0x89DCEB),
    syn_param: rgb(0xF9E2AF),
    syn_operator: rgb(0xC4B5FD),
};

/// Green phosphor on black, like an old terminal.
pub const TERMINAL: Palette = Palette {
    canvas: rgb(0x030603),
    island: rgb(0x070D08),
    raised: rgb(0x0F1D11),
    hover: rgb(0x142A17),
    selection: rgb(0x1C4A22),
    border: rgb(0x173A1C),
    text: rgb(0x41F36B),
    muted: rgb(0x2AAA4C),
    faint: rgb(0x1C6B33),
    accent: rgb(0x39FF14),
    success: rgb(0x7CFF7C),
    danger: rgb(0xFF5F56),
    warning: rgb(0xE8D36A),
    grid_alt: rgb(0x0B140C),
    edited: rgb(0x2B2A0B),
    tree_selected: rgb(0x020402),
    syn_keyword: rgb(0x9CFFB1),
    syn_string: rgb(0xC6FF6B),
    syn_number: rgb(0x5CFFD6),
    syn_comment: rgb(0x2C7A3E),
    syn_ident: rgb(0x41F36B),
    syn_quoted: rgb(0xA8FFCF),
    syn_function: rgb(0x00FFA8),
    syn_param: rgb(0xE1FF5C),
    syn_operator: rgb(0x6EDB86),
};

/// Deep blue night behind see-through panels; stars move behind them.
pub const NIGHT_SKY: Palette = Palette {
    canvas: glass(0x060A18, 70),
    island: glass(0x0C1226, 150),
    raised: rgb(0x1A2242),
    hover: glass(0x26305A, 200),
    selection: rgb(0x2E3F7E),
    border: rgb(0x29335A),
    text: rgb(0xE6EAF7),
    muted: rgb(0x96A0C4),
    faint: rgb(0x5D6790),
    accent: rgb(0x8FB4FF),
    success: rgb(0x6FD6A8),
    danger: rgb(0xFF7A8C),
    warning: rgb(0xF5CF7A),
    grid_alt: glass(0x141B36, 70),
    edited: rgb(0x3B3720),
    tree_selected: glass(0x05081A, 220),
    syn_keyword: rgb(0x9DB8FF),
    syn_string: rgb(0xF2D388),
    syn_number: rgb(0xFFB38A),
    syn_comment: rgb(0x66739C),
    syn_ident: rgb(0xD6DCF0),
    syn_quoted: rgb(0xC9A6FF),
    syn_function: rgb(0x7FE0F0),
    syn_param: rgb(0xFFD27F),
    syn_operator: rgb(0xA8C4FF),
};

/// Green on black with code raining behind see-through panels.
pub const HACKER: Palette = Palette {
    canvas: glass(0x000000, 110),
    island: glass(0x020703, 205),
    raised: rgb(0x0E1D10),
    hover: glass(0x143018, 210),
    selection: rgb(0x1C4A22),
    border: rgb(0x16401D),
    text: rgb(0x52FF7D),
    muted: rgb(0x2EB356),
    faint: rgb(0x1D7036),
    accent: rgb(0x39FF14),
    success: rgb(0x7CFF7C),
    danger: rgb(0xFF5F56),
    warning: rgb(0xE8D36A),
    grid_alt: glass(0x0A180C, 110),
    edited: rgb(0x2B2A0B),
    tree_selected: glass(0x000000, 230),
    syn_keyword: rgb(0xA6FFBA),
    syn_string: rgb(0xC6FF6B),
    syn_number: rgb(0x5CFFD6),
    syn_comment: rgb(0x2E8044),
    syn_ident: rgb(0x52FF7D),
    syn_quoted: rgb(0xA8FFCF),
    syn_function: rgb(0x00FFA8),
    syn_param: rgb(0xE1FF5C),
    syn_operator: rgb(0x6EDB86),
};

/// Neon pink and cyan over a purple sunset with a moving grid.
pub const SYNTHWAVE: Palette = Palette {
    canvas: glass(0x12061F, 70),
    island: glass(0x190A2C, 150),
    raised: rgb(0x2C1548),
    hover: glass(0x3A1C5E, 210),
    selection: rgb(0x5E2283),
    border: rgb(0x46256B),
    text: rgb(0xF6E8FF),
    muted: rgb(0xB794D6),
    faint: rgb(0x735896),
    accent: rgb(0xFF3FA4),
    success: rgb(0x72F1B8),
    danger: rgb(0xFE4450),
    warning: rgb(0xFEDE5D),
    grid_alt: glass(0x24103C, 70),
    edited: rgb(0x40301E),
    tree_selected: glass(0x0A0314, 220),
    syn_keyword: rgb(0xFF5FD2),
    syn_string: rgb(0xFFD166),
    syn_number: rgb(0xFF9E5E),
    syn_comment: rgb(0x8466A6),
    syn_ident: rgb(0xEADBFF),
    syn_quoted: rgb(0x72F1FF),
    syn_function: rgb(0x36F9F6),
    syn_param: rgb(0xFEDE5D),
    syn_operator: rgb(0xFF8BDA),
};

pub fn preset(kind: ThemeKind) -> &'static Palette {
    match kind {
        ThemeKind::Dark => &DARK,
        ThemeKind::Light => &LIGHT,
        ThemeKind::Midnight => &MIDNIGHT,
        ThemeKind::Forest => &FOREST,
        ThemeKind::Paper => &PAPER,
        ThemeKind::HighContrast => &HIGH_CONTRAST,
        ThemeKind::Pink => &PINK,
        ThemeKind::Purple => &PURPLE,
        ThemeKind::Terminal => &TERMINAL,
        ThemeKind::NightSky => &NIGHT_SKY,
        ThemeKind::Hacker => &HACKER,
        ThemeKind::Synthwave => &SYNTHWAVE,
    }
}

/// Every palette color a user can customize: (key, label, accessor).
pub type ColorSlot = (&'static str, &'static str, fn(&mut Palette) -> &mut Color32);

/// Every customizable color: the editor's first (keys starting `syn_`),
/// then the rest of the interface.
pub const SLOTS: &[ColorSlot] = &[
    ("syn_ident", "Text and names", |p| &mut p.syn_ident),
    ("syn_keyword", "Keywords", |p| &mut p.syn_keyword),
    ("syn_string", "Strings", |p| &mut p.syn_string),
    ("syn_number", "Numbers", |p| &mut p.syn_number),
    ("syn_comment", "Comments", |p| &mut p.syn_comment),
    ("syn_function", "Functions", |p| &mut p.syn_function),
    ("syn_quoted", "Quoted names", |p| &mut p.syn_quoted),
    ("syn_param", "Parameters", |p| &mut p.syn_param),
    ("syn_operator", "Operators and punctuation", |p| &mut p.syn_operator),
    ("canvas", "Window background", |p| &mut p.canvas),
    ("island", "Panels", |p| &mut p.island),
    ("raised", "Buttons and inputs", |p| &mut p.raised),
    ("hover", "Hover", |p| &mut p.hover),
    ("selection", "Selection", |p| &mut p.selection),
    ("border", "Borders", |p| &mut p.border),
    ("text", "Text", |p| &mut p.text),
    ("muted", "Secondary text", |p| &mut p.muted),
    ("faint", "Faint text", |p| &mut p.faint),
    ("accent", "Accent", |p| &mut p.accent),
    ("success", "Success", |p| &mut p.success),
    ("danger", "Danger", |p| &mut p.danger),
    ("warning", "Warning", |p| &mut p.warning),
    ("grid_alt", "Alternate grid rows", |p| &mut p.grid_alt),
    ("edited", "Edited cells", |p| &mut p.edited),
    ("tree_selected", "Selected explorer row", |p| &mut p.tree_selected),
];

/// A preset with the user's color overrides (key → RGB) applied.
pub fn palette(kind: ThemeKind, overrides: &std::collections::BTreeMap<String, [u8; 3]>) -> Palette {
    let mut p = *preset(kind);
    for (key, _, get) in SLOTS {
        if let Some(c) = overrides.get(*key) {
            // keep the theme's see-through panels see-through
            let slot = get(&mut p);
            *slot = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], slot.a());
        }
    }
    p
}

/// A stable fingerprint of a palette, so caches keyed on colors can tell
/// when the theme changed.
pub fn fingerprint(p: &Palette) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut q = *p;
    for (_, _, get) in SLOTS {
        get(&mut q).to_array().hash(&mut h);
    }
    h.finish()
}

pub const BOLD: &str = "bold";

/// Fonts that ship inside DataBug: (setting value, label, monospaced).
/// An empty setting means the default for that place.
pub const BUILT_IN_FONTS: &[(&str, &str, bool)] = &[
    ("builtin:Inter", "Inter", false),
    ("builtin:Ubuntu", "Ubuntu Light", false),
    ("builtin:JetBrains Mono", "JetBrains Mono", true),
    ("builtin:Hack", "Hack", true),
];

/// The name to show for a font setting: a built-in font's label, or a font
/// file's name.
pub fn font_label(setting: &str, default: &str) -> String {
    if setting.is_empty() {
        return format!("{default} (default)");
    }
    if let Some((_, label, _)) = BUILT_IN_FONTS.iter().find(|(v, _, _)| *v == setting) {
        return label.to_string();
    }
    std::path::Path::new(setting).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| setting.to_string())
}

/// A font installed on this computer.
#[derive(Clone, Debug)]
pub struct SystemFont {
    pub name: String,
    pub path: String,
    /// Every letter is the same width: suits the editor and grid.
    pub mono: bool,
}

/// Folders where this computer keeps fonts.
fn font_dirs() -> Vec<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut v = Vec::new();
    if cfg!(target_os = "macos") {
        v.extend(["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"].map(Into::into));
        v.extend(home.map(|h| h.join("Library/Fonts")));
    } else if cfg!(windows) {
        v.extend(std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")));
        v.extend(std::env::var_os("LOCALAPPDATA").map(|l| std::path::PathBuf::from(l).join("Microsoft/Windows/Fonts")));
    } else {
        v.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(Into::into));
        if let Some(h) = home {
            v.push(h.join(".local/share/fonts"));
            v.push(h.join(".fonts"));
        }
    }
    v
}

/// The fonts installed on this computer that DataBug can use, one entry
/// per family (bold and italic files are left out), sorted by name. Reads
/// every font file, so call it off the UI thread.
pub fn system_fonts() -> Vec<SystemFont> {
    fn walk(dir: &std::path::Path, depth: u32, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                if depth < 4 {
                    walk(&path, depth + 1, out);
                }
            } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc")) {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for d in font_dirs() {
        walk(&d, 0, &mut files);
    }
    let mut fonts: Vec<SystemFont> = Vec::new();
    for path in files {
        let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
        let lower = name.to_ascii_lowercase();
        if ["bold", "italic", "oblique", "black", "heavy", "thin", "light", "medium", "semibold", "condensed", "narrow"].iter().any(|w| lower.contains(w)) && !lower.ends_with("regular") {
            continue;
        }
        if fonts.iter().any(|f| f.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Some(mono) = font_is_mono(&bytes) else { continue };
        fonts.push(SystemFont { name, path: path.to_string_lossy().into_owned(), mono });
    }
    fonts.sort_by_key(|f| f.name.to_lowercase());
    fonts
}

/// Whether the font's letters are all one width, or `None` when DataBug
/// can't read it (or it has no Latin letters).
fn font_is_mono(bytes: &[u8]) -> Option<bool> {
    use ab_glyph::{Font, FontRef};
    let f = FontRef::try_from_slice_and_index(bytes, 0).ok()?;
    let width = |c: char| {
        let id = f.glyph_id(c);
        (id.0 != 0).then(|| f.h_advance_unscaled(id))
    };
    let (i, w, a) = (width('i')?, width('W')?, width('a')?);
    Some((i - w).abs() < 0.5 && (a - w).abs() < 0.5)
}

/// Read a font setting into font data: a built-in font's name in egui's
/// font list, or a font file loaded from disk. `Err` says why a file
/// can't be used.
fn load_font(setting: &str) -> Result<Option<(String, Option<FontData>)>, String> {
    let builtin = match setting {
        "" => return Ok(None),
        "builtin:Inter" => Some("inter"),
        "builtin:Ubuntu" => Some("Ubuntu-Light"),
        "builtin:JetBrains Mono" => Some("jbmono"),
        "builtin:Hack" => Some("Hack"),
        _ => None,
    };
    if let Some(name) = builtin {
        return Ok(Some((name.to_string(), None)));
    }
    let bytes = std::fs::read(setting).map_err(|e| format!("Can't read the font {}: {e}", font_label(setting, "")))?;
    if ab_glyph::FontRef::try_from_slice_and_index(&bytes, 0).is_err() {
        return Err(format!("{} isn't a font DataBug can read", font_label(setting, "")));
    }
    Ok(Some((format!("file:{setting}"), Some(FontData::from_owned(bytes)))))
}

/// The bold file next to a font file, if there is one (`Menlo Bold.ttf`,
/// `Foo-Bold.otf`).
fn bold_sibling(path: &str) -> Option<FontData> {
    let p = std::path::Path::new(path);
    let (dir, stem, ext) = (p.parent()?, p.file_stem()?.to_str()?, p.extension()?.to_str()?);
    let base = stem.trim_end_matches("-Regular").trim_end_matches(" Regular");
    for cand in [format!("{base} Bold.{ext}"), format!("{base}-Bold.{ext}"), format!("{base}Bold.{ext}"), format!("{base}-SemiBold.{ext}")] {
        let Ok(bytes) = std::fs::read(dir.join(cand)) else { continue };
        if ab_glyph::FontRef::try_from_slice_and_index(&bytes, 0).is_ok() {
            return Some(FontData::from_owned(bytes));
        }
    }
    None
}

/// Install DataBug's fonts: `ui_font` for the interface and `code_font` for
/// the editor and grid (empty = Inter and JetBrains Mono). A font that
/// can't be loaded falls back to the default; the returned messages say
/// which and why.
pub fn install_fonts(ctx: &egui::Context, ui_font: &str, code_font: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.otf"))));
    fonts.font_data.insert("inter-semibold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.otf"))));
    fonts.font_data.insert("jbmono".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"))));
    let mut load = |setting: &str| match load_font(setting) {
        Ok(Some((name, data))) => {
            if let Some(d) = data {
                fonts.font_data.insert(name.clone(), Arc::new(d));
            }
            Some(name)
        }
        Ok(None) => None,
        Err(e) => {
            errors.push(e);
            None
        }
    };
    let ui = load(ui_font).unwrap_or_else(|| "inter".into());
    let code = load(code_font).unwrap_or_else(|| "jbmono".into());
    // the chosen font first; the rest stay as fallbacks for symbols and emoji
    let front = |list: &mut Vec<String>, name: &str| {
        list.retain(|n| n != name);
        list.insert(0, name.to_string());
    };
    front(fonts.families.get_mut(&FontFamily::Proportional).unwrap(), "inter");
    front(fonts.families.get_mut(&FontFamily::Proportional).unwrap(), &ui);
    front(fonts.families.get_mut(&FontFamily::Monospace).unwrap(), &code);
    // bold: Inter SemiBold for Inter, else the font's own bold file if it
    // has one, else the font itself
    let bold_face = if ui == "inter" {
        "inter-semibold".to_string()
    } else if let Some(d) = ui.strip_prefix("file:").and_then(bold_sibling) {
        fonts.font_data.insert("ui-bold".into(), Arc::new(d));
        "ui-bold".into()
    } else {
        ui.clone()
    };
    let mut bold = vec![bold_face];
    bold.extend(fonts.families[&FontFamily::Proportional].iter().filter(|n| **n != ui).cloned());
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);
    errors
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn apply(ctx: &egui::Context, p: &Palette, dark: bool, code_size: f32) {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.island;
    // dialogs and menus stay solid when an animated theme's panels are see-through
    v.window_fill = p.island.to_opaque();
    // text fields sit slightly inset from panels and dialogs
    v.extreme_bg_color = if dark { p.canvas } else { p.raised };
    v.faint_bg_color = p.grid_alt;
    v.code_bg_color = p.raised;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if dark { 140 } else { 40 }) };
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 30 }) };
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.hyperlink_color = p.accent;
    v.override_text_color = Some(p.text);
    v.striped = true;
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.indent_has_left_vline = false;
    v.collapsing_header_frame = false;

    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.island;
    w.noninteractive.weak_bg_fill = p.island;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = p.raised;
    w.inactive.weak_bg_fill = p.raised;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = p.hover;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = p.selection;
    w.active.weak_bg_fill = p.selection;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open.bg_fill = p.hover;
    w.open.weak_bg_fill = p.hover;
    w.open.corner_radius = r;

    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Heading, bold(18.0)),
            (TextStyle::Monospace, FontId::monospace(code_size)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.button_padding = egui::vec2(9.0, 3.0);
        s.spacing.interact_size = egui::vec2(24.0, 24.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(16);
        s.spacing.indent = 14.0;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        // scroll immediately instead of gliding: snappier lists and grids
        s.scroll_animation = egui::style::ScrollAnimation::none();
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        s.animation_time = 0.08;
    });
}

pub fn connection_color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// Height of single-line text fields in forms.
pub const FIELD_H: f32 = 30.0;
/// Height of text fields in rows of fields (table editor, CSV column mapping).
pub const FIELD_H_COMPACT: f32 = 26.0;

/// Handle `Cmd/Ctrl + A` on a focused `TextEdit`, including non-Latin keyboard
/// layouts where the logical key is not `Key::A` but `physical_key` is.
pub(crate) fn handle_select_all(ui: &egui::Ui, mut out: egui::text_edit::TextEditOutput) -> egui::Response {
    if !out.response.has_focus() {
        return out.response;
    }
    let select_all = ui.input_mut(|i| {
        let mut matched = false;
        i.events.retain(|ev| {
            if let egui::Event::Key { pressed: true, key, physical_key, modifiers, .. } = ev {
                let cmd = (modifiers.command || modifiers.mac_cmd) && !modifiers.alt && !modifiers.shift;
                if cmd && (*key == egui::Key::A || *physical_key == Some(egui::Key::A)) {
                    matched = true;
                    return false;
                }
            }
            true
        });
        matched
    });
    if select_all {
        let end = if out.galley.is_empty() { egui::text::CCursor::new(0) } else { out.galley.end().ccursor };
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
        out.state.store(ui.ctx(), out.response.id);
    }
    out.response
}

/// The one text-field style used everywhere: panel fill, thin border, 6 px
/// corners, accent border while focused, text centred vertically. `width`
/// is the outer width (`f32::INFINITY` fills the row).
pub fn text_field(ui: &mut egui::Ui, p: &Palette, edit: egui::TextEdit<'_>, width: f32, height: f32) -> egui::Response {
    let width = if width.is_finite() { width } else { ui.available_width() };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner = rect.shrink2(egui::vec2(9.0, 1.0));
    // typed text in the text color, the placeholder (hint) in grey: the theme
    // forces every text to one color, which made hints look like values
    let out = ui
        .scope(|ui| {
            ui.visuals_mut().override_text_color = None;
            ui.visuals_mut().widgets.noninteractive.fg_stroke.color = p.faint;
            ui.visuals_mut().widgets.inactive.fg_stroke.color = p.faint;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)), |ui| {
                edit.text_color(p.text).frame(false).margin(Margin::ZERO).vertical_align(egui::Align::Center).desired_width(inner.width()).show(ui)
            })
            .inner
        })
        .inner;
    let r = handle_select_all(ui, out);
    let stroke = if r.has_focus() {
        Stroke::new(1.0_f32, p.accent)
    } else if ui.rect_contains_pointer(rect) && ui.is_enabled() {
        Stroke::new(1.0_f32, p.muted.gamma_multiply(0.6))
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter().set(bg, egui::epaint::RectShape::new(rect, CornerRadius::same(6), p.island, stroke, egui::StrokeKind::Inside));
    r
}

/// An error message the user can copy: the whole text, wrapped, selectable
/// (drag, then Ctrl/⌘ + C), with a small Copy button after it (it reads
/// "Copied" for a moment after a click) and Copy error on right-click.
pub fn error_text(ui: &mut egui::Ui, p: &Palette, text: &str, size: f32) {
    let id = ui.id().with(("error-copied", text));
    let now = ui.input(|i| i.time);
    let shown_copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|t| now - t < 1.5);
    let mut copied = false;
    ui.horizontal_wrapped(|ui| {
        let r = ui.add(egui::Label::new(egui::RichText::new(text).size(size).color(p.danger)).selectable(true));
        r.context_menu(|ui| {
            if ui.button("Copy error").clicked() {
                copied = true;
                ui.close_menu();
            }
        });
        let label = if shown_copied { "Copied" } else { "Copy" };
        let b = ui.add(egui::Button::new(egui::RichText::new(label).size((size - 1.0).max(10.0)).color(p.muted)).small().fill(Color32::TRANSPARENT));
        if b.on_hover_text("Copy the whole error").clicked() {
            copied = true;
        }
    });
    if copied {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|d| d.insert_temp(id, now));
    }
    if shown_copied || copied {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
}

/// A checkbox in the same style as the text fields: a 16 px rounded box
/// (panel fill, thin border), filled with the accent color and a white tick
/// when on, with room between the box and its label.
pub fn checkbox(ui: &mut egui::Ui, p: &Palette, on: &mut bool, label: impl Into<egui::WidgetText>) -> egui::Response {
    let galley = label.into().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let size = egui::vec2(16.0 + 8.0 + galley.size().x, galley.size().y.max(20.0));
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let b = egui::Rect::from_center_size(egui::pos2(rect.left() + 8.0, rect.center().y), egui::vec2(16.0, 16.0));
    let hovered = resp.hovered() && ui.is_enabled();
    if *on {
        ui.painter().rect_filled(b, CornerRadius::same(4), if hovered { p.accent.gamma_multiply(0.85) } else { p.accent });
        let st = Stroke::new(1.8_f32, Color32::WHITE);
        ui.painter().line_segment([b.center() + egui::vec2(-4.0, 0.3), b.center() + egui::vec2(-1.2, 3.0)], st);
        ui.painter().line_segment([b.center() + egui::vec2(-1.2, 3.0), b.center() + egui::vec2(4.2, -3.2)], st);
    } else {
        let stroke = if hovered { Stroke::new(1.0_f32, p.muted) } else { Stroke::new(1.0_f32, p.border) };
        ui.painter().rect(b, CornerRadius::same(4), p.island, stroke, egui::StrokeKind::Inside);
    }
    let color = if ui.is_enabled() { p.text } else { p.faint };
    ui.painter().galley(egui::pos2(b.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_text_field(ctx: &egui::Context, text: &mut String, password: bool, hint: Option<&str>, events: Vec<egui::Event>) -> egui::Id {
        let p = &DARK;
        let mut id = egui::Id::NULL;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 200.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut edit = egui::TextEdit::singleline(text).id_salt("test-field").password(password);
                if let Some(h) = hint {
                    edit = edit.hint_text(h);
                }
                id = text_field(ui, p, edit, 240.0, FIELD_H).id;
            });
        });
        id
    }

    fn selected_range(ctx: &egui::Context, id: egui::Id) -> Option<std::ops::Range<usize>> {
        let r = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
        Some(r.primary.index.min(r.secondary.index)..r.primary.index.max(r.secondary.index))
    }

    #[test]
    fn cmd_a_selects_all_in_text_field() {
        let ctx = egui::Context::default();
        install_fonts(&ctx, "", "");
        let mut text = "postgres://localhost:5432/app".to_string();
        let id = run_text_field(&ctx, &mut text, false, None, vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        run_text_field(&ctx, &mut text, false, None, vec![]);
        assert!(ctx.memory(|m| m.has_focus(id)));

        let ev = egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        run_text_field(&ctx, &mut text, false, None, vec![ev]);
        assert_eq!(selected_range(&ctx, id), Some(0..text.chars().count()));
        assert!(!ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { .. }))), "Cmd+A event should be consumed");
    }

    #[test]
    fn cmd_a_with_physical_key_selects_all_on_non_latin_layout() {
        for password in [false, true] {
            let ctx = egui::Context::default();
            install_fonts(&ctx, "", "");
            let mut text = "super-secret-value".to_string();
            let id = run_text_field(&ctx, &mut text, password, None, vec![]);
            ctx.memory_mut(|m| m.request_focus(id));
            run_text_field(&ctx, &mut text, password, None, vec![]);
            assert!(ctx.memory(|m| m.has_focus(id)));

            // Russian keyboard layout on macOS: logical key is not Key::A, physical_key is Key::A
            let ev = egui::Event::Key {
                key: egui::Key::F,
                physical_key: Some(egui::Key::A),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers { mac_cmd: true, command: true, ..egui::Modifiers::NONE },
            };
            run_text_field(&ctx, &mut text, password, None, vec![ev]);
            assert_eq!(selected_range(&ctx, id), Some(0..text.chars().count()), "password={password}");
        }
    }

    #[test]
    fn cmd_a_on_empty_field_with_hint_keeps_zero_range() {
        let ctx = egui::Context::default();
        install_fonts(&ctx, "", "");
        let mut text = String::new();
        let id = run_text_field(&ctx, &mut text, false, Some("localhost"), vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        run_text_field(&ctx, &mut text, false, Some("localhost"), vec![]);

        let ev = egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        run_text_field(&ctx, &mut text, false, Some("localhost"), vec![ev]);
        assert_eq!(selected_range(&ctx, id), Some(0..0));
    }
}
