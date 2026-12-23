//! Spin wheel: a separate see-through window that shows only the wheel, always on top.
//! Started with a keyboard shortcut that works in every program, by the streamer's `!spin`
//! in chat, or by clicking the middle of the wheel.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, ViewportCommand};

use crate::game::Rng;
use crate::style::*;

pub const MIN_SIZE: f32 = 200.0;
pub const MAX_SIZE: f32 = 1000.0;
/// More slices than this can't be read.
pub const MAX_ITEMS: usize = 60;
/// How long the winner stays on the wheel.
const WINNER_SECS: u64 = 8;

pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("spin_wheel")
}

struct Spin {
    start: Instant,
    secs: f32,
    from: f32,
    to: f32,
}

pub struct Wheel {
    pub items: Vec<String>,
    pub shown: bool,
    pub green: bool,
    /// Big SPIN button under the wheel.
    pub button: bool,
    /// Bright colours instead of the program's pink and plum.
    pub colorful: bool,
    /// Side of the OBS picture the wheel is on, from 0 (left) to 1 (right).
    pub side: f32,
    pub size: f32,
    /// Where the window is on the screen (seen by the window itself).
    pub pos: Option<Pos2>,
    /// Set when the wheel stops; the program takes it to remove the winner.
    pub finished: Option<String>,
    /// Click on the middle of the wheel or its menu: the program starts the spin.
    pub spin_asked: bool,
    /// "Open program" in the wheel's menu: bring the main window back.
    pub open_asked: bool,
    /// Window handle, once found; used to keep Windows' own frame off.
    hwnd: usize,
    /// Window size in pixels that the shape was cut for.
    cut: (i32, i32),
    winner: Option<(String, Instant)>,
    angle: f32,
    spin: Option<Spin>,
}

/// See `Wheel::mark`.
pub type Mark = (Vec<String>, Option<(Instant, u32)>, Option<String>, u32, bool, u32);

pub type Shared = Arc<Mutex<Wheel>>;

pub fn lock(w: &Shared) -> MutexGuard<'_, Wheel> {
    w.lock().unwrap_or_else(|e| e.into_inner())
}

/// One item per line; empty lines are skipped.
pub fn parse_items(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).take(MAX_ITEMS).map(str::to_string).collect()
}

/// `items` without the ones already won (each win takes away one line).
pub fn without(items: &[String], won: &[String]) -> Vec<String> {
    let mut left = items.to_vec();
    for w in won {
        if let Some(i) = left.iter().position(|x| x == w) {
            left.remove(i);
        }
    }
    left
}

impl Wheel {
    pub fn new(size: f32) -> Wheel {
        Wheel { items: Vec::new(), shown: false, green: false, button: true, colorful: false, side: 0.0, size, pos: None, finished: None, spin_asked: false, open_asked: false, hwnd: 0, cut: (0, 0), winner: None, angle: 0.0, spin: None }
    }

    /// The window: a square for the wheel, plus a strip for the SPIN button.
    fn window_size(&self) -> Vec2 {
        Vec2::new(self.size, if self.button { (self.size * 1.2).round() } else { self.size })
    }

    /// The items can't change while it spins or while it shows the winner.
    pub fn busy(&self) -> bool {
        self.spin.is_some() || self.winner.is_some()
    }

    pub fn spinning(&self) -> bool {
        self.spin.is_some()
    }

    pub fn clear_winner(&mut self) {
        self.winner = None;
    }

    pub fn start(&mut self, rng: &mut Rng, secs: f32) -> bool {
        if self.spinning() || self.items.is_empty() {
            return false;
        }
        self.winner = None;
        let slice = TAU / self.items.len() as f32;
        let pick = rng.below(self.items.len());
        // Stop somewhere inside the slice, not on its edge.
        let inside = 0.1 + 0.8 * rng.below(1000) as f32 / 1000.0;
        let from = self.angle.rem_euclid(TAU);
        let to = TAU * (2.0 + (secs * 1.2).round()) - (pick as f32 + inside) * slice;
        self.spin = Some(Spin { start: Instant::now(), secs: secs.max(0.1), from, to });
        true
    }

    /// Slice under the pointer at the top.
    fn index(&self) -> usize {
        let n = self.items.len().max(1);
        (((-self.angle).rem_euclid(TAU) / (TAU / n as f32)) as usize).min(n - 1)
    }

    /// Moves the wheel on; called by the wheel window and by the program.
    pub fn update(&mut self, now: Instant) {
        if let Some(s) = &self.spin {
            let t = (now.saturating_duration_since(s.start).as_secs_f32() / s.secs).min(1.0);
            self.angle = s.from + (s.to - s.from) * (1.0 - (1.0 - t).powi(4));
            if t >= 1.0 {
                self.spin = None;
                self.angle = self.angle.rem_euclid(TAU);
                if let Some(w) = self.items.get(self.index()).cloned() {
                    self.finished = Some(w.clone());
                    self.winner = Some((w, now));
                }
            }
        }
        if self.winner.as_ref().is_some_and(|w| now.saturating_duration_since(w.1) > Duration::from_secs(WINNER_SECS)) {
            self.winner = None;
        }
    }

    /// Changes whenever the OBS page needs to hear something new.
    pub fn mark(&self) -> Mark {
        let spin = self.spin.as_ref().map(|s| (s.start, s.to.to_bits()));
        let angle = if spin.is_some() { 0 } else { self.angle.to_bits() };
        (self.items.clone(), spin, self.winner.as_ref().map(|w| w.0.clone()), angle, self.colorful, self.side.to_bits())
    }

    /// What the OBS page draws.
    pub fn json(&self) -> String {
        let spin = self.spin.as_ref().map(|s| serde_json::json!({ "from": s.from, "to": s.to, "secs": s.secs, "elapsed": s.start.elapsed().as_secs_f32() }));
        let n = self.items.len();
        let colors: Vec<[String; 2]> = (0..n).map(|i| slice_colors(i, n, self.colorful)).map(|(c, t)| [hex(c), hex(t)]).collect();
        serde_json::json!({ "scene": "wheel", "side": self.side, "items": self.items, "colors": colors, "angle": self.angle, "spin": spin, "winner": self.winner.as_ref().map(|w| &w.0) }).to_string()
    }

    pub fn status(&self) -> String {
        match &self.winner {
            _ if self.spinning() => "Spinning…".into(),
            Some((w, _)) => format!("Winner: {w}"),
            None => match self.items.len() {
                0 => "No items on the wheel".into(),
                1 => "1 item on the wheel".into(),
                n => format!("{n} items on the wheel"),
            },
        }
    }
}

/// Bright colours for the "Colourful" wheel: red, orange, yellow, green, teal, blue, purple, pink.
const RAINBOW: [Color32; 8] = [
    Color32::from_rgb(0xE5, 0x39, 0x35),
    Color32::from_rgb(0xFB, 0x8C, 0x00),
    Color32::from_rgb(0xFD, 0xD8, 0x35),
    Color32::from_rgb(0x2E, 0x9B, 0x47),
    Color32::from_rgb(0x00, 0xA5, 0xBC),
    Color32::from_rgb(0x1E, 0x6F, 0xE0),
    Color32::from_rgb(0x8E, 0x24, 0xAA),
    Color32::from_rgb(0xEC, 0x40, 0x9A),
];

/// Colours of slice `i` of `n` and of its text; never the same slice colour next to each other.
fn slice_colors(i: usize, n: usize, colorful: bool) -> (Color32, Color32) {
    let palette: &[Color32] = if colorful { &RAINBOW } else { &[RED, PLUM, PINK, SLOT] };
    let len = palette.len();
    // The last slice touches the first one.
    let c = palette[if n > 1 && i == n - 1 && i % len == 0 { len / 2 - 1 } else { i % len }];
    let light = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32 > 150.0;
    (c, if light { PLUM } else { Color32::WHITE })
}

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// Keeps the wheel window going. Call on every pass of the main window.
pub fn show_window(ctx: &egui::Context, wheel: &Shared, first_pos: Option<[f32; 2]>) {
    let (size, shown) = {
        let w = lock(wheel);
        (w.window_size(), w.shown)
    };
    let mut b = egui::ViewportBuilder::default()
        .with_title("Spin Wheel")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_active(false)
        .with_visible(shown)
        .with_inner_size(size);
    if let Some(p) = first_pos {
        b = b.with_position(p);
    }
    let wheel = wheel.clone();
    ctx.show_viewport_deferred(viewport_id(), b, move |ui, _| window_ui(ui, &wheel));
}

/// This program's own wheel window; 0 if it isn't there yet.
fn find_window() -> usize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    let none = std::ptr::null_mut();
    let title: Vec<u16> = "Spin Wheel\0".encode_utf16().collect();
    let mut hwnd = none;
    loop {
        hwnd = unsafe { FindWindowExW(none, hwnd, std::ptr::null(), title.as_ptr()) };
        let mut pid = 0;
        if !hwnd.is_null() {
            unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        }
        if hwnd.is_null() || pid == std::process::id() {
            return hwnd as usize;
        }
    }
}

/// Even without a title bar Windows draws a thin border and a shadow, which shows as a faint
/// box around the wheel. Switches those off, and cuts off the top pixel row, where the window
/// library leaves a line. Does something only when the window is new or has another size.
fn no_frame(hwnd: usize, cut: &mut (i32, i32)) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    if hwnd == 0 {
        return;
    }
    let h = hwnd as *mut std::ffi::c_void;
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 {
            return;
        }
        let size = (r.right - r.left, r.bottom - r.top);
        if size == *cut {
            return;
        }
        *cut = size;
        // No border colour, square corners, no window frame drawing (that is the shadow).
        for (attr, value) in [(DWMWA_BORDER_COLOR, 0xFFFF_FFFEu32), (DWMWA_WINDOW_CORNER_PREFERENCE, 1), (DWMWA_NCRENDERING_POLICY, 1)] {
            DwmSetWindowAttribute(h, attr as u32 as _, &value as *const u32 as *const _, 4);
        }
        // Windows owns the region after this call.
        SetWindowRgn(h, CreateRectRgn(0, 1, size.0, size.1), 1);
    }
}

fn window_ui(ui: &mut egui::Ui, wheel: &Shared) {
    let ctx = ui.ctx().clone();
    let mut w = lock(wheel);
    if w.hwnd == 0 {
        w.hwnd = find_window();
    }
    let hwnd = w.hwnd;
    no_frame(hwnd, &mut w.cut);
    w.update(Instant::now());
    let (outer, closing) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().close_requested()));
    if w.shown && let Some(r) = outer {
        w.pos = Some(r.min);
    }
    let window = ctx.content_rect();
    let area = Rect::from_min_size(window.min, Vec2::splat(window.width()));
    let resp = ui.interact(window, egui::Id::unique("wheel_area"), Sense::click_and_drag());
    let hub = area.width() * 0.08;
    let on_hub = resp.interact_pointer_pos().is_some_and(|p| p.distance(area.center()) <= hub);
    let mut hide = closing;
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let mut tell = false;
    if resp.clicked() && on_hub {
        w.spin_asked = true;
        tell = true;
    }
    let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
    if resp.hovered() && scroll != 0.0 {
        w.size = (w.size + scroll * 0.5).clamp(MIN_SIZE, MAX_SIZE).round();
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(w.window_size()));
        tell = true;
    }
    resp.context_menu(|ui| {
        if ui.button("Spin").clicked() {
            w.spin_asked = true;
            tell = true;
            ui.close();
        }
        if ui.button("Open program").clicked() {
            w.open_asked = true;
            tell = true;
            ui.close();
        }
        if ui.button("Hide wheel").clicked() {
            hide = true;
            ui.close();
        }
    });
    if hide {
        w.shown = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        tell = true;
    }
    if w.green {
        ui.painter().rect_filled(window, 0.0, Color32::from_rgb(0, 255, 0));
    }
    draw(ui.painter(), area, &w);
    if w.button {
        if spin_button(ui, area, &w) {
            w.spin_asked = true;
            tell = true;
        }
    }
    if w.spinning() {
        ctx.request_repaint();
    } else if w.winner.is_some() {
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    drop(w);
    if tell {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

/// Big SPIN button in the strip under the wheel; true when clicked.
fn spin_button(ui: &egui::Ui, area: Rect, w: &Wheel) -> bool {
    let s = area.width();
    let rect = Rect::from_center_size(Pos2::new(area.center().x, area.bottom() + s * 0.095), Vec2::new(s * 0.5, s * 0.15));
    let b = ui.interact(rect, egui::Id::unique(("wheel_button", ui.ctx().viewport_id())), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let can = !w.spinning() && !w.items.is_empty();
    let fill = if !can { SLOT } else if b.hovered() { PINK } else { RED };
    let p = ui.painter();
    p.rect(rect, s * 0.04, fill, Stroke::new(s * 0.01, Color32::WHITE), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, "SPIN", FontId::proportional(s * 0.09), if can { Color32::WHITE } else { MUTED });
    b.clicked() && can
}

/// The wheel in the main window, for when it has no window of its own on the screen.
pub fn board(ui: &mut egui::Ui, wheel: &Shared) {
    let space = ui.available_rect_before_wrap();
    let mut w = lock(wheel);
    w.update(Instant::now());
    if w.shown {
        ui.painter().text(space.center(), Align2::CENTER_CENTER, "The wheel is on your screen in its own window", FontId::proportional(22.0), MUTED);
        return;
    }
    let size = (space.height() / 1.2).min(space.width()).max(100.0);
    let area = Rect::from_min_size(Pos2::new(space.center().x - size / 2.0, space.top()), Vec2::splat(size));
    draw(ui.painter(), area, &w);
    if spin_button(ui, area, &w) {
        w.spin_asked = true;
        ui.ctx().request_repaint();
    }
    if w.spinning() {
        ui.ctx().request_repaint();
    }
}

fn draw(p: &egui::Painter, area: Rect, w: &Wheel) {
    let c = area.center();
    let r = area.width().min(area.height()) / 2.0 - 6.0;
    let rim = r * 0.045;
    let r_in = r - rim;
    let n = w.items.len();
    // Screen direction of an angle measured clockwise from the top.
    let dir = |a: f32| Vec2::angled(a - FRAC_PI_2);

    p.circle_filled(c, r, Color32::WHITE);
    if n == 0 {
        p.circle_filled(c, r_in, PLUM);
        p.text(c + Vec2::new(0.0, r * 0.4), Align2::CENTER_CENTER, "No items", FontId::proportional(r * 0.14), Color32::WHITE);
    } else if n == 1 {
        p.circle_filled(c, r_in, slice_colors(0, 1, w.colorful).0);
    } else {
        let slice = TAU / n as f32;
        for i in 0..n {
            let a0 = w.angle + i as f32 * slice;
            let steps = (slice / 0.05).ceil() as usize;
            let mut pts = vec![c];
            pts.extend((0..=steps).map(|k| c + dir(a0 + slice * k as f32 / steps as f32) * r_in));
            p.add(Shape::convex_polygon(pts, slice_colors(i, n, w.colorful).0, Stroke::NONE));
        }
        for i in 0..n {
            p.line_segment([c, c + dir(w.angle + i as f32 * slice) * r_in], Stroke::new((r * 0.008).max(1.0), Color32::WHITE));
        }
    }
    // Names run from the middle outwards, ending near the rim.
    let slice = TAU / n.max(1) as f32;
    let room = r_in * 0.70;
    for (i, item) in w.items.iter().enumerate() {
        let a = w.angle + (i as f32 + 0.5) * slice;
        let mut size = (r * 0.13).min(r_in * 0.55 * slice).max(8.0);
        let text = truncate(item, 28);
        let ink = slice_colors(i, n, w.colorful).1;
        let mut g = p.layout_no_wrap(text.clone(), FontId::proportional(size), ink);
        if g.size().x > room {
            size = (size * room / g.size().x).max(7.0);
            g = p.layout_no_wrap(text, FontId::proportional(size), ink);
        }
        let (along, down) = (dir(a), dir(a + FRAC_PI_2));
        let start = c + along * (r_in * 0.95 - g.size().x) - down * (g.size().y / 2.0);
        p.add(egui::epaint::TextShape::new(start, g, ink).with_angle(a - FRAC_PI_2));
    }
    // Middle and pointer.
    let hub = r * 0.14;
    p.circle(c, hub, Color32::WHITE, Stroke::new(hub * 0.18, RED));
    p.text(c, Align2::CENTER_CENTER, "SPIN", FontId::proportional(hub * 0.62), PLUM);
    let tip = r * 0.17;
    let top = c.y - r - 4.0;
    p.add(Shape::convex_polygon(
        vec![Pos2::new(c.x - tip * 0.5, top), Pos2::new(c.x + tip * 0.5, top), Pos2::new(c.x, top + tip)],
        Color32::WHITE,
        Stroke::new((r * 0.015).max(1.5), PLUM),
    ));

    if let Some((name, _)) = &w.winner {
        let max_w = r * 1.75;
        let mut size = r * 0.30;
        let text = truncate(name, 40);
        let mut g = p.layout_no_wrap(text.clone(), FontId::proportional(size), PLUM);
        if g.size().x > max_w {
            size *= max_w / g.size().x;
            g = p.layout_no_wrap(text, FontId::proportional(size), PLUM);
        }
        let rect = Rect::from_center_size(c, g.size() + Vec2::new(r * 0.16, r * 0.10));
        p.rect(rect, r * 0.06, Color32::WHITE, Stroke::new(r * 0.025, RED), StrokeKind::Outside);
        p.galley(rect.center() - g.size() / 2.0, g, PLUM);
    }
}

// ---------- keyboard shortcuts that work in every program ----------

/// Reads "Ctrl+Alt+S" into (modifier bits, virtual key). At least one modifier is needed,
/// so a shortcut can't take a plain letter away from the whole PC. F-keys may stand alone.
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0u32, None);
    for part in s.split('+').map(|p| p.trim().to_uppercase()) {
        match part.as_str() {
            "ALT" => mods |= 1,
            "CTRL" | "CONTROL" => mods |= 2,
            "SHIFT" => mods |= 4,
            "WIN" => mods |= 8,
            _ if key.is_some() => return None,
            "SPACE" => key = Some(0x20),
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => key = Some(k.as_bytes()[0] as u32),
            k => {
                let n: u32 = k.strip_prefix('F')?.parse().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                key = Some(0x6F + n);
            }
        }
    }
    let key = key?;
    // Shift alone would take a capital letter away.
    let ok = mods & !4 != 0 || (0x70..=0x87).contains(&key);
    ok.then_some((mods, key))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Spin,
    Show,
}

pub struct Hotkeys {
    pub rx: Receiver<Action>,
    /// Problems, such as a shortcut that another program already uses.
    pub problem: Arc<Mutex<String>>,
    thread_id: u32,
}

impl Hotkeys {
    pub fn start(spin: &str, show: &str, ctx: egui::Context) -> Hotkeys {
        let (tx, rx) = channel();
        let (id_tx, id_rx) = channel();
        let problem = Arc::new(Mutex::new(String::new()));
        let p2 = problem.clone();
        let keys = [(Action::Spin, spin.to_string()), (Action::Show, show.to_string())];
        std::thread::spawn(move || listen(keys, tx, id_tx, p2, ctx));
        let thread_id = id_rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0);
        Hotkeys { rx, problem, thread_id }
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        if self.thread_id != 0 {
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        }
    }
}

fn listen(keys: [(Action, String); 2], tx: Sender<Action>, ready: Sender<u32>, problem: Arc<Mutex<String>>, ctx: egui::Context) {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_HOTKEY};
    let none = std::ptr::null_mut();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // Makes this thread's message queue, so a stop message can't get lost.
        PeekMessageW(&mut msg, none, 0, 0, PM_NOREMOVE);
        let mut bad = Vec::new();
        for (i, (_, text)) in keys.iter().enumerate() {
            if text.trim().is_empty() {
                continue; // no shortcut wanted
            }
            match parse_hotkey(text) {
                None => bad.push(format!("\"{text}\" is not a shortcut (example: Ctrl+Alt+S)")),
                Some((mods, vk)) => {
                    // A shortcut just given up by the previous thread can take a moment to come free.
                    let ok = (0..10).any(|_| {
                        RegisterHotKey(none, i as i32 + 1, mods | MOD_NOREPEAT, vk) != 0 || {
                            std::thread::sleep(Duration::from_millis(50));
                            false
                        }
                    });
                    if !ok {
                        bad.push(format!("{text} is used by another program"));
                    }
                }
            }
        }
        *problem.lock().unwrap_or_else(|e| e.into_inner()) = bad.join("; ");
        let _ = ready.send(GetCurrentThreadId());
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        while GetMessageW(&mut msg, none, 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                if let Some((a, _)) = keys.get(msg.wParam.wrapping_sub(1)) {
                    let _ = tx.send(*a);
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            }
        }
        for i in 1..=keys.len() as i32 {
            UnregisterHotKey(none, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Alt+S"), Some((3, 'S' as u32)));
        assert_eq!(parse_hotkey(" ctrl + shift + f5 "), Some((6, 0x74)));
        assert_eq!(parse_hotkey("F9"), Some((0, 0x78)));
        for bad in ["S", "Shift+S", "Ctrl+Alt", "Ctrl+S+W", "", "Ctrl+F99", "Ctrl+é"] {
            assert_eq!(parse_hotkey(bad), None, "{bad}");
        }
    }

    #[test]
    fn items_and_winners() {
        let items = parse_items("cookie\n\n 2 cookies \r\n3 cookies\ncookie\n");
        assert_eq!(items, ["cookie", "2 cookies", "3 cookies", "cookie"]);
        assert_eq!(without(&items, &["cookie".into()]), ["2 cookies", "3 cookies", "cookie"]);
        for n in 2..=MAX_ITEMS {
            for i in 0..n {
                for colorful in [false, true] {
                    assert_ne!(slice_colors(i, n, colorful).0, slice_colors((i + 1) % n, n, colorful).0, "slice {i} of {n}");
                }
            }
        }
    }

    /// Every slice can win, about equally often, and spins always turn forward.
    #[test]
    fn spins_are_fair() {
        let mut rng = Rng::new();
        let mut w = Wheel::new(400.0);
        w.items = (0..7).map(|i| format!("item {i}")).collect();
        let mut wins = vec![0; 7];
        for _ in 0..7000 {
            assert!(w.start(&mut rng, 5.0));
            let s = w.spin.as_ref().unwrap();
            assert!(s.to > s.from + TAU);
            let end = s.start + Duration::from_secs(6);
            assert!(!w.start(&mut rng, 5.0), "a second spin while spinning");
            w.update(end);
            let won = w.finished.take().unwrap();
            wins[w.items.iter().position(|i| *i == won).unwrap()] += 1;
        }
        assert!(wins.iter().all(|&n| (800..1200).contains(&n)), "{wins:?}");
        w.items.clear();
        assert!(!w.start(&mut rng, 5.0));
    }
}
