#![windows_subsystem = "windows"]

mod game;
mod kick;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use serde::{Deserialize, Serialize};

use game::{Dict, GuessResult, Rng, Round};

// Palette: #D60B52 deep pink, #EA4C8C pink, #401134 plum, #FFFFFF white
// (plus darker/lighter shades of the plum for panels and empty slots).
const RED: Color32 = Color32::from_rgb(0xD6, 0x0B, 0x52);
const PINK: Color32 = Color32::from_rgb(0xEA, 0x4C, 0x8C);
const PLUM: Color32 = Color32::from_rgb(0x40, 0x11, 0x34);
const BG: Color32 = PLUM;
const PANEL: Color32 = Color32::from_rgb(0x2E, 0x0B, 0x25);
const TILE: Color32 = Color32::WHITE;
const TILE_TEXT: Color32 = PLUM;
const SLOT: Color32 = Color32::from_rgb(0x5A, 0x1D, 0x4C);
const ACCENT: Color32 = PINK;
const MUTED: Color32 = Color32::from_rgb(0xC9, 0xA0, 0xBC);

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    channel: String,
    chatroom_id: u64,
    /// Name from WORD_SETS, or "Custom" for the two paths below.
    word_set: String,
    word_list: String,
    base_list: String,
    round_secs: u64,
    results_secs: u64,
    /// Rounds in one game (1–10).
    rounds_per_game: u32,
    min_len: usize,
    start_len: usize,
    max_len: usize,
    pass_percent: u32,
    hint_secs: u64,
    shuffle_secs: u64,
    auto_connect: bool,
    /// Comma-separated chat names whose messages are dropped (bots).
    ignore_users: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            channel: "mercedes456".into(),
            chatroom_id: 0,
            word_set: WORD_SETS[0].0.into(),
            word_list: "lists/words.txt".into(),
            base_list: "lists/base_words.txt".into(),
            round_secs: 120,
            results_secs: 10,
            rounds_per_game: 5,
            min_len: 4,
            start_len: 6,
            max_len: 9,
            pass_percent: 50,
            hint_secs: 30,
            shuffle_secs: 20,
            auto_connect: true,
            ignore_users: "StreamElements".into(),
        }
    }
}

/// Word list choices: (name, list of valid guesses, list of words to scramble).
const WORD_SETS: [(&str, &str, &str); 10] = [
    ("English - all words", "lists/words.txt", "lists/base_words.txt"),
    ("English - common words", "lists/words_common.txt", "lists/base_words.txt"),
    ("English - A1 level", "lists/words_a1.txt", "lists/base_words_a1.txt"),
    ("English - A2 level", "lists/words_a2.txt", "lists/base_words_a2.txt"),
    ("English - B1 level", "lists/words_b1.txt", "lists/base_words_b1.txt"),
    ("English - dirty words", "lists/words_dirty.txt", "lists/base_words_dirty.txt"),
    ("Spanish - common words", "lists/words_es.txt", "lists/base_words_es.txt"),
    ("Spanish - A1 level", "lists/words_es_a1.txt", "lists/base_words_es_a1.txt"),
    ("Spanish - A2 level", "lists/words_es_a2.txt", "lists/base_words_es_a2.txt"),
    ("Spanish - B1 level", "lists/words_es_b1.txt", "lists/base_words_es_b1.txt"),
];
const CUSTOM: &str = "Custom";

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
}

fn settings_path() -> PathBuf {
    exe_dir().join("settings.json")
}

fn resolve(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() { p } else { exe_dir().join(p) }
}

enum Phase {
    Idle,
    Playing,
    Results { until: Instant, passed: bool },
    /// After the last round: final standings, then a new game starts.
    GameOver { until: Instant },
}

/// How long the final standings stay up before a new game starts.
const GAME_OVER_SECS: u64 = 30;

enum FeedKind {
    Correct(u32),
    Already,
    Chat,
}

struct FeedItem {
    user: String,
    color: [u8; 3],
    text: String,
    kind: FeedKind,
}

#[derive(Default, Clone)]
struct Score {
    points: u32,
    words: u32,
    color: [u8; 3],
}

struct App {
    settings: Settings,
    dict: Option<Dict>,
    dict_msg: String,
    rng: Rng,
    round: Option<Round>,
    phase: Phase,
    level: u32,
    scores: HashMap<String, Score>,
    round_scores: HashMap<String, Score>,
    /// Round number in the current game, from 1.
    round_no: u32,
    feed: VecDeque<FeedItem>,
    kick: Option<kick::KickHandle>,
    kick_status: String,
    connected: bool,
    show_controls: bool,
    test_guess: String,
    banner: Option<(String, Color32, Instant)>,
    selftest: bool,
    reset_armed: Option<Instant>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        let settings: Settings = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let mut settings = settings;
        // A chosen word set always uses its own files (also moves old settings to lists/).
        if let Some((_, list, base)) = WORD_SETS.iter().find(|w| w.0 == settings.word_set) {
            settings.word_list = list.to_string();
            settings.base_list = base.to_string();
        }
        red_title_bar(cc);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = PLUM;
        visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0xF0, 0xE0, 0xEA);
        visuals.widgets.noninteractive.bg_stroke.color = SLOT;
        visuals.widgets.inactive.weak_bg_fill = SLOT;
        visuals.widgets.inactive.bg_fill = SLOT;
        visuals.widgets.inactive.fg_stroke.color = Color32::WHITE;
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x7A, 0x28, 0x64);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x7A, 0x28, 0x64);
        visuals.widgets.hovered.bg_stroke.color = PINK;
        visuals.widgets.active.weak_bg_fill = RED;
        visuals.widgets.active.bg_fill = RED;
        visuals.selection.bg_fill = RED;
        visuals.selection.stroke.color = Color32::WHITE;
        // Always dark, whatever the Windows theme is.
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        cc.egui_ctx.set_visuals_of(egui::Theme::Dark, visuals);

        let mut app = App {
            settings,
            dict: None,
            dict_msg: String::new(),
            rng: Rng::new(),
            round: None,
            phase: Phase::Idle,
            level: 1,
            scores: HashMap::new(),
            round_scores: HashMap::new(),
            round_no: 1,
            feed: VecDeque::new(),
            kick: None,
            kick_status: "Not connected".into(),
            connected: false,
            show_controls: true,
            test_guess: String::new(),
            banner: None,
            reset_armed: None,
            selftest: std::env::var("ANAGRAMFINDER_SELFTEST").is_ok(),
        };
        app.load_dict();
        if app.dict.is_some() {
            app.start_round();
        }
        if app.settings.auto_connect && !app.settings.channel.trim().is_empty() {
            app.connect(&cc.egui_ctx);
        }
        app
    }

    fn save_settings(&self) {
        if let Ok(s) = serde_json::to_string_pretty(&self.settings) {
            let _ = std::fs::write(settings_path(), s);
        }
    }

    fn load_dict(&mut self) {
        let path = resolve(&self.settings.word_list);
        match Dict::load(&path) {
            Ok(d) => {
                let mut d = d;
                self.dict_msg = format!("{} words loaded", d.len());
                if !self.settings.base_list.trim().is_empty() {
                    match d.set_base_list(&resolve(&self.settings.base_list)) {
                        Ok(n) => self.dict_msg += &format!(", {n} common words to scramble"),
                        Err(_) => self.dict_msg += ", no common-words list (any word can be scrambled)",
                    }
                }
                self.dict = Some(d);
            }
            Err(e) => {
                self.dict_msg = e;
                self.dict = None;
            }
        }
    }

    fn connect(&mut self, ctx: &egui::Context) {
        self.kick = Some(kick::start(self.settings.channel.clone(), self.settings.chatroom_id, ctx.clone()));
        self.connected = false;
    }

    fn disconnect(&mut self) {
        self.kick = None;
        self.connected = false;
        self.kick_status = "Not connected".into();
    }

    /// Word list dropdown; picking another set loads it and starts a new round.
    fn word_set_combo(&mut self, ui: &mut egui::Ui, id: &str, width: f32) {
        let before = self.settings.word_set.clone();
        egui::ComboBox::from_id_salt(id).selected_text(&self.settings.word_set).width(width).show_ui(ui, |ui| {
            for (name, _, _) in WORD_SETS {
                ui.selectable_value(&mut self.settings.word_set, name.to_string(), name);
            }
            ui.selectable_value(&mut self.settings.word_set, CUSTOM.to_string(), CUSTOM);
        });
        if self.settings.word_set != before {
            if let Some((_, list, base)) = WORD_SETS.iter().find(|w| w.0 == self.settings.word_set) {
                self.settings.word_list = list.to_string();
                self.settings.base_list = base.to_string();
            }
            self.save_settings();
            self.load_dict();
            if self.dict.is_some() {
                self.start_round();
            }
        }
    }

    /// New game: round 1, level 1, empty leaderboard.
    fn reset_game(&mut self) {
        self.level = 1;
        self.round_no = 1;
        self.scores.clear();
        self.start_round();
    }

    fn base_len(&self) -> usize {
        let s = &self.settings;
        (s.start_len + (self.level as usize - 1) / 2).min(s.max_len.max(s.start_len))
    }

    fn start_round(&mut self) {
        let Some(dict) = &self.dict else {
            self.phase = Phase::Idle;
            return;
        };
        let min_len = self.settings.min_len.max(3);
        let mut len = self.base_len().max(min_len);
        let mut made = None;
        // Fall back to other lengths if the list has no good word of this length.
        for _ in 0..6 {
            made = dict.make_round(&mut self.rng, len, min_len, 40);
            if made.is_some() {
                break;
            }
            len = if len > min_len + 1 { len - 1 } else { len + 2 };
        }
        match made {
            Some((base, answers)) => {
                self.round = Some(Round::new(base, answers, Duration::from_secs(self.settings.round_secs.max(15)), &mut self.rng));
                self.round_scores.clear();
                self.phase = Phase::Playing;
            }
            None => {
                self.dict_msg = "No suitable words in the list for these settings".into();
                self.phase = Phase::Idle;
            }
        }
    }

    fn end_round(&mut self) {
        let Some(r) = &self.round else { return };
        let need = goal(r.answers.len(), self.settings.pass_percent);
        let passed = r.found_count() >= need;
        if passed {
            self.level += 1;
        }
        self.phase = Phase::Results { until: Instant::now() + Duration::from_secs(self.settings.results_secs.max(3)), passed };
    }

    fn handle_chat(&mut self, user: String, color: [u8; 3], text: String) {
        let mut kind = FeedKind::Chat;
        if matches!(self.phase, Phase::Playing) {
            if let Some(r) = &mut self.round {
                for token in strip_emotes(&text).split(|c: char| !c.is_alphabetic()) {
                    let Some(w) = game::normalize(token) else { continue };
                    if w.len() < 3 {
                        continue;
                    }
                    match r.guess(&w, &user, color) {
                        GuessResult::New { points, word, full } => {
                            for map in [&mut self.scores, &mut self.round_scores] {
                                let s = map.entry(user.clone()).or_default();
                                s.points += points;
                                s.words += 1;
                                s.color = color;
                            }
                            kind = FeedKind::Correct(points);
                            if full {
                                self.banner = Some((format!("{user} found the full word {}!", game::show_word(&word)), PINK, Instant::now()));
                            }
                        }
                        GuessResult::Already => {
                            if matches!(kind, FeedKind::Chat) {
                                kind = FeedKind::Already;
                            }
                        }
                        GuessResult::Miss => {}
                    }
                }
            }
        }
        self.feed.push_front(FeedItem { user, color, text, kind });
        self.feed.truncate(60);
    }

    fn tick(&mut self, ctx: &egui::Context) {
        // Chat events.
        let mut events = Vec::new();
        if let Some(k) = &self.kick {
            while let Ok(ev) = k.rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                kick::KickEvent::Status(s) => {
                    self.kick_status = s;
                    self.connected = false;
                }
                kick::KickEvent::Connected(room) => {
                    self.connected = true;
                    self.kick_status = format!("Reading chat of {} (chatroom {room})", self.settings.channel);
                    if self.settings.chatroom_id != room {
                        self.settings.chatroom_id = room;
                        self.save_settings();
                    }
                }
                kick::KickEvent::Chat { user, color, text } => {
                    if is_ignored(&self.settings.ignore_users, &user) {
                        continue;
                    }
                    let c = color.as_deref().and_then(parse_hex).unwrap_or_else(|| name_color(&user));
                    self.handle_chat(user, c, text);
                }
            }
        }

        // ANAGRAMFINDER_SELFTEST=1: fake chat guesses, for testing without a live chat.
        if self.selftest && matches!(self.phase, Phase::Playing) {
            if let Some(r) = &self.round {
                if r.started.elapsed() > Duration::from_secs(2) && r.found_count() == 0 {
                    let mut guesses: Vec<String> = r.answers.iter().step_by(3).map(|a| a.word.clone()).collect();
                    guesses.push(r.base.clone());
                    for (i, g) in guesses.into_iter().enumerate() {
                        let user = ["alice", "bob_the_builder", "chatfan99"][i % 3].to_string();
                        let c = name_color(&user);
                        self.handle_chat(user, c, format!("is it {g}?"));
                    }
                    self.handle_chat("alice".into(), name_color("alice"), "[emote:37226:KEKW] nice".into());
                }
            }
        }

        // Round timing.
        match self.phase {
            Phase::Playing => {
                let (shuffle_secs, hint_secs) = (self.settings.shuffle_secs, self.settings.hint_secs);
                let mut over = false;
                if let Some(r) = &mut self.round {
                    if shuffle_secs > 0 && r.last_shuffle.elapsed() >= Duration::from_secs(shuffle_secs) {
                        r.shuffle(&mut self.rng);
                    }
                    if hint_secs > 0 && r.started.elapsed().as_secs() / hint_secs > r.hints_given as u64 {
                        r.give_hint(&mut self.rng);
                    }
                    over = r.remaining().is_zero() || r.all_found();
                }
                if over {
                    self.end_round();
                }
            }
            Phase::Results { until, .. } => {
                if Instant::now() >= until {
                    if self.round_no >= self.settings.rounds_per_game.max(1) {
                        self.phase = Phase::GameOver { until: Instant::now() + Duration::from_secs(GAME_OVER_SECS) };
                    } else {
                        self.round_no += 1;
                        self.start_round();
                    }
                }
            }
            Phase::GameOver { until } => {
                if Instant::now() >= until {
                    self.reset_game();
                }
            }
            Phase::Idle => {}
        }
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    // ---------- drawing ----------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("ROUND {} / {}", self.round_no, self.settings.rounds_per_game.max(1))).size(26.0).strong().color(Color32::WHITE));
                ui.add_space(16.0);
                ui.label(RichText::new(format!("LEVEL {}", self.level)).size(26.0).strong().color(PINK));
                ui.add_space(20.0);
                if let (Phase::Playing | Phase::Results { .. }, Some(r)) = (&self.phase, &self.round) {
                    let need = goal(r.answers.len(), self.settings.pass_percent);
                    let found = r.found_count();
                    let col = if found >= need { ACCENT } else { Color32::WHITE };
                    ui.label(RichText::new(format!("{found} / {} words", r.answers.len())).size(22.0).color(col));
                    ui.label(RichText::new(format!("  (goal {need})")).size(16.0).color(MUTED));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_controls { "Hide controls" } else { "Controls" };
                    if ui.button(label).clicked() {
                        self.show_controls = !self.show_controls;
                    }
                    // Reset wipes the leaderboard, so it needs a second click within 3 s.
                    let armed = self.reset_armed.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                    let reset = if armed { egui::Button::new(RichText::new("Sure? New game").color(Color32::WHITE)).fill(RED) } else { egui::Button::new("New game") };
                    if ui.add(reset).on_hover_text("Start over: round 1, level 1, clear the leaderboard (click twice)").clicked() {
                        if armed {
                            self.reset_armed = None;
                            self.reset_game();
                        } else {
                            self.reset_armed = Some(Instant::now());
                        }
                    }
                    let playing = matches!(self.phase, Phase::Playing);
                    if ui.add_enabled(playing, egui::Button::new("End round")).on_hover_text("Stop this round and show the results").clicked() {
                        self.end_round();
                    }
                    self.word_set_combo(ui, "word_set_top", 180.0);
                    let before = self.settings.rounds_per_game;
                    egui::ComboBox::from_id_salt("rounds_top")
                        .selected_text(format!("{} rounds", self.settings.rounds_per_game))
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for n in 1..=10u32 {
                                let label = if n == 1 { "1 round".to_string() } else { format!("{n} rounds") };
                                ui.selectable_value(&mut self.settings.rounds_per_game, n, label);
                            }
                        })
                        .response
                        .on_hover_text("Rounds per game");
                    if self.settings.rounds_per_game != before {
                        self.save_settings();
                    }
                    ui.add_space(10.0);
                    let dot = if self.connected { PINK } else { MUTED };
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 7.0, dot);
                    resp.on_hover_text(&self.kick_status);
                    ui.add_space(10.0);
                    if let (Phase::Playing, Some(r)) = (&self.phase, &self.round) {
                        let rem = r.remaining().as_secs();
                        let col = if rem <= 10 { PINK } else { Color32::WHITE };
                        ui.label(RichText::new(format!("{}:{:02}", rem / 60, rem % 60)).size(26.0).strong().color(col));
                    }
                });
            });
            if let (Phase::Playing, Some(r)) = (&self.phase, &self.round) {
                let frac = r.remaining().as_secs_f32() / r.duration.as_secs_f32();
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                ui.painter().rect_filled(rect, 3.0, SLOT);
                let mut fill = rect;
                fill.set_width(rect.width() * frac);
                ui.painter().rect_filled(fill, 3.0, if frac < 0.15 { RED } else { PINK });
            }
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        if !self.show_controls {
            return;
        }
        let ctx = ui.ctx().clone();
        egui::Panel::bottom("controls").frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("Kick channel:");
                if ui.add(egui::TextEdit::singleline(&mut self.settings.channel).desired_width(130.0)).changed() {
                    self.settings.chatroom_id = 0; // look it up again for a new channel
                    changed = true;
                }
                ui.label("Chatroom ID:");
                let mut id = if self.settings.chatroom_id == 0 { String::new() } else { self.settings.chatroom_id.to_string() };
                if ui.add(egui::TextEdit::singleline(&mut id).desired_width(90.0).hint_text("auto")).changed() {
                    self.settings.chatroom_id = id.trim().parse().unwrap_or(0);
                    changed = true;
                }
                if self.kick.is_some() {
                    if ui.button("Disconnect").clicked() {
                        self.disconnect();
                    }
                } else if ui.button("Connect").clicked() {
                    self.connect(&ctx);
                }
                changed |= ui.checkbox(&mut self.settings.auto_connect, "connect on start").changed();
                ui.label("Ignore:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut self.settings.ignore_users).desired_width(160.0).hint_text("bot names, comma-separated"))
                    .on_hover_text("Messages from these chat names are left out of the game and the chat list")
                    .changed();
                ui.label(RichText::new(&self.kick_status).color(MUTED));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Words:");
                self.word_set_combo(ui, "word_set_controls", 190.0);
                let mut reload = false;
                if self.settings.word_set == CUSTOM {
                    ui.label("Valid words:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.word_list).desired_width(140.0)).changed();
                    ui.label("Scramble from:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.base_list).desired_width(140.0)).changed();
                    reload |= ui.button("Load").clicked();
                }
                if reload {
                    self.load_dict();
                    changed = true;
                    if self.dict.is_some() {
                        self.start_round();
                    }
                }
                ui.label(RichText::new(&self.dict_msg).color(MUTED));
            });
            ui.horizontal_wrapped(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.settings.round_secs).range(15..=900).prefix("round ").suffix(" s")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.min_len).range(3..=6).prefix("min word ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.start_len).range(5..=10).prefix("start letters ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.max_len).range(5..=12).prefix("max letters ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.pass_percent).range(10..=100).prefix("goal ").suffix(" %")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.hint_secs).range(0..=300).prefix("hint every ").suffix(" s")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.settings.shuffle_secs).range(0..=300).prefix("shuffle every ").suffix(" s")).changed();
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Shuffle").clicked() {
                    if let Some(r) = &mut self.round {
                        r.shuffle(&mut self.rng);
                    }
                }
                if ui.button("Hint").clicked() {
                    if let Some(r) = &mut self.round {
                        r.give_hint(&mut self.rng);
                        r.hints_given -= 1; // a manual hint does not move the timed ones
                    }
                }
                if ui.button("End round").clicked() && matches!(self.phase, Phase::Playing) {
                    self.end_round();
                }
                if ui.button("New word").clicked() {
                    self.start_round();
                }
                if ui.button("New game").clicked() {
                    self.reset_game();
                }
                ui.separator();
                ui.label("Test guess:");
                let resp = ui.add(egui::TextEdit::singleline(&mut self.test_guess).desired_width(140.0));
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let t = std::mem::take(&mut self.test_guess);
                    self.handle_chat("host".into(), [200, 200, 255], t);
                    resp.request_focus();
                }
            });
            if changed {
                self.save_settings();
            }
        });
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("side").resizable(true).default_size(300.0).frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.label(RichText::new("LEADERBOARD").size(18.0).strong().color(PINK));
            let mut top: Vec<(&String, &Score)> = self.scores.iter().collect();
            top.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(a.0.cmp(b.0)));
            if top.is_empty() {
                ui.label(RichText::new("Type words in chat to score!").color(MUTED));
            } else {
                egui::Grid::new("lb").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label("");
                    ui.label(RichText::new("ROUND").size(12.0).color(MUTED));
                    ui.label(RichText::new("TOTAL").size(12.0).color(MUTED));
                    ui.end_row();
                    for (i, (name, s)) in top.iter().take(10).enumerate() {
                        let this_round = self.round_scores.get(*name).map_or(0, |r| r.points);
                        ui.label(RichText::new(format!("{}.", i + 1)).color(MUTED).size(16.0));
                        ui.label(RichText::new(*name).color(rgb(s.color)).size(16.0).strong());
                        let round_text = if this_round > 0 { format!("+{this_round}") } else { "–".to_string() };
                        ui.label(RichText::new(round_text).size(16.0).color(if this_round > 0 { PINK } else { MUTED }));
                        ui.label(RichText::new(format!("{}", s.points)).size(16.0).strong().color(Color32::WHITE));
                        ui.end_row();
                    }
                });
            }
            ui.add_space(14.0);
            ui.label(RichText::new("CHAT").size(18.0).strong().color(PINK));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for f in &self.feed {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(&f.user).color(rgb(f.color)).strong());
                        match f.kind {
                            FeedKind::Correct(p) => {
                                ui.label(RichText::new(&f.text).color(ACCENT).strong());
                                ui.label(RichText::new(format!("+{p}")).color(Color32::WHITE).strong());
                            }
                            FeedKind::Already => {
                                ui.label(RichText::new(&f.text).color(MUTED).strikethrough());
                            }
                            FeedKind::Chat => {
                                ui.label(RichText::new(&f.text).color(Color32::from_rgb(0xF0, 0xE0, 0xEA)));
                            }
                        }
                    });
                }
            });
        });
    }

    fn game_over_screen(&self, ui: &mut egui::Ui, until: Instant) {
        let mut top: Vec<(&String, &Score)> = self.scores.iter().collect();
        top.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(a.0.cmp(b.0)));
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            ui.label(RichText::new("GAME OVER").size(48.0).strong().color(PINK));
            let rounds = self.settings.rounds_per_game.max(1);
            ui.label(RichText::new(format!("{rounds} {} played", if rounds == 1 { "round" } else { "rounds" })).size(18.0).color(MUTED));
            ui.add_space(24.0);
            match top.first() {
                Some((name, s)) => {
                    ui.label(RichText::new("WINNER").size(18.0).color(MUTED));
                    ui.label(RichText::new(name.as_str()).size(40.0).strong().color(rgb(s.color)));
                    ui.label(RichText::new(format!("{} points · {} words", s.points, s.words)).size(22.0).color(Color32::WHITE));
                }
                None => {
                    ui.label(RichText::new("Nobody scored this game").size(28.0).color(Color32::WHITE));
                }
            }
            ui.add_space(24.0);
            for (i, (name, s)) in top.iter().enumerate().skip(1).take(4) {
                ui.label(RichText::new(format!("{}.  {name}  {}", i + 1, s.points)).size(20.0).color(rgb(s.color)));
            }
            ui.add_space(30.0);
            let left = until.saturating_duration_since(Instant::now()).as_secs();
            ui.label(RichText::new(format!("New game in {left} s")).size(16.0).color(MUTED));
        });
    }

    fn board(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(16)).show(ui, |ui| {
            if let Phase::GameOver { until } = self.phase {
                self.game_over_screen(ui, until);
                return;
            }
            let Some(r) = &self.round else {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.label(RichText::new("No word list loaded").size(28.0).color(PINK));
                    ui.label(RichText::new(&self.dict_msg).color(MUTED));
                    ui.label("Put the word lists in the lists folder next to the program, or pick another list under Words.");
                });
                return;
            };
            let painter = ui.painter().clone();
            let area = ui.available_rect_before_wrap();
            let results = matches!(self.phase, Phase::Results { .. });

            // Letter tiles.
            let n = r.letters.len() as f32;
            let tile = ((area.width() - 40.0) / (n * 1.15)).min(90.0).max(30.0);
            let gap = tile * 0.15;
            let row_w = n * tile + (n - 1.0) * gap;
            let mut x = area.center().x - row_w / 2.0;
            let y = area.top();
            let letters: Vec<char> = if results { r.base.chars().collect() } else { r.letters.clone() };
            for c in &letters {
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(tile));
                painter.rect_filled(rect.translate(Vec2::new(0.0, 4.0)), tile * 0.18, RED);
                painter.rect_filled(rect, tile * 0.18, if results { PINK } else { TILE });
                painter.text(rect.center(), Align2::CENTER_CENTER, game::show(*c), FontId::proportional(tile * 0.62), TILE_TEXT);
                x += tile + gap;
            }

            // Banner / results line.
            let mut msg_y = y + tile + 18.0;
            let banner_text = match &self.phase {
                Phase::Results { passed: true, .. } => Some((format!("LEVEL PASSED! Next: level {}", self.level), ACCENT)),
                Phase::Results { passed: false, .. } => Some(("Not enough words, try this level again".to_string(), Color32::WHITE)),
                _ => self.banner.as_ref().filter(|b| b.2.elapsed() < Duration::from_secs(5)).map(|b| (b.0.clone(), b.1)),
            };
            if let Some((t, c)) = banner_text {
                painter.text(Pos2::new(area.center().x, msg_y + 12.0), Align2::CENTER_CENTER, t, FontId::proportional(24.0), c);
            }
            if let Phase::Results { .. } = self.phase {
                let mut best: Vec<(&String, &Score)> = self.round_scores.iter().collect();
                best.sort_by(|a, b| b.1.points.cmp(&a.1.points));
                if let Some((name, s)) = best.first() {
                    painter.text(
                        Pos2::new(area.center().x, msg_y + 40.0),
                        Align2::CENTER_CENTER,
                        format!("Round MVP: {name} ({} words, {} pts)", s.words, s.points),
                        FontId::proportional(18.0),
                        rgb(s.color),
                    );
                }
                msg_y += 30.0;
            }

            // Answer slots: find the largest box size at which everything fits.
            let top = msg_y + 40.0;
            let space = Rect::from_min_max(Pos2::new(area.left(), top), area.max);
            let words: Vec<usize> = r.answers.iter().map(|a| a.word.len()).collect();
            let mut s = 34.0;
            let layout = loop {
                let l = layout_slots(&words, s, space.width());
                if l.1 <= space.height() || s <= 12.0 {
                    break l;
                }
                s -= 1.0;
            };
            let (positions, _) = layout;
            for (a, p) in r.answers.iter().zip(positions) {
                let origin = space.min + p;
                for (i, ch) in a.word.chars().enumerate() {
                    let rect = Rect::from_min_size(origin + Vec2::new(i as f32 * (s + 2.0), 0.0), Vec2::splat(s));
                    let (fill, text) = match (&a.found, results) {
                        (Some(_), _) => (RED, Some((ch, Color32::WHITE))),
                        (None, true) => (SLOT, Some((ch, PINK))),
                        (None, false) if i < a.hint => (SLOT, Some((ch, PINK))),
                        _ => (SLOT, None),
                    };
                    painter.rect_filled(rect, s * 0.15, fill);
                    if let Some((c, col)) = text {
                        painter.text(rect.center(), Align2::CENTER_CENTER, game::show(c), FontId::proportional(s * 0.6), col);
                    }
                }
                if let Some(f) = &a.found {
                    painter.text(
                        origin + Vec2::new(0.0, s + 1.0),
                        Align2::LEFT_TOP,
                        truncate(&f.user, a.word.len() * 2),
                        FontId::proportional((s * 0.38).max(9.0)),
                        rgb(f.color),
                    );
                }
            }
        });
    }
}

/// Flows words left to right; returns each word's offset and the total height.
fn layout_slots(lens: &[usize], s: f32, width: f32) -> (Vec<Vec2>, f32) {
    let row_h = s + s * 0.45 + 8.0;
    let gap = s * 0.8;
    let (mut x, mut y) = (0.0, 0.0);
    let mut out = Vec::with_capacity(lens.len());
    let mut prev_len = 0;
    for &l in lens {
        let w = l as f32 * (s + 2.0);
        // Start a new row for a new word length (keeps lengths grouped) or when full.
        if x > 0.0 && (x + w > width || l != prev_len) {
            x = 0.0;
            y += row_h;
        }
        out.push(Vec2::new(x, y));
        x += w + gap;
        prev_len = l;
    }
    // Center each row.
    let mut i = 0;
    while i < out.len() {
        let y = out[i].y;
        let mut j = i;
        while j < out.len() && out[j].y == y {
            j += 1;
        }
        let right = out[j - 1].x + lens[j - 1] as f32 * (s + 2.0);
        let shift = ((width - right) / 2.0).max(0.0);
        for p in &mut out[i..j] {
            p.x += shift;
        }
        i = j;
    }
    (out, y + row_h)
}

/// True if `user` is in the comma-separated `list` (case and a leading @ ignored).
fn is_ignored(list: &str, user: &str) -> bool {
    let norm = |s: &str| s.trim().trim_start_matches('@').to_lowercase();
    let user = norm(user);
    list.split(',').map(norm).any(|n| !n.is_empty() && n == user)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ignore_list() {
        let l = "StreamElements, Botrix";
        assert!(super::is_ignored(l, "streamelements"));
        assert!(super::is_ignored(l, "@StreamElements"));
        assert!(super::is_ignored(l, "BOTRIX"));
        assert!(!super::is_ignored(l, "alice"));
        assert!(!super::is_ignored("", "alice"));
        assert_eq!(super::strip_emotes("[emote:1:KEKW] hi"), "  hi");
        assert_eq!(super::game::normalize("Canción").as_deref(), Some("cancion"));
        assert_eq!(super::game::show_word(&super::game::normalize("MAÑANA").unwrap()), "MAÑANA");
        assert_eq!(super::game::normalize("abc1"), None);
    }
}

/// Kick sends emotes as `[emote:123:Name]`; their names must not count as guesses.
fn strip_emotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("[emote:") {
        out.push_str(&rest[..i]);
        match rest[i..].find(']') {
            Some(j) => {
                out.push(' ');
                rest = &rest[i + j + 1..];
            }
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn goal(total: usize, pct: u32) -> usize {
    ((total as u32 * pct).div_ceil(100) as usize).max(1).min(total)
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    let c = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    // Very dark name colours would vanish on the dark background.
    if (c[0] as u32 + c[1] as u32 + c[2] as u32) < 180 { None } else { Some(c) }
}

fn name_color(name: &str) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 8] = [
        [255, 120, 120],
        [120, 200, 255],
        [255, 190, 90],
        [160, 255, 140],
        [220, 140, 255],
        [255, 150, 210],
        [120, 255, 220],
        [255, 230, 120],
    ];
    let h = name.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    PALETTE[h as usize % PALETTE.len()]
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        self.top_bar(ui);
        self.controls(ui);
        self.side_panel(ui);
        self.board(ui);
    }
}

/// Colours the Windows title bar deep pink #D60B52 with white text (Windows 11; older
/// Windows ignores it and keeps its normal title bar).
fn red_title_bar(cc: &eframe::CreationContext) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DwmSetWindowAttribute};
        let Ok(handle) = cc.window_handle() else { return };
        let RawWindowHandle::Win32(w) = handle.as_raw() else { return };
        let hwnd = w.hwnd.get() as *mut std::ffi::c_void;
        // COLORREF is 0x00BBGGRR.
        let red: u32 = 0x0052_0BD6;
        let white: u32 = 0x00FF_FFFF;
        for (attr, color) in [(DWMWA_CAPTION_COLOR, red), (DWMWA_BORDER_COLOR, red), (DWMWA_TEXT_COLOR, white)] {
            unsafe {
                DwmSetWindowAttribute(hwnd, attr as u32 as _, &color as *const u32 as *const _, 4);
            }
        }
    }
}

fn main() -> eframe::Result {
    // The program has no console, so write any crash to crash.log next to it.
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("{}\n{info}\n{}\n\n", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), std::backtrace::Backtrace::force_capture());
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(exe_dir().join("crash.log")) {
            let _ = f.write_all(msg.as_bytes());
        }
    }));
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Anagram Finder")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 256, height: 256 }),
        ..Default::default()
    };
    eframe::run_native("Anagram Finder", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
