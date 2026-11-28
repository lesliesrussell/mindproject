//! Design tokens shared by the window and the exporters: the theme table
//! and the bundled fonts.
//!
//! Each theme maps a published palette onto mind's roles. Text colors that
//! missed WCAG AA (4.5:1) against their background were moved in lightness
//! only (hue kept) until they pass; `tests::every_theme_meets_contrast`
//! keeps it that way.

use std::sync::atomic::{AtomicUsize, Ordering};

pub const SANS: &str = "Instrument Sans";
pub const MONO: &str = "IBM Plex Mono";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Light,
    Dark,
    /// Eye comfort and accessibility: warm low-blue, sepia, high contrast.
    Care,
}

#[derive(Debug)]
pub struct Theme {
    pub name: &'static str,
    pub slug: &'static str,
    pub kind: Kind,
    #[cfg_attr(not(test), allow(dead_code))]
    pub dark: bool,
    /// Canvas background.
    pub ground: u32,
    /// Main text.
    pub ink: u32,
    /// Secondary text (breadcrumbs, hints, captions).
    pub muted: u32,
    /// Hairlines: status border, table rules, note panel border.
    pub line: u32,
    /// Borders of boxes and cards.
    pub box_line: u32,
    /// Board columns, table header band.
    pub column_bg: u32,
    pub status_bg: u32,
    /// Boxes, cards, note panel, text being edited.
    pub surface: u32,
    /// Palette, leader panel and key sheet.
    pub sheet: u32,
    pub sheet_text: u32,
    pub sheet_muted: u32,
    pub sheet_row: u32,
    pub sheet_line: u32,
    /// Matched characters and caret in the palette.
    pub sheet_mark: u32,
    /// Search hits on the map.
    pub hit_bg: u32,
    pub err_bg: u32,
    pub err_line: u32,
    pub err_text: u32,
    /// Branch colors; [0] is also the accent (editing ring, INSERT).
    pub branch: [u32; 6],
}

impl Theme {
    pub fn accent(&self) -> u32 {
        self.branch[0]
    }
    /// Connector color when no branch applies (spines, axes, links).
    pub fn neutral(&self) -> u32 {
        self.muted
    }
}

pub static THEMES: &[Theme] = &[
    Theme { name: "mind Light", slug: "mind-light", kind: Kind::Light, dark: false, ground: 0xF5F5F2, ink: 0x1B1D1F, muted: 0x55595F, line: 0xDCDCD6, box_line: 0xC9C9C2, column_bg: 0xEBEBE5, status_bg: 0xEAEAE5, surface: 0xFFFFFF, sheet: 0x1B1D1F, sheet_text: 0xD9DAD6, sheet_muted: 0xA4A7AB, sheet_row: 0x2E3135, sheet_line: 0x34373B, sheet_mark: 0xF2C14E, hit_bg: 0xFCE7A8, err_bg: 0xFBE9E1, err_line: 0xE8B9A6, err_text: 0x8A2E0B, branch: [0x2B5BA8, 0xAB500D, 0x1C7266, 0x6A47A3, 0x9A3D7A, 0x5B6B1E] },
    Theme { name: "mind Dark", slug: "mind-dark", kind: Kind::Dark, dark: true, ground: 0x1A1C1E, ink: 0xE6E6E1, muted: 0xA3A7AC, line: 0x34373B, box_line: 0x44484D, column_bg: 0x232629, status_bg: 0x141618, surface: 0x2E3236, sheet: 0x0F1112, sheet_text: 0xE6E6E1, sheet_muted: 0xA3A7AC, sheet_row: 0x2A2E32, sheet_line: 0x2E3236, sheet_mark: 0xF2C14E, hit_bg: 0x4A4020, err_bg: 0x3B2019, err_line: 0x6B3424, err_text: 0xF4B19A, branch: [0x7FA7E8, 0xE8995C, 0x5CC2AE, 0xB39AE6, 0xE08AC0, 0xB8C46A] },
    Theme { name: "GitHub Light", slug: "github-light", kind: Kind::Light, dark: false, ground: 0xFFFFFF, ink: 0x1F2328, muted: 0x59636E, line: 0xD1D9E0, box_line: 0xD1D9E0, column_bg: 0xF6F8FA, status_bg: 0xF6F8FA, surface: 0xFFFFFF, sheet: 0x1F2328, sheet_text: 0xF0F6FC, sheet_muted: 0x9198A1, sheet_row: 0x373E47, sheet_line: 0x3D444D, sheet_mark: 0xE3B341, hit_bg: 0xFFF8C5, err_bg: 0xFFEBE9, err_line: 0xFFCECB, err_text: 0xA40E26, branch: [0x0969DA, 0xBC4C00, 0x1A7F37, 0x8250DF, 0xBF3989, 0x7D4E00] },
    Theme { name: "GitHub Dark", slug: "github-dark", kind: Kind::Dark, dark: true, ground: 0x0D1117, ink: 0xF0F6FC, muted: 0x9198A1, line: 0x30363D, box_line: 0x3D444D, column_bg: 0x151B23, status_bg: 0x010409, surface: 0x212830, sheet: 0x010409, sheet_text: 0xF0F6FC, sheet_muted: 0x9198A1, sheet_row: 0x212830, sheet_line: 0x30363D, sheet_mark: 0xE3B341, hit_bg: 0x3B2E00, err_bg: 0x25171C, err_line: 0x5D1F24, err_text: 0xFFA198, branch: [0x4493F8, 0xDB6D28, 0x3FB950, 0xAB7DF8, 0xDB61A2, 0xD29922] },
    Theme { name: "Solarized Light", slug: "solarized-light", kind: Kind::Light, dark: false, ground: 0xFDF6E3, ink: 0x073642, muted: 0x566B72, line: 0xEEE8D5, box_line: 0xD9D2BF, column_bg: 0xEEE8D5, status_bg: 0xEEE8D5, surface: 0xFFFBF0, sheet: 0x002B36, sheet_text: 0xEEE8D5, sheet_muted: 0x93A1A1, sheet_row: 0x073642, sheet_line: 0x0A4250, sheet_mark: 0xB58900, hit_bg: 0xF5E6B0, err_bg: 0xFBE3DA, err_line: 0xE9B9A8, err_text: 0xA12520, branch: [0x1D6CA2, 0xB44214, 0x1D706A, 0x5A5FBD, 0xBC2970, 0x5D6B00] },
    Theme { name: "Solarized Dark", slug: "solarized-dark", kind: Kind::Dark, dark: true, ground: 0x002B36, ink: 0xEEE8D5, muted: 0x9EAAAA, line: 0x073642, box_line: 0x0D4A5A, column_bg: 0x073642, status_bg: 0x00212B, surface: 0x0A4250, sheet: 0x00212B, sheet_text: 0xEEE8D5, sheet_muted: 0x93A1A1, sheet_row: 0x073642, sheet_line: 0x0A4250, sheet_mark: 0xB58900, hit_bg: 0x3D3A10, err_bg: 0x3A1F1D, err_line: 0x6A2A26, err_text: 0xF0A49C, branch: [0x48A0DE, 0xEC7B4C, 0x2CA9A0, 0x9094D3, 0xE175A9, 0x8EA300] },
    Theme { name: "Gruvbox Light", slug: "gruvbox-light", kind: Kind::Light, dark: false, ground: 0xFBF1C7, ink: 0x3C3836, muted: 0x665C54, line: 0xEBDBB2, box_line: 0xD5C4A1, column_bg: 0xF2E5BC, status_bg: 0xEBDBB2, surface: 0xFFF8DA, sheet: 0x282828, sheet_text: 0xEBDBB2, sheet_muted: 0xA89984, sheet_row: 0x3C3836, sheet_line: 0x504945, sheet_mark: 0xFABD2F, hit_bg: 0xF2D88A, err_bg: 0xF9D9C3, err_line: 0xE3A98A, err_text: 0x9D0006, branch: [0x076678, 0xAF3A03, 0x3D7151, 0x8F3F71, 0x9D0006, 0x6B670C] },
    Theme { name: "Gruvbox Dark", slug: "gruvbox-dark", kind: Kind::Dark, dark: true, ground: 0x282828, ink: 0xEBDBB2, muted: 0xAEA08D, line: 0x3C3836, box_line: 0x504945, column_bg: 0x32302F, status_bg: 0x1D2021, surface: 0x3C3836, sheet: 0x1D2021, sheet_text: 0xEBDBB2, sheet_muted: 0xA89984, sheet_row: 0x3C3836, sheet_line: 0x504945, sheet_mark: 0xFABD2F, hit_bg: 0x4D4020, err_bg: 0x3C1F1E, err_line: 0x6A2A28, err_text: 0xFB9A8C, branch: [0x83A598, 0xFE8019, 0x8EC07C, 0xD3869B, 0xFC6857, 0xFABD2F] },
    Theme { name: "Catppuccin Latte", slug: "catppuccin-latte", kind: Kind::Light, dark: false, ground: 0xEFF1F5, ink: 0x4C4F69, muted: 0x5C5F77, line: 0xDCE0E8, box_line: 0xCCD0DA, column_bg: 0xE6E9EF, status_bg: 0xE6E9EF, surface: 0xFFFFFF, sheet: 0x303446, sheet_text: 0xC6D0F5, sheet_muted: 0xA5ADCE, sheet_row: 0x414559, sheet_line: 0x51576D, sheet_mark: 0xE5C890, hit_bg: 0xF6E3B8, err_bg: 0xF7DDE2, err_line: 0xEDB3BF, err_text: 0xB00D32, branch: [0x0B59F4, 0xAF4609, 0x12747A, 0x8534EF, 0xC02B6E, 0x8A5A0B] },
    Theme { name: "Catppuccin Mocha", slug: "catppuccin-mocha", kind: Kind::Dark, dark: true, ground: 0x1E1E2E, ink: 0xCDD6F4, muted: 0xA6ADC8, line: 0x313244, box_line: 0x45475A, column_bg: 0x181825, status_bg: 0x11111B, surface: 0x313244, sheet: 0x11111B, sheet_text: 0xCDD6F4, sheet_muted: 0xA6ADC8, sheet_row: 0x313244, sheet_line: 0x45475A, sheet_mark: 0xF9E2AF, hit_bg: 0x45402E, err_bg: 0x3A2430, err_line: 0x5E3344, err_text: 0xF38BA8, branch: [0x89B4FA, 0xFAB387, 0x94E2D5, 0xCBA6F7, 0xF38BA8, 0xF9E2AF] },
    Theme { name: "One Light", slug: "one-light", kind: Kind::Light, dark: false, ground: 0xFAFAFA, ink: 0x383A42, muted: 0x646772, line: 0xE5E5E6, box_line: 0xD4D4D6, column_bg: 0xF0F0F1, status_bg: 0xEAEAEB, surface: 0xFFFFFF, sheet: 0x282C34, sheet_text: 0xABB2BF, sheet_muted: 0x8D94A1, sheet_row: 0x3A3F4B, sheet_line: 0x3E4451, sheet_mark: 0xE5C07B, hit_bg: 0xFBEBC2, err_bg: 0xFBE3E1, err_line: 0xF0B9B3, err_text: 0xB02A20, branch: [0x1F60F0, 0xA95500, 0x367835, 0xA626A4, 0xCA1243, 0x8A6400] },
    Theme { name: "One Dark", slug: "one-dark", kind: Kind::Dark, dark: true, ground: 0x282C34, ink: 0xABB2BF, muted: 0x9DA5B4, line: 0x3E4451, box_line: 0x4B5263, column_bg: 0x21252B, status_bg: 0x21252B, surface: 0x2C313A, sheet: 0x1E2227, sheet_text: 0xD7DAE0, sheet_muted: 0x9DA5B4, sheet_row: 0x3A3F4B, sheet_line: 0x3E4451, sheet_mark: 0xE5C07B, hit_bg: 0x4A4430, err_bg: 0x3B2328, err_line: 0x66303A, err_text: 0xF0939A, branch: [0x61AFEF, 0xD19A66, 0x98C379, 0xC678DD, 0xE17079, 0xE5C07B] },
    Theme { name: "Rosé Pine Dawn", slug: "rose-pine-dawn", kind: Kind::Light, dark: false, ground: 0xFAF4ED, ink: 0x575279, muted: 0x625E85, line: 0xF2E9E1, box_line: 0xDFDAD9, column_bg: 0xF2E9E1, status_bg: 0xF2E9E1, surface: 0xFFFAF3, sheet: 0x191724, sheet_text: 0xE0DEF4, sheet_muted: 0x908CAA, sheet_row: 0x26233A, sheet_line: 0x403D52, sheet_mark: 0xF6C177, hit_bg: 0xF6E3C4, err_bg: 0xF8E1E2, err_line: 0xE8B6BC, err_text: 0x9A3E58, branch: [0x286983, 0x9B5818, 0x2D717C, 0x6D5A8A, 0xA04A64, 0x816311] },
    Theme { name: "Rosé Pine", slug: "rose-pine", kind: Kind::Dark, dark: true, ground: 0x191724, ink: 0xE0DEF4, muted: 0x908CAA, line: 0x26233A, box_line: 0x403D52, column_bg: 0x1F1D2E, status_bg: 0x12101B, surface: 0x26233A, sheet: 0x12101B, sheet_text: 0xE0DEF4, sheet_muted: 0x908CAA, sheet_row: 0x26233A, sheet_line: 0x403D52, sheet_mark: 0xF6C177, hit_bg: 0x403427, err_bg: 0x35202B, err_line: 0x5B3043, err_text: 0xEB6F92, branch: [0x9CCFD8, 0xF6C177, 0x3E8FB0, 0xC4A7E7, 0xEB6F92, 0xEBBCBA] },
    Theme { name: "Dracula", slug: "dracula", kind: Kind::Dark, dark: true, ground: 0x282A36, ink: 0xF8F8F2, muted: 0xA9ABC4, line: 0x44475A, box_line: 0x52566E, column_bg: 0x21222C, status_bg: 0x191A21, surface: 0x343746, sheet: 0x191A21, sheet_text: 0xF8F8F2, sheet_muted: 0xA9ABC4, sheet_row: 0x44475A, sheet_line: 0x44475A, sheet_mark: 0xF1FA8C, hit_bg: 0x4D4A2A, err_bg: 0x3D2430, err_line: 0x6A2F40, err_text: 0xFF8A8A, branch: [0x8BE9FD, 0xFFB86C, 0x50FA7B, 0xBD93F9, 0xFF79C6, 0xF1FA8C] },
    Theme { name: "Nord", slug: "nord", kind: Kind::Dark, dark: true, ground: 0x2E3440, ink: 0xECEFF4, muted: 0xB4BCCA, line: 0x3B4252, box_line: 0x4C566A, column_bg: 0x3B4252, status_bg: 0x242933, surface: 0x434C5E, sheet: 0x242933, sheet_text: 0xECEFF4, sheet_muted: 0xAEB7C6, sheet_row: 0x434C5E, sheet_line: 0x4C566A, sheet_mark: 0xEBCB8B, hit_bg: 0x4E4A3A, err_bg: 0x45303A, err_line: 0x6A3D46, err_text: 0xE8A0A8, branch: [0x88C0D0, 0xDAA18F, 0xA3BE8C, 0xC4A7BF, 0xE39CA4, 0xEBCB8B] },
    Theme { name: "Tokyo Night", slug: "tokyo-night", kind: Kind::Dark, dark: true, ground: 0x1A1B26, ink: 0xC0CAF5, muted: 0xA9B1D6, line: 0x292E42, box_line: 0x3B4261, column_bg: 0x16161E, status_bg: 0x16161E, surface: 0x24283B, sheet: 0x16161E, sheet_text: 0xC0CAF5, sheet_muted: 0xA9B1D6, sheet_row: 0x292E42, sheet_line: 0x3B4261, sheet_mark: 0xE0AF68, hit_bg: 0x3D3A2A, err_bg: 0x35202A, err_line: 0x5A2E3E, err_text: 0xF7768E, branch: [0x7AA2F7, 0xFF9E64, 0x73DACA, 0xBB9AF7, 0xF7768E, 0xE0AF68] },
    Theme { name: "Monokai", slug: "monokai", kind: Kind::Dark, dark: true, ground: 0x272822, ink: 0xF8F8F2, muted: 0xB0AE9C, line: 0x3E3D32, box_line: 0x49483E, column_bg: 0x1E1F1C, status_bg: 0x1E1F1C, surface: 0x3E3D32, sheet: 0x1E1F1C, sheet_text: 0xF8F8F2, sheet_muted: 0xB0AE9C, sheet_row: 0x3E3D32, sheet_line: 0x49483E, sheet_mark: 0xE6DB74, hit_bg: 0x4A4620, err_bg: 0x3E1F27, err_line: 0x6A2A3A, err_text: 0xFF7AA2, branch: [0x66D9EF, 0xFD971F, 0xA6E22E, 0xAE81FF, 0xFA4989, 0xE6DB74] },
    Theme { name: "Paper", slug: "paper", kind: Kind::Care, dark: false, ground: 0xF4ECD8, ink: 0x3B2F28, muted: 0x66574A, line: 0xE3D7BC, box_line: 0xD3C5A6, column_bg: 0xECE2C9, status_bg: 0xE8DDC2, surface: 0xFBF5E6, sheet: 0x3B2F28, sheet_text: 0xF0E6CF, sheet_muted: 0xC7B79A, sheet_row: 0x4E4036, sheet_line: 0x5A4A3E, sheet_mark: 0xE0B060, hit_bg: 0xF0D99A, err_bg: 0xF4D9C8, err_line: 0xE0B097, err_text: 0x8A3A1A, branch: [0x3F6478, 0x9A4F1E, 0x3F6B4E, 0x6E4E76, 0x8E3F4E, 0x6E6018] },
    Theme { name: "Night Shift", slug: "night-shift", kind: Kind::Care, dark: true, ground: 0x1C1915, ink: 0xE8D9B8, muted: 0xB3A587, line: 0x302A22, box_line: 0x3E362B, column_bg: 0x24201A, status_bg: 0x15120F, surface: 0x302A21, sheet: 0x12100D, sheet_text: 0xE8D9B8, sheet_muted: 0xB3A587, sheet_row: 0x2E281F, sheet_line: 0x3A3227, sheet_mark: 0xE0A050, hit_bg: 0x4A3A1C, err_bg: 0x3A2016, err_line: 0x5E3320, err_text: 0xF0A878, branch: [0xD9A45A, 0xE08A5A, 0xA8B46A, 0xC9A0A0, 0xE0906A, 0xC8B070] },
    Theme { name: "High Contrast", slug: "high-contrast", kind: Kind::Care, dark: false, ground: 0xFFFFFF, ink: 0x000000, muted: 0x333333, line: 0x767676, box_line: 0x000000, column_bg: 0xEFEFEF, status_bg: 0xE8E8E8, surface: 0xFFFFFF, sheet: 0x000000, sheet_text: 0xFFFFFF, sheet_muted: 0xD0D0D0, sheet_row: 0x333333, sheet_line: 0x767676, sheet_mark: 0xFFD500, hit_bg: 0xFFE14D, err_bg: 0xFFE5E5, err_line: 0xB00000, err_text: 0x8A0000, branch: [0x0040B0, 0xA03600, 0x006B3C, 0x6A1B9A, 0xA3004F, 0x5A5A00] },
    Theme { name: "High Contrast Dark", slug: "high-contrast-dark", kind: Kind::Care, dark: true, ground: 0x000000, ink: 0xFFFFFF, muted: 0xD0D0D0, line: 0x8A8A8A, box_line: 0xFFFFFF, column_bg: 0x141414, status_bg: 0x0D0D0D, surface: 0x0D0D0D, sheet: 0x1A1A1A, sheet_text: 0xFFFFFF, sheet_muted: 0xD0D0D0, sheet_row: 0x3A3A3A, sheet_line: 0x8A8A8A, sheet_mark: 0xFFE14D, hit_bg: 0x5C4A00, err_bg: 0x3A0000, err_line: 0xC04040, err_text: 0xFFB3B3, branch: [0x6CB4FF, 0xFFA552, 0x4FE08A, 0xD0A6FF, 0xFF8AC8, 0xFFE14D] },
];

pub const LIGHT_DEFAULT: usize = 0;
pub const DARK_DEFAULT: usize = 1;

static CURRENT: AtomicUsize = AtomicUsize::new(LIGHT_DEFAULT);

/// What the user picked: a theme index, or AUTO to follow the system.
pub const AUTO: usize = usize::MAX;
static CHOICE: AtomicUsize = AtomicUsize::new(AUTO);

pub fn choice() -> usize {
    CHOICE.load(Ordering::Relaxed)
}

pub fn set_choice(c: usize) {
    CHOICE.store(c, Ordering::Relaxed);
}

/// Resolve the choice against the system appearance and make it current.
pub fn apply(system_dark: bool) {
    let c = choice();
    set_current(if c == AUTO {
        if system_dark {
            DARK_DEFAULT
        } else {
            LIGHT_DEFAULT
        }
    } else {
        c
    });
}

pub fn choice_slug() -> &'static str {
    match choice() {
        AUTO => "auto",
        i => THEMES.get(i).map(|t| t.slug).unwrap_or("auto"),
    }
}

/// "auto" or a theme slug/name.
pub fn parse_choice(s: &str) -> Option<usize> {
    if s.trim().eq_ignore_ascii_case("auto") || s.trim().eq_ignore_ascii_case("system") {
        Some(AUTO)
    } else {
        by_slug(s)
    }
}

/// The theme every window is drawn with right now.
pub fn th() -> &'static Theme {
    &THEMES[CURRENT.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

pub fn set_current(i: usize) {
    CURRENT.store(i.min(THEMES.len() - 1), Ordering::Relaxed);
}

pub fn by_slug(slug: &str) -> Option<usize> {
    let s = slug.trim().to_lowercase().replace([' ', '_'], "-").replace('é', "e");
    THEMES.iter().position(|t| t.slug == s || t.name.to_lowercase().replace(' ', "-").replace('é', "e") == s)
}

pub fn branch(c: Option<u8>) -> u32 {
    let t = th();
    match c {
        Some(i) => t.branch[i as usize % t.branch.len()],
        None => t.neutral(),
    }
}

// ---- node style ---------------------------------------------------------------

/// How nodes are drawn, app-wide (like the theme). `Classic` keeps each map
/// type's own look; the others restyle the nodes of the node-based types.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NodeStyle {
    Classic,
    Boxes,
    Pills,
    Bubbles,
    Underline,
    TextOnly,
    Cartoon,
    Sketch,
}

impl NodeStyle {
    pub const ALL: [NodeStyle; 8] =
        [NodeStyle::Classic, NodeStyle::Boxes, NodeStyle::Pills, NodeStyle::Bubbles, NodeStyle::Underline, NodeStyle::TextOnly, NodeStyle::Cartoon, NodeStyle::Sketch];
    pub fn slug(self) -> &'static str {
        match self {
            NodeStyle::Classic => "classic",
            NodeStyle::Boxes => "boxes",
            NodeStyle::Pills => "pills",
            NodeStyle::Bubbles => "bubbles",
            NodeStyle::Underline => "underline",
            NodeStyle::TextOnly => "text",
            NodeStyle::Cartoon => "cartoon",
            NodeStyle::Sketch => "sketch",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            NodeStyle::Classic => "Classic",
            NodeStyle::Boxes => "Boxes",
            NodeStyle::Pills => "Pills",
            NodeStyle::Bubbles => "Bubbles",
            NodeStyle::Underline => "Underline",
            NodeStyle::TextOnly => "Text only",
            NodeStyle::Cartoon => "Cartoon",
            NodeStyle::Sketch => "Hand-drawn",
        }
    }
    /// Slug, name, or a common alias, any case.
    pub fn parse(s: &str) -> Option<NodeStyle> {
        let k: String = s.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let alias = match k.as_str() {
            "box" | "boxed" => "boxes",
            "pill" | "capsule" | "capsules" => "pills",
            "bubble" | "ellipse" | "ellipses" | "oval" | "ovals" => "bubbles",
            "underlined" | "line" => "underline",
            "textonly" | "plain" | "none" | "minimal" => "text",
            "comic" | "toon" => "cartoon",
            "handdrawn" | "hand" | "sketchy" | "drawn" => "sketch",
            other => other,
        };
        NodeStyle::ALL.into_iter().find(|n| n.slug() == alias)
    }
    /// Font family for all map text in this style.
    pub fn font(self) -> &'static str {
        match self {
            NodeStyle::Sketch => HAND,
            _ => SANS,
        }
    }
    /// Connector widths are multiplied by this.
    pub fn edge_scale(self) -> f32 {
        match self {
            NodeStyle::Cartoon => 1.6,
            _ => 1.0,
        }
    }
}

#[cfg(not(test))]
static NODE_STYLE: AtomicUsize = AtomicUsize::new(0);

// Tests run in parallel threads; each sees only the style it set itself.
#[cfg(test)]
thread_local! {
    static NODE_STYLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn node_style() -> NodeStyle {
    #[cfg(not(test))]
    let i = NODE_STYLE.load(Ordering::Relaxed);
    #[cfg(test)]
    let i = NODE_STYLE.with(|c| c.get());
    NodeStyle::ALL[i.min(NodeStyle::ALL.len() - 1)]
}

pub fn set_node_style(s: NodeStyle) {
    let i = NodeStyle::ALL.iter().position(|n| *n == s).unwrap_or(0);
    #[cfg(not(test))]
    NODE_STYLE.store(i, Ordering::Relaxed);
    #[cfg(test)]
    NODE_STYLE.with(|c| c.set(i));
}

// ---- view settings ---------------------------------------------------------------

static FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Focus mode: the selected branch stays lit and the rest of the map fades.
pub fn focus_mode() -> bool {
    FOCUS.load(Ordering::Relaxed)
}
pub fn set_focus_mode(on: bool) {
    FOCUS.store(on, Ordering::Relaxed);
}
/// Animated camera and node movement (off: everything jumps).
pub fn motion() -> bool {
    MOTION.load(Ordering::Relaxed)
}
pub fn set_motion(on: bool) {
    MOTION.store(on, Ordering::Relaxed);
}

/// Handwriting face used by the Hand-drawn style.
pub const HAND: &str = "Patrick Hand";

/// Bundled fonts (SIL Open Font License, see assets/fonts).
pub static FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/InstrumentSans-400.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-500.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-600.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-700.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf"),
    include_bytes!("../assets/fonts/PatrickHand-Regular.ttf"),
    // Italics for *emphasis* in notes: macOS will not slant a font that has
    // none. Kept last because export.rs picks fonts above by index.
    include_bytes!("../assets/fonts/InstrumentSans-400-Italic.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-600-Italic.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-700-Italic.ttf"),
];

/// Tests that change the global theme hold this so they do not interleave.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(c: u32) -> f64 {
        let ch = |v: u32| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch((c >> 16) & 0xFF) + 0.7152 * ch((c >> 8) & 0xFF) + 0.0722 * ch(c & 0xFF)
    }
    fn ratio(a: u32, b: u32) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_theme_meets_contrast() {
        let mut fails = vec![];
        for t in THEMES {
            let pairs = [
                ("ink/ground", t.ink, t.ground),
                ("ink/surface", t.ink, t.surface),
                ("ink/status", t.ink, t.status_bg),
                ("ink/column", t.ink, t.column_bg),
                ("ink/hit", t.ink, t.hit_bg),
                ("muted/ground", t.muted, t.ground),
                ("muted/status", t.muted, t.status_bg),
                ("muted/surface", t.muted, t.surface),
                ("sheet text", t.sheet_text, t.sheet),
                ("sheet text/row", t.sheet_text, t.sheet_row),
                ("sheet muted", t.sheet_muted, t.sheet),
                ("sheet mark", t.sheet_mark, t.sheet),
                ("error", t.err_text, t.err_bg),
                // Mode pills draw ground-colored text on these.
                ("pill normal", t.ground, t.ink),
            ];
            for (what, a, b) in pairs {
                if ratio(a, b) < 4.5 {
                    fails.push(format!("{}: {what} {:.2}", t.name, ratio(a, b)));
                }
            }
            for (i, c) in t.branch.iter().enumerate() {
                for (what, bg) in [("ground", t.ground), ("column", t.column_bg)] {
                    if ratio(*c, bg) < 4.5 {
                        fails.push(format!("{}: branch {i} on {what} {:.2}", t.name, ratio(*c, bg)));
                    }
                }
            }
        }
        assert!(fails.is_empty(), "{fails:#?}");
    }

    #[test]
    fn node_style_names() {
        for n in NodeStyle::ALL {
            assert_eq!(NodeStyle::parse(n.slug()), Some(n));
            assert_eq!(NodeStyle::parse(n.name()), Some(n));
        }
        assert_eq!(NodeStyle::parse("hand drawn"), Some(NodeStyle::Sketch));
        assert_eq!(NodeStyle::parse("Ellipse"), Some(NodeStyle::Bubbles));
        assert_eq!(NodeStyle::parse("nope"), None);
    }

    #[test]
    fn auto_follows_system() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_choice(AUTO);
        apply(true);
        assert!(th().dark);
        apply(false);
        assert!(!th().dark);
        set_choice(by_slug("nord").unwrap());
        apply(false);
        assert_eq!(th().name, "Nord");
        set_choice(AUTO);
        apply(false);
    }

    #[test]
    fn slugs_unique_and_lookup() {
        let mut s: Vec<&str> = THEMES.iter().map(|t| t.slug).collect();
        s.sort();
        s.dedup();
        assert_eq!(s.len(), THEMES.len());
        assert_eq!(by_slug("Rosé Pine Dawn").map(|i| THEMES[i].slug), Some("rose-pine-dawn"));
        assert_eq!(by_slug("nord").map(|i| THEMES[i].name), Some("Nord"));
        assert!(by_slug("nope").is_none());
        assert!(!THEMES[LIGHT_DEFAULT].dark && THEMES[DARK_DEFAULT].dark);
    }
}
