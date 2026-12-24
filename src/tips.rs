//! Tip menu: a list of amounts and what viewers get for them. In OBS only its text shows.

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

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

/// The part of the square picture `full` the menu may use: close to the sides, so it can stand
/// right at the edge of the stream.
pub fn room(full: Rect) -> Rect {
    let k = full.height() / 600.0;
    full.shrink2(Vec2::new(8.0, 20.0) * k)
}

/// The menu at the top of `area`: amounts pink, the rest white. `scale`: the text size, 1 is
/// normal; what doesn't fit is made smaller. `right`: everything ends at the right edge, with the
/// amounts below each other after the texts. Returns the scale that was used.
pub fn draw(p: &Painter, area: Rect, title: &str, items: &[String], scale: f32, right: bool) -> f32 {
    let unit = area.height() / 560.0;
    let width = |t: &str, size: f32| p.layout_no_wrap(t.to_string(), FontId::proportional(size), PINK).size().x;
    // Draws a text no wider than `room`.
    let text = |at: Pos2, align: Align2, t: &str, size: f32, room: f32, c: Color32| {
        let w = width(t, size);
        let size = if w > room { size * room / w } else { size };
        p.text(at, align, t, FontId::proportional(size), c);
    };
    let title = title.trim();
    let title_size = if title.is_empty() { 0.0 } else { 48.0 * unit };
    let items = &items[..items.len().min(MAX_LINES)];
    let columns = if items.len() > ONE_COLUMN { 2 } else { 1 };
    let rows = items.len().div_ceil(columns).max(1);
    let gap = 24.0 * unit;
    let col_w = (area.width() - gap * (columns - 1) as f32) / columns as f32;
    // Row height and text size at a scale.
    let row_at = |k: f32| (area.height() - title_size * 1.35 * k) / rows as f32;
    let normal = row_at(1.0).min(48.0 * unit) * 0.77;
    let amounts_w = |part: &[String], size: f32| part.iter().map(|l| width(split(l).0, size)).fold(0.0, f32::max).min(col_w * 0.4);
    let space = 0.45;
    let fits = |k: f32| {
        let size = normal * k;
        row_at(k) >= size * 1.08
            && (title.is_empty() || width(title, title_size * k) <= area.width())
            && items.chunks(rows).all(|part| {
                let amounts = amounts_w(part, size);
                part.iter().all(|l| {
                    let (amount, what) = split(l);
                    width(what, size) + if amount.is_empty() { 0.0 } else { amounts + size * space } <= col_w
                })
            })
    };
    // Larger than normal only as far as everything still fits.
    let mut k = scale;
    while k > 1.0 && !fits(k) {
        k = (k - 0.05).max(1.0);
    }
    let size = normal * k;
    let row_h = row_at(k).min(size / 0.77);

    // `x` counts from the edge the menu stands at.
    let (dir, near, far) = if right { (-1.0, Align2::RIGHT_CENTER, Align2::RIGHT_CENTER) } else { (1.0, Align2::LEFT_CENTER, Align2::RIGHT_CENTER) };
    let edge = |c: usize| if right { area.right() - (columns - 1 - c) as f32 * (col_w + gap) } else { area.left() + c as f32 * (col_w + gap) };
    let mut top = area.top();
    if !title.is_empty() {
        let size = title_size * k;
        text(Pos2::new(edge(if right { columns - 1 } else { 0 }), top + size * 0.6), near, title, size, area.width(), PINK);
        top += size * 1.35;
    }
    for (c, part) in items.chunks(rows).enumerate() {
        let x = edge(c);
        // Amounts end at the same place, so they and the texts line up.
        let amounts = amounts_w(part, size);
        for (i, l) in part.iter().enumerate() {
            let y = top + (i as f32 + 0.5) * row_h;
            let (amount, what) = split(l);
            let mut used = 0.0;
            if !amount.is_empty() {
                let at = if right { x } else { x + amounts };
                text(Pos2::new(at, y), far, amount, size, amounts, PINK);
                used = amounts + size * space;
            }
            text(Pos2::new(x + dir * used, y), near, what, size, col_w - used, Color32::WHITE);
        }
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;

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
        for (n, scale, right) in [0, 1, 14, 15, 40, 90].into_iter().flat_map(|n| [(n, 0.4, false), (n, 1.0, false), (n, 1.0, true), (n, 2.0, false), (n, 2.0, true)]) {
            let items: Vec<String> = (0..n).map(|i| format!("{} {}", i * 1111, "long words ".repeat(1 + i % 12))).collect();
            let j = crate::stage::picture(&ctx, true, 0.0, |ui| {
                draw(ui.painter(), room(Rect::from_min_size(Pos2::ZERO, crate::stage::SIZE)), &"TITLE ".repeat(20), &items, scale, right);
            });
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

    /// On the right every amount ends at the edge; larger only as far as it fits.
    #[test]
    fn right_edge_and_size() {
        let ctx = Context::default();
        let items: Vec<String> = ["5 hello", "25 song request", "1000 dance"].map(String::from).to_vec();
        let full = Rect::from_min_size(Pos2::ZERO, crate::stage::SIZE);
        let mut used = Vec::new();
        for scale in [0.5, 1.0, 1.5, 9.0] {
            let mut k = 0.0;
            let j = crate::stage::picture(&ctx, true, 1.0, |ui| k = draw(ui.painter(), room(full), "", &items, scale, true));
            let v: serde_json::Value = serde_json::from_str(&j).unwrap();
            for s in v["shapes"].as_array().unwrap().iter().step_by(2) {
                let end = s[1].as_f64().unwrap() + s[3].as_f64().unwrap();
                assert!((end - 592.0).abs() < 3.0, "{s}");
            }
            used.push(k);
        }
        assert_eq!(used[..3], [0.5, 1.0, 1.5]);
        assert!(used[3] > 1.5 && used[3] < 9.0);
    }
}
