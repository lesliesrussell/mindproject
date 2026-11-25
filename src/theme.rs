//! Design tokens shared by the window and the exporters.

pub const SANS: &str = "Instrument Sans";
pub const MONO: &str = "IBM Plex Mono";

pub const GROUND: u32 = 0xF5F5F2;
pub const INK: u32 = 0x1B1D1F;
pub const MUTED: u32 = 0x55595F;
pub const NEUTRAL_LINE: u32 = 0x6B6E73;
pub const LINE: u32 = 0xDCDCD6;
pub const BOX_LINE: u32 = 0xC9C9C2;
pub const COLUMN_BG: u32 = 0xEBEBE5;
pub const STATUS_BG: u32 = 0xEAEAE5;
pub const WHITE: u32 = 0xFFFFFF;
pub const SHEET: u32 = 0x1B1D1F;
pub const SHEET_TEXT: u32 = 0xD9DAD6;
pub const SHEET_MUTED: u32 = 0xA4A7AB;
pub const SHEET_ROW: u32 = 0x2E3135;
pub const SHEET_LINE: u32 = 0x34373B;
pub const SHEET_MARK: u32 = 0xF2C14E;
pub const HIT_BG: u32 = 0xFCE7A8;
pub const ERR_BG: u32 = 0xFBE9E1;
pub const ERR_LINE: u32 = 0xE8B9A6;
pub const ERR_TEXT: u32 = 0x8A2E0B;
pub const BLUE: u32 = 0x2B5BA8;
pub const ORANGE: u32 = 0xB4540E;
pub const TEAL: u32 = 0x1C7266;
pub const PURPLE: u32 = 0x6A47A3;
pub const BRANCH: [u32; 6] = [BLUE, ORANGE, TEAL, PURPLE, 0x9A3D7A, 0x5B6B1E];

pub fn branch(c: Option<u8>) -> u32 {
    match c {
        Some(i) => BRANCH[i as usize % BRANCH.len()],
        None => NEUTRAL_LINE,
    }
}

/// Bundled fonts (SIL Open Font License, see assets/fonts).
pub static FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/InstrumentSans-400.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-500.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-600.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-700.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf"),
];
