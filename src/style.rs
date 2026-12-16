//! Colours and small drawing helpers shared by all game modes.

use eframe::egui::{Align2, Color32, FontId, Painter, Rect, Vec2};

// Palette: #D60B52 deep pink, #EA4C8C pink, #401134 plum, #FFFFFF white
// (plus darker/lighter shades of the plum for panels and empty slots).
pub const RED: Color32 = Color32::from_rgb(0xD6, 0x0B, 0x52);
pub const PINK: Color32 = Color32::from_rgb(0xEA, 0x4C, 0x8C);
pub const PLUM: Color32 = Color32::from_rgb(0x40, 0x11, 0x34);
pub const BG: Color32 = PLUM;
pub const PANEL: Color32 = Color32::from_rgb(0x2E, 0x0B, 0x25);
pub const TILE: Color32 = Color32::WHITE;
pub const TILE_TEXT: Color32 = PLUM;
pub const SLOT: Color32 = Color32::from_rgb(0x5A, 0x1D, 0x4C);
pub const ACCENT: Color32 = PINK;
pub const MUTED: Color32 = Color32::from_rgb(0xC9, 0xA0, 0xBC);

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" }
}

/// A big letter tile (white with a deep-pink edge underneath), as in the letter row.
pub fn big_tile(painter: &Painter, rect: Rect, letter: Option<char>, fill: Color32) {
    let tile = rect.width();
    painter.rect_filled(rect.translate(Vec2::new(0.0, 4.0)), tile * 0.18, RED);
    painter.rect_filled(rect, tile * 0.18, fill);
    if let Some(c) = letter {
        painter.text(rect.center(), Align2::CENTER_CENTER, crate::game::show(c), FontId::proportional(tile * 0.62), TILE_TEXT);
    }
}

/// A small square letter box, as in the answer slots.
pub fn small_box(painter: &Painter, rect: Rect, letter: Option<(char, Color32)>, fill: Color32) {
    let s = rect.width();
    painter.rect_filled(rect, s * 0.15, fill);
    if let Some((c, col)) = letter {
        painter.text(rect.center(), Align2::CENTER_CENTER, crate::game::show(c), FontId::proportional(s * 0.6), col);
    }
}

/// Size and left edge for a centred row of `n` big tiles in `area`.
pub fn tile_row(area: Rect, n: usize) -> (f32, f32, f32) {
    let n = n.max(1) as f32;
    let tile = ((area.width() - 40.0) / (n * 1.15)).min(90.0).max(30.0);
    let gap = tile * 0.15;
    let row_w = n * tile + (n - 1.0) * gap;
    (tile, gap, area.center().x - row_w / 2.0)
}
