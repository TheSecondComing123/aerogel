use gpui::{Pixels, px};

// ponytail: constants until the theme file lands after Phase 5.
pub const BASE: u32 = 0x121820;
/// Alpha of BASE over a see-through window (64%).
pub const VEIL: u32 = 0xa3;
pub const INK: u32 = 0xdce4ec;
pub const QUIET: u32 = 0x8a96a3;
pub const LEAVE: u32 = 0xf08a72;

pub const FONT: &str = ".SF NS";
pub const FONT_FILE: &str = "/System/Library/Fonts/SFNS.ttf";

pub const HEADER: Pixels = px(36.);
pub const BAR: Pixels = px(44.);
pub const GAP: Pixels = px(1.);
