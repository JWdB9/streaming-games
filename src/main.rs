#![windows_subsystem = "windows"]

mod game;
mod kick;
mod twitch;
mod chaturbate;
mod stripchat;
mod modes;
mod style;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use serde::{Deserialize, Serialize};

use game::{Dict, Rng};
use modes::{GameKind, Guess, Mode, RoundCfg};
use style::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    /// Game mode name (GameKind::name).
    game: String,
    channel: String,
    chatroom_id: u64,
    /// Twitch channel name (twitch.tv/<name>); empty = no Twitch chat.
    twitch_channel: String,
    /// Chaturbate Events API URL (holds a private token); empty = no Chaturbate chat.
    chaturbate_url: String,
    /// Key the Streaming Games Bridge extension must send (Stripchat chat); made on first start.
    stripchat_key: String,
    /// Read Stripchat chat (through the extension); remembered for "connect on start".
    stripchat_on: bool,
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
    /// Show the chat list on the right.
    show_chat: bool,
    /// Show the "type a word" box and ENTER button, to play on this PC.
    play_local: bool,
    /// Comma-separated chat names whose messages are dropped (bots).
    ignore_users: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game: GameKind::Anagram.name().into(),
            channel: String::new(),
            chatroom_id: 0,
            twitch_channel: String::new(),
            chaturbate_url: String::new(),
            stripchat_key: String::new(),
            stripchat_on: false,
            word_set: WORD_SETS[0].0.into(),
            word_list: "lists/words.txt".into(),
            base_list: "lists/base_words.txt".into(),
            round_secs: 120,
            results_secs: 10,
            rounds_per_game: 5,
            min_len: 4,
            start_len: 3,
            max_len: 9,
            pass_percent: 50,
            hint_secs: 30,
            shuffle_secs: 20,
            auto_connect: true,
            show_chat: true,
            play_local: false,
            ignore_users: "StreamElements".into(),
        }
    }
}

/// Word list choices: (name, list of valid guesses, list of words to scramble).
const WORD_SETS: [(&str, &str, &str); 10] = [
    ("English - all words", "lists/words.txt", "lists/base_words.txt"),
    ("English - common words", "lists/words_common.txt", "lists/base_words.txt"),
    ("English - A1 level", "lists/words_a1.txt", "lists/base_words_a1.txt"),
    ("English - A1 + A2", "lists/words_a2.txt", "lists/base_words_a2.txt"),
    ("English - A1 to B1", "lists/words_b1.txt", "lists/base_words_b1.txt"),
    ("English - dirty words", "lists/words_dirty.txt", "lists/base_words_dirty.txt"),
    ("Spanish - common words", "lists/words_es.txt", "lists/base_words_es.txt"),
    ("Spanish - A1 level", "lists/words_es_a1.txt", "lists/base_words_es_a1.txt"),
    ("Spanish - A1 + A2", "lists/words_es_a2.txt", "lists/base_words_es_a2.txt"),
    ("Spanish - A1 to B1", "lists/words_es_b1.txt", "lists/base_words_es_b1.txt"),
];
const CUSTOM: &str = "Custom";
/// Old word set names (before the levels were named as the totals they are).
const OLD_WORD_SETS: [(&str, &str); 4] = [
    ("English - A2 level", "English - A1 + A2"),
    ("English - B1 level", "English - A1 to B1"),
    ("Spanish - A2 level", "Spanish - A1 + A2"),
    ("Spanish - B1 level", "Spanish - A1 to B1"),
];

const STRIPCHAT_HELP: &str = "Stripchat chat is read from your own room page in Chrome, the same way ChatAll does it:\n\
1. Chrome → chrome://extensions → turn on Developer mode → Load unpacked → pick the 'extension' folder (Extension folder button).\n\
2. Press Copy key, click the Streaming Games Bridge icon in Chrome, paste the key, Save.\n\
3. Press Connect here, and keep your own Stripchat room (stripchat.com/<you>) open in Chrome, logged in.";

const HELP_HTML: &str = include_str!("../assets/help.html");

/// Writes help.html next to the program (or in the temp folder) and opens it in the browser.
fn open_help() {
    let mut path = exe_dir().join("help.html");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(HELP_HTML) && std::fs::write(&path, HELP_HTML).is_err() {
        path = std::env::temp_dir().join("StreamingGames-help.html");
        let _ = std::fs::write(&path, HELP_HTML);
    }
    let _ = std::process::Command::new("explorer").arg(&path).spawn();
}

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
    /// Program just started: a big START button waits for the host.
    Waiting,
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
    round: Option<Box<dyn Mode>>,
    round_started: Instant,
    round_duration: Duration,
    /// Self-test guesses already sent this round.
    selftest_sent: bool,
    phase: Phase,
    level: u32,
    scores: HashMap<String, Score>,
    round_scores: HashMap<String, Score>,
    /// Round number in the current game, from 1.
    round_no: u32,
    feed: VecDeque<FeedItem>,
    /// Main words of recent rounds, so they are not used again soon.
    recent_words: VecDeque<String>,
    kick: Option<kick::KickHandle>,
    kick_status: String,
    connected: bool,
    twitch: Option<kick::KickHandle>,
    twitch_status: String,
    twitch_connected: bool,
    cb: Option<kick::KickHandle>,
    cb_status: String,
    cb_connected: bool,
    sc: Option<kick::KickHandle>,
    sc_status: String,
    sc_connected: bool,
    show_controls: bool,
    test_guess: String,
    banner: Option<(String, Color32, Instant)>,
    selftest: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        let settings: Settings = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let mut settings = settings;
        settings.chaturbate_url = chaturbate::clean_url(&settings.chaturbate_url);
        let new_key = settings.stripchat_key.is_empty();
        if new_key {
            settings.stripchat_key = stripchat::new_key();
        }
        // A chosen word set always uses its own files (also moves old settings to lists/).
        if let Some((_, new)) = OLD_WORD_SETS.iter().find(|o| o.0 == settings.word_set) {
            settings.word_set = new.to_string();
        }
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
            round_started: Instant::now(),
            round_duration: Duration::from_secs(120),
            selftest_sent: false,
            phase: Phase::Idle,
            level: 1,
            scores: HashMap::new(),
            round_scores: HashMap::new(),
            round_no: 1,
            feed: VecDeque::new(),
            recent_words: VecDeque::new(),
            kick: None,
            kick_status: "Not connected".into(),
            connected: false,
            twitch: None,
            twitch_status: "Not connected".into(),
            twitch_connected: false,
            cb: None,
            cb_status: "Not connected".into(),
            cb_connected: false,
            sc: None,
            sc_status: "Not connected".into(),
            sc_connected: false,
            show_controls: std::env::var("SG_SHOW_CONTROLS").is_ok(), // hidden at start
            test_guess: String::new(),
            banner: None,
            selftest: std::env::var("ANAGRAMFINDER_SELFTEST").is_ok(),
        };
        app.load_dict();
        if app.dict.is_some() {
            app.phase = Phase::Waiting;
        }
        if app.settings.auto_connect && !app.settings.channel.trim().is_empty() {
            app.connect(&cc.egui_ctx);
        }
        if app.settings.auto_connect && !app.settings.twitch_channel.trim().is_empty() {
            app.connect_twitch(&cc.egui_ctx);
        }
        if app.settings.auto_connect && !app.settings.chaturbate_url.trim().is_empty() {
            app.connect_cb(&cc.egui_ctx);
        }
        if app.settings.auto_connect && app.settings.stripchat_on {
            app.connect_sc(&cc.egui_ctx);
        }
        if new_key && !app.selftest {
            app.save_settings();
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

    fn connect_twitch(&mut self, ctx: &egui::Context) {
        self.twitch = Some(twitch::start(self.settings.twitch_channel.clone(), ctx.clone()));
        self.twitch_connected = false;
    }

    fn connect_cb(&mut self, ctx: &egui::Context) {
        self.cb = Some(chaturbate::start(self.settings.chaturbate_url.clone(), ctx.clone()));
        self.cb_connected = false;
    }

    fn connect_sc(&mut self, ctx: &egui::Context) {
        self.sc = Some(stripchat::start(self.settings.stripchat_key.clone(), ctx.clone()));
        self.sc_connected = false;
    }

    fn disconnect_sc(&mut self) {
        self.sc = None;
        self.sc_connected = false;
        self.sc_status = "Not connected".into();
    }

    fn disconnect_cb(&mut self) {
        self.cb = None;
        self.cb_connected = false;
        self.cb_status = "Not connected".into();
    }

    fn disconnect_twitch(&mut self) {
        self.twitch = None;
        self.twitch_connected = false;
        self.twitch_status = "Not connected".into();
    }

    fn disconnect(&mut self) {
        self.kick = None;
        self.connected = false;
        self.kick_status = "Not connected".into();
    }

    /// Game mode dropdown; picking another game starts a new round of it.
    fn game_combo(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.game.clone();
        egui::ComboBox::from_id_salt("game_top").selected_text(&self.settings.game).width(110.0).show_ui(ui, |ui| {
            for k in GameKind::ALL {
                ui.selectable_value(&mut self.settings.game, k.name().to_string(), k.name());
            }
        });
        if self.settings.game != before {
            self.save_settings();
            self.new_round_or_game();
        }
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
                self.new_round_or_game();
            }
        }
    }

    /// A fresh round when you switch game or words: after the last round that means a whole
    /// new game, so the round counter starts again at 1.
    fn new_round_or_game(&mut self) {
        if matches!(self.phase, Phase::Waiting) {
            // Not started yet: keep showing the START button.
        } else if matches!(self.phase, Phase::GameOver { .. }) {
            self.start_screen();
        } else {
            self.start_round();
        }
    }

    /// New game, waiting on the big START button (so the timer doesn't run yet).
    fn start_screen(&mut self) {
        self.level = 1;
        self.round_no = 1;
        self.scores.clear();
        self.round_scores.clear();
        self.round = None;
        self.round_started = Instant::now();
        self.phase = if self.dict.is_some() { Phase::Waiting } else { Phase::Idle };
    }

    /// START pressed: round 1, level 1, empty leaderboard, timer running.
    fn reset_game(&mut self) {
        self.level = 1;
        self.round_no = 1;
        self.scores.clear();
        self.start_round();
    }

    fn round_remaining(&self) -> Duration {
        self.round_duration.saturating_sub(self.round_started.elapsed())
    }

    fn start_round(&mut self) {
        let Some(dict) = &self.dict else {
            self.phase = Phase::Idle;
            return;
        };
        let st = &self.settings;
        let cfg = RoundCfg {
            level: self.level,
            min_len: st.min_len,
            start_len: st.start_len,
            max_len: st.max_len,
            hint_secs: st.hint_secs,
            shuffle_secs: st.shuffle_secs,
            pass_percent: st.pass_percent,
            avoid: self.recent_words.iter().cloned().collect(),
        };
        match modes::new_round(GameKind::from_name(&st.game), dict, &mut self.rng, &cfg) {
            Some(m) => {
                if let Some(w) = m.main_word() {
                    self.recent_words.push_back(w);
                    while self.recent_words.len() > 10 {
                        self.recent_words.pop_front();
                    }
                }
                self.round = Some(m);
                self.round_started = Instant::now();
                self.round_duration = Duration::from_secs(self.settings.round_secs.max(15));
                self.round_scores.clear();
                self.selftest_sent = false;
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
        let passed = r.passed();
        if passed {
            self.level += 1;
        }
        self.phase = Phase::Results { until: Instant::now() + Duration::from_secs(self.settings.results_secs.max(3)), passed };
    }

    fn handle_chat(&mut self, user: String, color: [u8; 3], text: String) {
        let mut kind = FeedKind::Chat;
        if matches!(self.phase, Phase::Playing) {
            let time_left = self.round_remaining().as_secs_f32() / self.round_duration.as_secs_f32().max(1.0);
            if let Some(r) = &mut self.round {
                for token in strip_emotes(&text).split(|c: char| !c.is_alphabetic()) {
                    let Some(w) = game::normalize(token) else { continue };
                    if w.is_empty() {
                        continue;
                    }
                    match r.guess(&w, &user, color, time_left) {
                        Guess::New { points, counts_word, banner } => {
                            for map in [&mut self.scores, &mut self.round_scores] {
                                let s = map.entry(user.clone()).or_default();
                                s.points += points;
                                s.words += counts_word as u32;
                                s.color = color;
                            }
                            kind = match kind {
                                FeedKind::Correct(p) => FeedKind::Correct(p + points),
                                _ => FeedKind::Correct(points),
                            };
                            if let Some(b) = banner {
                                self.banner = Some((b, PINK, Instant::now()));
                            }
                        }
                        Guess::Already => {
                            if matches!(kind, FeedKind::Chat) {
                                kind = FeedKind::Already;
                            }
                        }
                        Guess::Miss => {}
                    }
                }
            }
        }
        self.feed.push_back(FeedItem { user, color, text, kind });
        while self.feed.len() > 60 {
            self.feed.pop_front();
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        // Chat events.
        let mut events = Vec::new();
        if let Some(k) = &self.kick {
            while let Ok(ev) = k.rx.try_recv() {
                events.push(ev);
            }
        }
        if let Some(t) = &self.twitch {
            while let Ok(ev) = t.rx.try_recv() {
                match ev {
                    kick::KickEvent::Status(s) => {
                        self.twitch_status = s;
                        self.twitch_connected = false;
                    }
                    kick::KickEvent::Connected(_) => {
                        self.twitch_connected = true;
                        self.twitch_status = format!("Reading Twitch chat of {}", self.settings.twitch_channel.trim());
                    }
                    chat => events.push(chat),
                }
            }
        }
        if let Some(c) = &self.cb {
            while let Ok(ev) = c.rx.try_recv() {
                match ev {
                    kick::KickEvent::Status(s) => {
                        self.cb_status = s;
                        self.cb_connected = false;
                    }
                    kick::KickEvent::Connected(_) => {
                        self.cb_connected = true;
                        self.cb_status = format!("Reading Chaturbate chat of {}", chaturbate::user_of(&self.settings.chaturbate_url));
                    }
                    chat => events.push(chat),
                }
            }
        }
        if let Some(c) = &self.sc {
            while let Ok(ev) = c.rx.try_recv() {
                match ev {
                    kick::KickEvent::Status(s) => {
                        self.sc_connected = s.starts_with("Reading");
                        self.sc_status = s;
                    }
                    kick::KickEvent::Connected(_) => self.sc_connected = true,
                    chat => events.push(chat),
                }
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
        if self.selftest && !self.selftest_sent && matches!(self.phase, Phase::Playing) && self.round_started.elapsed() > Duration::from_secs(2) {
            if let Some(r) = &self.round {
                self.selftest_sent = true;
                {
                    let guesses = r.selftest_guesses();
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
                let elapsed = self.round_started.elapsed();
                let out_of_time = self.round_remaining().is_zero();
                let mut over = false;
                if let Some(r) = &mut self.round {
                    r.tick(elapsed, &mut self.rng);
                    over = out_of_time || r.complete();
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
                    self.start_screen();
                }
            }
            Phase::Waiting => {
                // Self-test presses START by itself.
                if self.selftest && self.round_started.elapsed() > Duration::from_secs(3) {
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
                let rounds = self.settings.rounds_per_game.max(1);
                let round_label = if matches!(self.phase, Phase::GameOver { .. }) {
                    "GAME OVER".to_string()
                } else {
                    format!("ROUND {} / {rounds}", self.round_no.min(rounds))
                };
                ui.label(RichText::new(round_label).size(24.0).strong().color(Color32::WHITE));
                ui.add_space(12.0);
                ui.label(RichText::new(format!("LEVEL {}", self.level)).size(24.0).strong().color(PINK));
                ui.add_space(14.0);
                if let (Phase::Playing | Phase::Results { .. }, Some(r)) = (&self.phase, &self.round) {
                    let p = r.progress();
                    ui.label(RichText::new(p.text).size(20.0).color(if p.met { ACCENT } else { Color32::WHITE }));
                    if let Some(g) = p.goal {
                        ui.label(RichText::new(format!(" {g}")).size(15.0).color(MUTED));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Help: opens help.html (how to set up each chat room) in the browser.
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
                    let hot = resp.hovered();
                    ui.painter().circle_filled(r.center(), 12.0, if hot { RED } else { SLOT });
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "?", FontId::proportional(16.0), Color32::WHITE);
                    if resp.on_hover_text("Help: how to set up each chat room").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open_help();
                    }
                    ui.add_space(8.0);
                    // One dot per chat in the site's colour while it is read, grey when not (hover for details).
                    // Right to left: Stripchat, Chaturbate, Twitch, Kick (a chat with no channel set gets no dot).
                    let chats = [
                        ("S", "Stripchat", self.sc_connected, self.sc.is_some(), self.sc_status.clone()),
                        ("C", "Chaturbate", self.cb_connected, !self.settings.chaturbate_url.trim().is_empty(), self.cb_status.clone()),
                        ("T", "Twitch", self.twitch_connected, !self.settings.twitch_channel.trim().is_empty(), self.twitch_status.clone()),
                        ("K", "Kick", self.connected, true, self.kick_status.clone()),
                    ];
                    for (letter, platform, on, set, status) in chats {
                        // Site colours: Stripchat red, Chaturbate orange, Twitch purple, Kick green.
                        let (site, ink) = match letter {
                            "S" => (Color32::from_rgb(0xE8, 0x2C, 0x3C), Color32::WHITE),
                            "C" => (Color32::from_rgb(0xF4, 0x73, 0x21), Color32::WHITE),
                            "T" => (Color32::from_rgb(0x91, 0x46, 0xFF), Color32::WHITE),
                            _ => (Color32::from_rgb(0x53, 0xFC, 0x18), Color32::from_rgb(0x0B, 0x0E, 0x0F)),
                        };
                        if !set {
                            continue;
                        }
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 10.0, if on { site } else { SLOT });
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, letter, FontId::proportional(12.0), if on { ink } else { MUTED });
                        resp.on_hover_text(format!("{platform}: {status}"));
                    }
                    ui.add_space(10.0);
                    if let (Phase::Playing, Some(_)) = (&self.phase, &self.round) {
                        let rem = self.round_remaining().as_secs();
                        let col = if rem <= 10 { PINK } else { Color32::WHITE };
                        ui.label(RichText::new(format!("{}:{:02}", rem / 60, rem % 60)).size(26.0).strong().color(col));
                    }
                });
            });
            // Second line: guess box on the left, game choices and buttons on the right.
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_controls { "Hide controls" } else { "Controls" };
                    let chat_before = self.settings.show_chat;
                    if ui.button(label).clicked() {
                        self.show_controls = !self.show_controls;
                    }
                    ui.checkbox(&mut self.settings.show_chat, "Chat").on_hover_text("Show the chat list on the right");
                    if self.settings.show_chat != chat_before {
                        self.save_settings();
                    }
                    if ui.button("New game").on_hover_text("Start over: round 1, level 1, clear the leaderboard").clicked() {
                        self.start_screen();
                    }
                    let playing = matches!(self.phase, Phase::Playing);
                    if ui.add_enabled(playing, egui::Button::new("End round")).on_hover_text("Stop this round and show the results").clicked() {
                        self.end_round();
                    }
                    self.word_set_combo(ui, "word_set_top", 160.0);
                    self.game_combo(ui);
                    let before = self.settings.rounds_per_game;
                    egui::ComboBox::from_id_salt("rounds_top")
                        .selected_text(if self.settings.rounds_per_game == 1 { "1 round".to_string() } else { format!("{} rounds", self.settings.rounds_per_game) })
                        .width(80.0)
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
                });
            });
            // Third line: word lengths, under the rounds and game choices.
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut changed = false;
                    changed |= ui.add(egui::DragValue::new(&mut self.settings.max_len).range(5..=12).prefix("max letters ")).changed();
                    changed |= ui.add(egui::DragValue::new(&mut self.settings.start_len).range(3..=10).prefix("start letters ")).changed();
                    changed |= ui.add(egui::DragValue::new(&mut self.settings.min_len).range(3..=6).prefix("min word ")).changed();
                    if changed {
                        self.save_settings();
                    }
                });
            });
            ui.add_space(4.0);
            if let (Phase::Playing, Some(_)) = (&self.phase, &self.round) {
                let frac = self.round_remaining().as_secs_f32() / self.round_duration.as_secs_f32().max(1.0);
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
            ui.horizontal_top(|ui| {
                // Left: one row per chat room (more platforms can be added as rows).
                ui.vertical(|ui| {
                    ui.label(RichText::new("CHAT ROOMS").strong().color(PINK));
                    egui::Grid::new("chat_rooms").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
                        // Kick
                        ui.label("Kick");
                        if ui.add_sized([140.0, 22.0], egui::TextEdit::singleline(&mut self.settings.channel).hint_text("channel")).paste_menu().changed() {
                            self.settings.chatroom_id = 0; // look it up again for a new channel
                            changed = true;
                        }
                        let mut id = if self.settings.chatroom_id == 0 { String::new() } else { self.settings.chatroom_id.to_string() };
                        if ui
                            .add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut id).hint_text("chatroom: auto")).paste_menu()
                            .on_hover_text("Kick chatroom ID: found by itself from the channel name; only fill in if that fails")
                            .changed()
                        {
                            self.settings.chatroom_id = id.trim().parse().unwrap_or(0);
                            changed = true;
                        }
                        if self.kick.is_some() {
                            if ui.button("Disconnect").clicked() {
                                self.disconnect();
                            }
                        } else if ui.add_enabled(!self.settings.channel.trim().is_empty(), egui::Button::new("Connect")).clicked() {
                            self.connect(&ctx);
                        }
                        ui.label(RichText::new(truncate(&self.kick_status, 36)).color(MUTED)).on_hover_text(&self.kick_status);
                        ui.end_row();
                        // Twitch
                        ui.label("Twitch");
                        changed |= ui.add_sized([140.0, 22.0], egui::TextEdit::singleline(&mut self.settings.twitch_channel).hint_text("channel")).paste_menu().changed();
                        ui.label("");
                        if self.twitch.is_some() {
                            if ui.button("Disconnect").clicked() {
                                self.disconnect_twitch();
                            }
                        } else if ui.add_enabled(!self.settings.twitch_channel.trim().is_empty(), egui::Button::new("Connect")).clicked() {
                            self.connect_twitch(&ctx);
                        }
                        ui.label(RichText::new(truncate(&self.twitch_status, 36)).color(MUTED)).on_hover_text(&self.twitch_status);
                        ui.end_row();
                        // Chaturbate: the Events API URL holds a private token, so it is shown as dots.
                        ui.label("Chaturbate");
                        let cb_set = !self.settings.chaturbate_url.trim().is_empty();
                        let cb_name = chaturbate::user_of(&self.settings.chaturbate_url);
                        let hint = if cb_set && !cb_name.is_empty() { cb_name.clone() } else { "Events API URL".to_string() };
                        let mut cb_url = self.settings.chaturbate_url.clone();
                        if ui
                            .add_sized([140.0, 22.0], egui::TextEdit::singleline(&mut cb_url).password(true).hint_text(hint)).paste_menu()
                            .on_hover_text("Paste your Events API URL from chaturbate.com/statsapi/authtoken/ (make a token with the Events API permission). It is kept only in settings.json on this PC.")
                            .changed()
                        {
                            self.settings.chaturbate_url = chaturbate::clean_url(&cb_url);
                            changed = true;
                        }
                        ui.label(RichText::new(if cb_name.is_empty() { String::new() } else { cb_name }).color(MUTED));
                        if self.cb.is_some() {
                            if ui.button("Disconnect").clicked() {
                                self.disconnect_cb();
                            }
                        } else if ui.add_enabled(cb_set, egui::Button::new("Connect")).clicked() {
                            self.connect_cb(&ctx);
                        }
                        ui.label(RichText::new(truncate(&self.cb_status, 36)).color(MUTED)).on_hover_text(&self.cb_status);
                        ui.end_row();
                        // Stripchat: read from your own room page in Chrome by the Streaming Games Bridge extension.
                        ui.label("Stripchat").on_hover_text(STRIPCHAT_HELP);
                        ui.horizontal(|ui| {
                            if ui.add_sized([70.0, 22.0], egui::Button::new("Copy key")).on_hover_text("Copies the key; paste it into the Streaming Games Bridge extension in Chrome").clicked() {
                                ctx.copy_text(self.settings.stripchat_key.clone());
                                self.sc_status = "Key copied: paste it in the extension (its icon in Chrome) and Save".into();
                            }
                            if ui.add_sized([62.0, 22.0], egui::Button::new("New key")).on_hover_text("Makes a new key; paste it into the extension again").clicked() {
                                self.settings.stripchat_key = stripchat::new_key();
                                changed = true;
                                if self.sc.is_some() {
                                    self.connect_sc(&ctx);
                                }
                            }
                        });
                        if ui.add_sized([110.0, 22.0], egui::Button::new("Extension folder")).on_hover_text(STRIPCHAT_HELP).clicked() {
                            let _ = std::process::Command::new("explorer").arg(exe_dir().join("extension")).spawn();
                        }
                        if self.sc.is_some() {
                            if ui.button("Disconnect").clicked() {
                                self.disconnect_sc();
                                self.settings.stripchat_on = false;
                                changed = true;
                            }
                        } else if ui.button("Connect").clicked() {
                            self.connect_sc(&ctx);
                            self.settings.stripchat_on = true;
                            changed = true;
                        }
                        ui.label(RichText::new(truncate(&self.sc_status, 36)).color(MUTED)).on_hover_text(&self.sc_status);
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut self.settings.auto_connect, "connect on start").changed();
                        ui.label("Ignore:");
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.ignore_users).desired_width(170.0).hint_text("bot names, comma-separated")).paste_menu()
                            .on_hover_text("Messages from these chat names are left out of the game and the chat list")
                            .changed();
                    });
                });
                ui.separator();
                // Right: game settings and buttons.
                ui.vertical(|ui| {
                    ui.label(RichText::new("GAME").strong().color(PINK));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Words:");
                        self.word_set_combo(ui, "word_set_controls", 190.0);
                        let mut reload = false;
                        if self.settings.word_set == CUSTOM {
                            ui.label("Valid words:");
                            changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.word_list).desired_width(140.0)).paste_menu().changed();
                            ui.label("Scramble from:");
                            changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.base_list).desired_width(140.0)).paste_menu().changed();
                            reload |= ui.button("Load").clicked();
                        }
                        if reload {
                            self.load_dict();
                            changed = true;
                            if self.dict.is_some() {
                                self.new_round_or_game();
                            }
                        }
                        ui.label(RichText::new(&self.dict_msg).color(MUTED));
                    });
                    // Timings.
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::DragValue::new(&mut self.settings.round_secs).range(15..=900).prefix("round ").suffix(" s")).changed();
                        changed |= ui.add(egui::DragValue::new(&mut self.settings.shuffle_secs).range(0..=300).prefix("shuffle every ").suffix(" s")).changed();
                        changed |= ui.add(egui::DragValue::new(&mut self.settings.hint_secs).range(0..=300).prefix("hint every ").suffix(" s")).changed();
                    });
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::DragValue::new(&mut self.settings.pass_percent).range(10..=100).prefix("goal ").suffix(" %")).changed();
                        changed |= ui
                            .checkbox(&mut self.settings.play_local, "Play locally")
                            .on_hover_text("Show the \"type a word\" box and ENTER button, to play on this PC")
                            .changed();
                        if ui.button("Shuffle").clicked() {
                            if let Some(r) = &mut self.round {
                                r.shuffle(&mut self.rng);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Hint").clicked() {
                            if let Some(r) = &mut self.round {
                                r.hint(&mut self.rng);
                            }
                        }
                        if ui.button("End round").clicked() && matches!(self.phase, Phase::Playing) {
                            self.end_round();
                        }
                        if ui.button("New word").clicked() {
                            self.new_round_or_game();
                        }
                        if ui.button("New game").clicked() {
                            self.start_screen();
                        }
                    });
                });
            });
            if changed {
                self.save_settings();
            }
        });
    }

    /// Guess box + Enter button at the bottom of the play area, so the host can play too.
    fn guess_bar(&mut self, ui: &mut egui::Ui) {
        if !self.settings.play_local {
            return;
        }
        egui::Panel::bottom("guess").show_separator_line(false).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 16, right: 16, top: 6, bottom: 18 })).show(ui, |ui| {
            let (box_w, btn_w, h) = (320.0, 110.0, 44.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - box_w - btn_w - 8.0) / 2.0).max(0.0));
                let resp = ui.add_sized(
                    [box_w, h],
                    egui::TextEdit::singleline(&mut self.test_guess)
                        .font(FontId::proportional(24.0))
                        .margin(Vec2::new(12.0, 8.0))
                        .background_color(SLOT)
                        .hint_text(RichText::new("type a word").size(20.0)),
                ).paste_menu();
                let enter_key = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let button = egui::Button::new(RichText::new("ENTER").size(22.0).strong().color(Color32::WHITE)).fill(RED).corner_radius(10.0);
                let clicked = ui.add_sized([btn_w, h], button).clicked();
                if enter_key || clicked {
                    let t = std::mem::take(&mut self.test_guess);
                    if !t.trim().is_empty() {
                        self.handle_chat("host".into(), [200, 200, 255], t);
                    }
                    resp.request_focus();
                }
            });
        });
    }

    /// One-line leaderboard under the top bar: the best players with total and this round.
    fn leaderboard_strip(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("leaderboard").show_separator_line(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin { left: 10, right: 10, top: 0, bottom: 8 })).show(ui, |ui| {
            let mut top: Vec<(&String, &Score)> = self.scores.iter().collect();
            top.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(a.0.cmp(b.0)));
            ui.horizontal(|ui| {
                ui.label(RichText::new("LEADERBOARD").size(15.0).strong().color(PINK));
                ui.add_space(8.0);
                if top.is_empty() {
                    ui.label(RichText::new("Type words in chat to score!").size(16.0).color(MUTED));
                    return;
                }
                for (i, (name, s)) in top.iter().enumerate() {
                    // Stop when the line is full rather than wrapping.
                    if ui.available_width() < 150.0 {
                        break;
                    }
                    if i > 0 {
                        ui.label(RichText::new("·").size(16.0).color(MUTED));
                    }
                    ui.label(RichText::new(format!("{}.", i + 1)).size(16.0).color(MUTED));
                    ui.label(RichText::new(truncate(name, 16)).size(17.0).strong().color(rgb(s.color)));
                    ui.label(RichText::new(s.points.to_string()).size(17.0).strong().color(Color32::WHITE));
                    let this_round = self.round_scores.get(*name).map_or(0, |r| r.points);
                    if this_round > 0 {
                        ui.label(RichText::new(format!("+{this_round}")).size(13.0).color(PINK));
                    }
                }
            });
        });
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        if !self.settings.show_chat {
            return;
        }
        egui::Panel::right("side").resizable(true).default_size(280.0).frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.label(RichText::new("CHAT").size(18.0).strong().color(PINK));
            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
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
                    ui.label(RichText::new(format!("{} points", s.points)).size(22.0).color(Color32::WHITE));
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
            ui.label(RichText::new(format!("Start screen in {left} s")).size(16.0).color(MUTED));
        });
    }

    fn board(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(16)).show(ui, |ui| {
            if let Phase::GameOver { until } = self.phase {
                self.game_over_screen(ui, until);
                return;
            }
            if matches!(self.phase, Phase::Waiting) {
                let area = ui.available_rect_before_wrap();
                let size = Vec2::new(320.0, 120.0);
                let rect = Rect::from_center_size(area.center() - Vec2::new(0.0, 30.0), size);
                let start = egui::Button::new(RichText::new("START").size(56.0).strong().color(Color32::WHITE)).fill(RED).corner_radius(18.0);
                if ui.put(rect, start).clicked() {
                    self.reset_game();
                }
                ui.painter().text(
                    Pos2::new(area.center().x, rect.bottom() + 30.0),
                    Align2::CENTER_CENTER,
                    format!("{} · {}", self.settings.game, self.settings.word_set),
                    FontId::proportional(18.0),
                    MUTED,
                );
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

            // Big tile row (the mode decides what it shows).
            let mut msg_y = r.draw_top(&painter, area, results) + 18.0;

            // Banner / results line.
            let banner_text = match &self.phase {
                Phase::Results { passed, .. } => Some((r.result_banner(*passed, self.level), if *passed { ACCENT } else { Color32::WHITE })),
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
                        format!("Round MVP: {name} ({} pts)", s.points),
                        FontId::proportional(18.0),
                        rgb(s.color),
                    );
                }
                msg_y += 30.0;
            }

            // The rest of the play area.
            let space = Rect::from_min_max(Pos2::new(area.left(), msg_y + 40.0), area.max);
            r.draw_body(&painter, space, results);
        });
    }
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
        self.leaderboard_strip(ui);
        self.controls(ui);
        self.side_panel(ui);
        self.guess_bar(ui);
        self.board(ui);
        // Version number, bottom-right corner (raised by build.ps1 on every build).
        let screen = ctx.content_rect();
        ui.painter().text(
            screen.right_bottom() - Vec2::new(8.0, 6.0),
            Align2::RIGHT_BOTTOM,
            concat!("v", env!("CARGO_PKG_VERSION")),
            FontId::proportional(12.0),
            MUTED,
        );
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
            .with_title("Streaming Games")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 256, height: 256 }),
        ..Default::default()
    };
    eframe::run_native("Streaming Games", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// Right-click menu with Paste for text boxes (egui's own boxes have no right-click menu).
trait PasteMenu {
    fn paste_menu(self) -> Self;
}

impl PasteMenu for egui::Response {
    fn paste_menu(self) -> Self {
        self.context_menu(|ui| {
            if ui.button("Paste").clicked() {
                self.request_focus();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.close();
            }
        });
        self
    }
}
