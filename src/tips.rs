//! Tip menu: a list of amounts and what viewers get for them. In OBS only its text shows.

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect};

use crate::style::*;

/// More lines than this can't be read.
pub const MAX_LINES: usize = 40;
/// Up to here the menu is one column.
const ONE_COLUMN: usize = 14;

/// A line that starts with an amount: ("25", "song request"). Otherwise the amount is empty.
fn split(line: &str) -> (&str, &str) {
    match line.split_once(char::is_whitespace) {
        Some((a, rest)) if a.chars().any(|c| c.is_ascii_digit()) && !a.chars().any(char::is_alphabetic) => (a, rest.trim_start()),
        _ => ("", line),
    }
}

/// The menu at the top left of `area`, as large as fits: amounts pink, the rest white.
pub fn draw(p: &Painter, area: Rect, title: &str, items: &[String]) {
    let unit = area.height() / 600.0;
    // Draws a text no wider than `room` and returns its right edge.
    let text = |at: Pos2, align: Align2, t: &str, size: f32, room: f32, c: Color32| {
        let w = p.layout_no_wrap(t.to_string(), FontId::proportional(size), c).size().x;
        let size = if w > room { size * room / w } else { size };
        p.text(at, align, t, FontId::proportional(size), c).right()
    };
    let mut top = area.top();
    let title = title.trim();
    if !title.is_empty() {
        let size = 52.0 * unit;
        text(Pos2::new(area.left(), top + size * 0.6), Align2::LEFT_CENTER, title, size, area.width(), PINK);
        top += size * 1.35;
    }
    let items = &items[..items.len().min(MAX_LINES)];
    let columns = if items.len() > ONE_COLUMN { 2 } else { 1 };
    let rows = items.len().div_ceil(columns).max(1);
    let row_h = ((area.bottom() - top) / rows as f32).min(52.0 * unit);
    let size = row_h * 0.77;
    let gap = 24.0 * unit;
    let col_w = (area.width() - gap * (columns - 1) as f32) / columns as f32;
    for (c, part) in items.chunks(rows).enumerate() {
        let x = area.left() + c as f32 * (col_w + gap);
        // Amounts end at the same place, so the texts line up.
        let amounts = part.iter().map(|l| p.layout_no_wrap(split(l).0.to_string(), FontId::proportional(size), PINK).size().x).fold(0.0, f32::max).min(col_w * 0.4);
        for (i, l) in part.iter().enumerate() {
            let y = top + (i as f32 + 0.5) * row_h;
            let (amount, what) = split(l);
            let mut left = x;
            if !amount.is_empty() {
                text(Pos2::new(x + amounts, y), Align2::RIGHT_CENTER, amount, size, amounts, PINK);
                left = x + amounts + size * 0.45;
            }
            text(Pos2::new(left, y), Align2::LEFT_CENTER, what, size, x + col_w - left, Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Vec2};

    #[test]
    fn amounts() {
        assert_eq!(split("25 song request"), ("25", "song request"));
        assert_eq!(split("€5  dance"), ("€5", "dance"));
        assert_eq!(split("10-20 dare"), ("10-20", "dare"));
        for l in ["Say hi", "25", "2x cookies", "- cookie"] {
            assert_eq!(split(l), ("", l));
        }
    }

    /// Text only, and everything stays inside the picture, also with long and many lines.
    #[test]
    fn only_text_that_fits() {
        let ctx = Context::default();
        for n in [0, 1, 14, 15, 40, 90] {
            let items: Vec<String> = (0..n).map(|i| format!("{} {}", i * 1111, "long words ".repeat(1 + i % 12))).collect();
            let j = crate::stage::picture(&ctx, true, 0.0, |ui| draw(ui.painter(), Rect::from_min_size(Pos2::ZERO, crate::stage::SIZE).shrink(20.0), &"TITLE ".repeat(20), &items));
            let v: serde_json::Value = serde_json::from_str(&j).unwrap();
            let shapes = v["shapes"].as_array().unwrap();
            assert_eq!(shapes.len(), 1 + 2 * n.min(MAX_LINES));
            for s in shapes {
                let f = |i: usize| s[i].as_f64().unwrap() as f32;
                assert_eq!(s[0], "t");
                assert!(f(1) >= 0.0 && f(1) + f(3) <= Vec2::from(crate::stage::SIZE).x && f(2) <= 600.0, "{n}: {s}");
            }
        }
    }
}
