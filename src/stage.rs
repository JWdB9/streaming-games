//! Draws a word game for OBS: the same drawing code as in the window, run in a hidden egui of
//! its own at a fixed size, and turned into a short list of boxes and texts for the web page.
//! So OBS shows the same as the program, whatever the size of the window, and also while it is
//! minimized.

use eframe::egui::{self, Color32, Rangef, Shape, StrokeKind, Vec2, emath::TSTransform, layers::ShapeIdx};
use serde_json::{Value, json};

/// A square, so the wheel fills it too. A source of another shape or size works as well.
pub const SIZE: Vec2 = Vec2::new(600.0, 600.0);

/// Runs `draw` and returns the picture as JSON. `edge`: light texts get a dark edge, for when
/// there is no background behind them. `side`: where it goes in a source of another shape, from
/// 0 (left) to 1 (right).
pub fn picture(ctx: &egui::Context, edge: bool, side: f32, draw: impl FnMut(&mut egui::Ui)) -> String {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)), ..Default::default() };
    let out = ctx.run_ui(input, draw);
    let mut list = Vec::new();
    for s in out.shapes {
        add(&s.shape, &mut list);
    }
    json!({ "scene": "game", "w": SIZE.x, "h": SIZE.y, "edge": edge, "side": side, "shapes": list }).to_string()
}

/// A picture with nothing on it.
pub fn empty() -> String {
    json!({ "scene": "game", "w": SIZE.x, "h": SIZE.y, "shapes": [] }).to_string()
}

/// What was drawn on `ui`'s layer from shape `from` on: how far it reaches from left to right.
/// Messages (texts in the middle, `center`) don't count: `shift` can move them on their own.
pub fn reach(ui: &egui::Ui, from: ShapeIdx, center: f32) -> Rangef {
    let mut x = Rangef::NOTHING;
    ui.ctx().graphics(|g| {
        for s in g.get(ui.layer_id()).into_iter().flat_map(|l| l.all_entries()).skip(from.0) {
            let b = s.shape.visual_bounding_rect();
            if !b.is_finite() || b.width() <= 0.0 {
                continue;
            }
            if !(matches!(s.shape, Shape::Text(_)) && (b.center().x - center).abs() < 2.0) {
                x = Rangef::new(x.min.min(b.left()), x.max.max(b.right()));
            }
        }
    });
    x
}

/// Moves the same shapes sideways by `by`; messages are then kept inside `room`.
pub fn shift(ui: &egui::Ui, from: ShapeIdx, center: f32, by: f32, room: Rangef) {
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        for i in from.0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(i), |s| {
                let b = s.shape.visual_bounding_rect();
                let mut by = by;
                if matches!(s.shape, Shape::Text(_)) && (b.center().x - center).abs() < 2.0 {
                    by += (room.min - b.left() - by).max(0.0);
                    by -= (b.right() + by - room.max).max(0.0);
                }
                s.shape.transform(TSTransform::from_translation(Vec2::new(by, 0.0)));
            });
        }
    });
}

fn css(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

fn round(v: f32) -> f64 {
    (v as f64 * 10.0).round() / 10.0
}

/// The games draw only boxes and texts. Boxes: ["r", x, y, w, h, corner, fill, line width, line
/// colour]; texts: ["t", x, baseline y, width, size, colour, text].
fn add(s: &Shape, list: &mut Vec<Value>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|s| add(s, list)),
        Shape::Rect(r) => {
            let inset = match r.stroke_kind {
                StrokeKind::Inside => r.stroke.width / 2.0,
                StrokeKind::Middle => 0.0,
                StrokeKind::Outside => -r.stroke.width / 2.0,
            };
            let b = if r.stroke.width > 0.0 { r.rect.shrink(inset) } else { r.rect };
            list.push(json!(["r", round(b.left()), round(b.top()), round(b.width()), round(b.height()), r.corner_radius.nw, css(r.fill), round(r.stroke.width), css(r.stroke.color)]));
        }
        Shape::Text(t) => {
            let Some(f) = t.galley.job.sections.first().map(|s| &s.format) else { return };
            for row in &t.galley.rows {
                // The colour as painted: a see-through painter changes it only here.
                let v = &row.visuals;
                let painted = v.mesh.vertices.get(v.glyph_vertex_range.start).map_or(f.color, |v| v.color);
                let c = t.override_text_color.unwrap_or(if painted == Color32::PLACEHOLDER { t.fallback_color } else { painted });
                let c = c.gamma_multiply(t.opacity_factor);
                let Some(g) = row.glyphs.first() else { continue };
                let text: String = row.glyphs.iter().map(|g| g.chr).collect();
                let at = t.pos + row.pos.to_vec2() + g.pos.to_vec2();
                list.push(json!(["t", round(at.x), round(at.y), round(row.size.x), round(f.font_id.size), css(c), text]));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Align2, FontId, Pos2, Rect};

    #[test]
    fn boxes_and_texts() {
        let ctx = egui::Context::default();
        let j = picture(&ctx, false, 0.5, |ui| {
            ui.painter().rect_filled(Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(30.0, 40.0)), 5.0, Color32::RED);
            let mut p = ui.painter().clone();
            p.set_opacity(0.5);
            p.text(Pos2::new(100.0, 100.0), Align2::LEFT_TOP, "Ñandú", FontId::proportional(20.0), Color32::WHITE);
        });
        let v: Value = serde_json::from_str(&j).unwrap();
        let s = v["shapes"].as_array().unwrap();
        assert_eq!(s[0], json!(["r", 10.0, 20.0, 30.0, 40.0, 5, "#FF0000FF", 0.0, "#00000000"]));
        assert_eq!((s[1][0].as_str(), s[1][6].as_str(), s[1][4].as_f64()), (Some("t"), Some("Ñandú"), Some(20.0)));
        assert!(s[1][1].as_f64().unwrap() >= 99.0 && s[1][2].as_f64().unwrap() > 105.0, "baseline below the top: {}", s[1]);
        assert!(s[1][5].as_str().unwrap().ends_with("80") || s[1][5].as_str().unwrap().ends_with("7F"), "half see-through: {}", s[1]);
    }
}
