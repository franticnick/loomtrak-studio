//! Shared VGA-style palette constants, logical dimensions, and text clipping helper
//! (retained from the retired 960x540 software framebuffer).

pub const SCREEN_W: usize = 960;
pub const SCREEN_H: usize = 540;

/// Classic VGA 16-colour palette used by FastTracker II's interface.
pub const PALETTE: [u32; 16] = [
    0x000000, // 0 black
    0x0000AA, // 1 blue
    0x00AA00, // 2 green
    0x00AAAA, // 3 cyan
    0xAA0000, // 4 red
    0xAA00AA, // 5 magenta
    0xAA5500, // 6 brown
    0xAAAAAA, // 7 light gray
    0x555555, // 8 dark gray
    0x5555FF, // 9 light blue
    0x55FF55, // 10 light green
    0x55FFFF, // 11 light cyan
    0xFF5555, // 12 light red
    0xFF55FF, // 13 light magenta
    0xFFFF55, // 14 yellow
    0xFFFFFF, // 15 white
];

pub const BLACK: u32 = PALETTE[0];
pub const BLUE: u32 = PALETTE[1];
pub const GREEN: u32 = PALETTE[2];
pub const CYAN: u32 = PALETTE[3];
pub const RED: u32 = PALETTE[4];
pub const MAGENTA: u32 = PALETTE[5];
pub const BROWN: u32 = PALETTE[6];
pub const LGRAY: u32 = PALETTE[7];
pub const DGRAY: u32 = PALETTE[8];
pub const LBLUE: u32 = PALETTE[9];
pub const LGREEN: u32 = PALETTE[10];
pub const LCYAN: u32 = PALETTE[11];
pub const LRED: u32 = PALETTE[12];
pub const LMAGENTA: u32 = PALETTE[13];
pub const YELLOW: u32 = PALETTE[14];
pub const WHITE: u32 = PALETTE[15];

// Extended shades for selection, scope grids and panels.
pub const PANEL_BG: u32 = 0x000018;
pub const PANEL_BG2: u32 = 0x000828;
pub const PANEL_HEAD: u32 = 0x0000AA;
pub const PANEL_LINE: u32 = 0x0000AA;
pub const PANEL_LINE_DIM: u32 = 0x202060;
pub const CURSOR_BG: u32 = 0x0044AA;
pub const CURSOR_BG2: u32 = 0x003388;
pub const PLAY_BG: u32 = 0x770000;
/// Soft translucent-looking tint for the whole pattern play row.
pub const PLAY_ROW_BG: u32 = 0x351414;
pub const SELECT_BG: u32 = 0x0000AA;
pub const DIM_BG: u32 = 0x111122;
pub const GRID: u32 = 0x333344;
pub const SCOPE_BG: u32 = 0x000010;

/// Truncate a string to at most `n` Unicode scalar values.
pub fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
