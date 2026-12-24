#![windows_subsystem = "windows"]

mod game;
mod kick;
mod twitch;
mod chaturbate;
mod stripchat;
mod modes;
mod style;
mod wheel;
mod obs;
mod stage;
mod shortcut;
mod tips;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use serde::{Deserialize, Serialize};

use game::{Dict, Rng};
use modes::{GameKind, Guess, Mode, RoundCfg};
use style::*;

/// One tab of wheel items or tip menu lines.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct WheelList {
    name: String,
    /// One item per line.
    items: String,
}

/// Tabs with wheel items, and with tip menus.
const WHEEL_TABS: usize = 3;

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
    /// The single item list of v1.1.27 and older; only read, to fill the first tab.
    #[serde(skip_serializing)]
    wheel_items: String,
    wheel_lists: Vec<WheelList>,
    /// Tab in use, from 0.
    wheel_tab: usize,
    /// Put chat names on the wheel (they type !join) instead of the items.
    wheel_chat: bool,
    wheel_shown: bool,
    tip_lists: Vec<WheelList>,
    /// Tip menu in use, from 0.
    tip_tab: usize,
    /// Line above the tip menu; empty = none.
    tip_title: String,
    /// Text size of the tip menu in percent.
    tip_size: u32,
    /// Green background for OBS (Chroma Key) instead of see-through.
    wheel_green: bool,
    /// Big SPIN button under the wheel.
    wheel_button: bool,
    /// Bright colours on the wheel instead of pink and plum.
    wheel_colorful: bool,
    /// Take the winner off the wheel after each spin.
    wheel_remove: bool,
    wheel_secs: u32,
    wheel_size: f32,
    wheel_pos: Option<[f32; 2]>,
    /// Shortcuts that work in every program; empty = none.
    wheel_spin_key: String,
    wheel_show_key: String,
    /// Key in the OBS link; made on first start.
    wheel_web_key: String,
    /// The OBS link also works on other PCs in the network.
    wheel_web_lan: bool,
    /// Plum background behind the word games in OBS; off = see-through.
    obs_background: bool,
    /// Where the tip menu is in OBS: a name from OBS_SIDES. The rest is always in the middle.
    obs_side: String,
    /// First start: ask for a desktop shortcut, until answered.
    ask_shortcut: bool,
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
            ignore_users: IGNORED_BOTS.into(),
            wheel_items: "cookie\n2 cookies\n3 cookies".into(),
            wheel_lists: Vec::new(),
            wheel_tab: 0,
            wheel_chat: false,
            wheel_shown: false,
            tip_lists: Vec::new(),
            tip_tab: 0,
            tip_title: "TIP MENU".into(),
            tip_size: 100,
            wheel_green: false,
            wheel_button: true,
            wheel_colorful: false,
            wheel_remove: false,
            wheel_secs: 6,
            wheel_size: 420.0,
            wheel_pos: None,
            wheel_spin_key: "Ctrl+Alt+S".into(),
            wheel_show_key: "Ctrl+Alt+W".into(),
            wheel_web_key: String::new(),
            wheel_web_lan: false,
            obs_background: true,
            obs_side: OBS_SIDES[0].0.into(),
            ask_shortcut: false, // only set when there are no settings yet
        }
    }
}

impl Settings {
    /// A bot list that was never changed gets the bots added since.
    fn fix_ignored_bots(&mut self) {
        if OLD_IGNORED_BOTS.contains(&self.ignore_users.trim()) {
            self.ignore_users = IGNORED_BOTS.into();
        }
    }

    /// Always three tabs; an older single list becomes the first one.
    fn fix_wheel_lists(&mut self) {
        if self.wheel_lists.is_empty() {
            self.wheel_lists.push(WheelList { name: "Wheel 1".into(), items: std::mem::take(&mut self.wheel_items) });
        }
        while self.wheel_lists.len() < WHEEL_TABS {
            self.wheel_lists.push(WheelList { name: format!("Wheel {}", self.wheel_lists.len() + 1), items: String::new() });
        }
        self.wheel_lists.truncate(WHEEL_TABS);
        self.wheel_tab = self.wheel_tab.min(WHEEL_TABS - 1);
    }

    /// Always three tip menus; the first one starts with an example.
    fn fix_tip_lists(&mut self) {
        while self.tip_lists.len() < WHEEL_TABS {
            let items = if self.tip_lists.is_empty() { "10 say hello\n25 song request\n50 dance\n100 spin the wheel" } else { "" };
            self.tip_lists.push(WheelList { name: format!("Menu {}", self.tip_lists.len() + 1), items: items.into() });
        }
        self.tip_lists.truncate(WHEEL_TABS);
        self.tip_tab = self.tip_tab.min(WHEEL_TABS - 1);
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
/// Chat bots ignored from the start; Controls > Ignore changes the list.
const IGNORED_BOTS: &str = "StreamElements, BotRix, harmony.fan, Harmony";
/// The same list in v1.1.34 and v1.1.35.
const OLD_IGNORED_BOTS: [&str; 2] = ["StreamElements", "StreamElements, BotRix"];
/// Choice in the game dropdown that is no word game.
const WHEEL: &str = "Spin Wheel";
/// The other one.
const TIP_MENU: &str = "Tip Menu";
const CUSTOM: &str = "Custom";
/// Places for the picture in OBS, from 0 (left) to 1 (right).
const OBS_SIDES: [(&str, f32); 3] = [("Left", 0.0), ("Middle", 0.5), ("Right", 1.0)];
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
    /// Example round shown behind START, and the settings it was made for.
    preview: Option<(String, Box<dyn Mode>)>,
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
    wheel: wheel::Shared,
    hotkeys: wheel::Hotkeys,
    wheel_web: obs::Server,
    obs_feed: std::sync::Arc<obs::Feed>,
    /// Hidden egui that draws the word games for OBS.
    stage_ctx: egui::Context,
    /// The text size the tip menu was last drawn at (1 is normal).
    tip_used: std::cell::Cell<f32>,
    /// "Copied" shows for a moment after Copy link.
    link_copied: Option<Instant>,
    /// The desktop already had a shortcut when the program started.
    shortcut_exists: bool,
    /// Why making the shortcut failed.
    shortcut_error: Option<String>,
    /// Chat names that typed !join.
    joined: Vec<String>,
    /// Winners taken off the wheel ("Take the winner off"): per tab, and last for chat names.
    won: [Vec<String>; WHEEL_TABS + 1],
    /// Wheel place on the screen when the program started.
    wheel_first_pos: Option<[f32; 2]>,
    /// Size or place of the wheel changed at this time; saved when it stays put.
    wheel_moved: Option<Instant>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        let first_start = !settings_path().exists();
        let settings: Settings = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let mut settings = settings;
        settings.ask_shortcut |= first_start;
        settings.chaturbate_url = chaturbate::clean_url(&settings.chaturbate_url);
        let new_key = settings.stripchat_key.is_empty() || settings.wheel_web_key.is_empty();
        for key in [&mut settings.stripchat_key, &mut settings.wheel_web_key] {
            if key.is_empty() {
                *key = stripchat::new_key();
            }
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
        let stage_ctx = egui::Context::default();
        for ctx in [&cc.egui_ctx, &stage_ctx] {
            ctx.set_theme(egui::ThemePreference::Dark);
            ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
        }

        settings.fix_ignored_bots();
        settings.fix_wheel_lists();
        settings.fix_tip_lists();
        settings.wheel_size = settings.wheel_size.clamp(wheel::MIN_SIZE, wheel::MAX_SIZE);
        settings.wheel_secs = settings.wheel_secs.clamp(2, 30);
        let mut the_wheel = wheel::Wheel::new(settings.wheel_size);
        the_wheel.shown = settings.wheel_shown;
        the_wheel.button = settings.wheel_button;
        let hotkeys = wheel::Hotkeys::start(&settings.wheel_spin_key, &settings.wheel_show_key, cc.egui_ctx.clone());
        let wheel_first_pos = settings.wheel_pos;

        let the_wheel: wheel::Shared = std::sync::Arc::new(std::sync::Mutex::new(the_wheel));
        let obs_feed = std::sync::Arc::new(obs::Feed::default());
        let wheel_web = obs::start(the_wheel.clone(), obs_feed.clone(), settings.wheel_web_key.clone(), settings.wheel_web_lan);

        let mut app = App {
            wheel: the_wheel,
            hotkeys,
            wheel_web,
            obs_feed,
            stage_ctx,
            tip_used: std::cell::Cell::new(1.0),
            link_copied: None,
            shortcut_exists: shortcut::exists(),
            shortcut_error: None,
            joined: Vec::new(),
            won: Default::default(),
            wheel_first_pos,
            wheel_moved: None,
            settings,
            dict: None,
            dict_msg: String::new(),
            rng: Rng::new(),
            round: None,
            preview: None,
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
        if app.dict.is_some() && app.word_game() {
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

    /// First start: offers a shortcut on the desktop.
    fn shortcut_question(&mut self, ctx: &egui::Context) {
        if !self.settings.ask_shortcut || self.selftest {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("shortcut_question")).frame(egui::Frame::window(&ctx.global_style()).inner_margin(18)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                let (title, text, yes) = if self.shortcut_exists {
                    ("Update the desktop shortcut?", "Your desktop already has a Streaming Games shortcut. It can open this copy of the program from now on.", "Yes, update it")
                } else {
                    ("Add a shortcut to your desktop?", "Then you can start Streaming Games from there.", "Yes, add it")
                };
                ui.label(RichText::new(title).size(22.0).strong().color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(RichText::new(text).size(15.0));
                if let Some(e) = &self.shortcut_error {
                    ui.label(RichText::new(format!("That didn't work: {e}")).color(PINK));
                }
                ui.add_space(12.0);
                ui.columns(2, |c| {
                    let size = Vec2::new(c[0].available_width(), 40.0);
                    let label = |t: &str| RichText::new(t).size(17.0).color(Color32::WHITE);
                    for (ui, (text, fill, value)) in c.iter_mut().zip([(yes, RED, true), ("No thanks", SLOT, false)]) {
                        ui.vertical_centered_justified(|ui| {
                            if ui.add(egui::Button::new(label(text)).fill(fill).min_size(size)).clicked() {
                                answer = Some(value);
                            }
                        });
                    }
                });
            });
        });
        let Some(yes) = answer else { return };
        if yes && let Err(e) = shortcut::create() {
            self.shortcut_error = Some(e);
            return;
        }
        self.settings.ask_shortcut = false;
        self.save_settings();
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

    /// "Spin Wheel" is picked in the game dropdown: no rounds, words or levels.
    fn wheel_mode(&self) -> bool {
        self.settings.game == WHEEL
    }

    fn tips_mode(&self) -> bool {
        self.settings.game == TIP_MENU
    }

    /// A game with words and rounds is picked, not the wheel or the tip menu.
    fn word_game(&self) -> bool {
        !self.wheel_mode() && !self.tips_mode()
    }

    /// Game mode dropdown; picking another game starts a new round of it.
    fn game_combo(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.game.clone();
        egui::ComboBox::from_id_salt("game_top").selected_text(&self.settings.game).width(110.0).show_ui(ui, |ui| {
            for k in GameKind::ALL {
                ui.selectable_value(&mut self.settings.game, k.name().to_string(), k.name());
            }
            ui.separator();
            ui.selectable_value(&mut self.settings.game, WHEEL.to_string(), WHEEL);
            ui.selectable_value(&mut self.settings.game, TIP_MENU.to_string(), TIP_MENU);
        });
        if self.settings.game != before {
            self.save_settings();
            if !self.word_game() || before == WHEEL || before == TIP_MENU {
                self.start_screen();
                self.show_controls = false;
            } else {
                self.new_round_or_game();
            }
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
        if !self.word_game() || matches!(self.phase, Phase::Waiting) {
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
        self.preview = None; // another example each time
        self.round_started = Instant::now();
        self.phase = if self.dict.is_some() && self.word_game() { Phase::Waiting } else { Phase::Idle };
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

    fn round_cfg(&self) -> RoundCfg {
        let st = &self.settings;
        RoundCfg {
            level: self.level,
            min_len: st.min_len,
            start_len: st.start_len,
            max_len: st.max_len,
            hint_secs: st.hint_secs,
            shuffle_secs: st.shuffle_secs,
            pass_percent: st.pass_percent,
            avoid: self.recent_words.iter().cloned().collect(),
        }
    }

    /// Makes the example round for behind START: other words than the real round will have,
    /// with a few already found, so it shows how the game works.
    fn make_preview(&mut self) {
        let st = &self.settings;
        let key = format!("{}|{}|{}|{}|{}|{}", st.game, st.word_list, st.base_list, st.min_len, st.start_len, st.max_len);
        if self.preview.as_ref().is_some_and(|p| p.0 == key) {
            return;
        }
        self.preview = None;
        let cfg = self.round_cfg();
        let Some(dict) = &self.dict else { return };
        let Some(mut m) = modes::new_round(GameKind::from_name(&self.settings.game), dict, &mut self.rng, &cfg) else { return };
        for (w, user) in m.selftest_guesses().into_iter().zip(["viewer1", "viewer2", "viewer3"]) {
            m.guess(&w, user, name_color(user), 1.0);
        }
        // The real round must not start with the word that was just on show.
        if let Some(w) = m.main_word() {
            self.recent_words.push_back(w);
        }
        self.preview = Some((key, m));
    }

    fn start_round(&mut self) {
        let Some(dict) = &self.dict else {
            self.phase = Phase::Idle;
            return;
        };
        let cfg = self.round_cfg();
        match modes::new_round(GameKind::from_name(&self.settings.game), dict, &mut self.rng, &cfg) {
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

    // ---------- spin wheel ----------

    fn wheel_visible(&mut self, ctx: &egui::Context, on: bool) {
        wheel::lock(&self.wheel).shown = on;
        // Sent as a command too: the main window may be minimized and not drawing.
        ctx.send_viewport_cmd_to(wheel::viewport_id(), egui::ViewportCommand::Visible(on));
        ctx.request_repaint_of(wheel::viewport_id());
        self.settings.wheel_shown = on;
        self.save_settings();
    }

    fn wheel_spin(&mut self, ctx: &egui::Context) {
        self.wheel_items(true);
        let started = wheel::lock(&self.wheel).start(&mut self.rng, self.settings.wheel_secs as f32);
        let shown = wheel::lock(&self.wheel).shown;
        // The main window shows the wheel itself, unless it is minimized or shows a word game.
        let here = self.wheel_mode() && ctx.input(|i| i.viewport().minimized) != Some(true);
        if started && !shown && !here {
            self.wheel_visible(ctx, true);
        }
        ctx.request_repaint_of(wheel::viewport_id());
    }

    /// Which winners belong to what is on the wheel now.
    fn wheel_slot(&self) -> usize {
        if self.settings.wheel_chat { WHEEL_TABS } else { self.settings.wheel_tab }
    }

    /// Puts the current items on the wheel; not while it turns. `now`: also when it still
    /// shows the winner.
    fn wheel_items(&mut self, now: bool) {
        let mut w = wheel::lock(&self.wheel);
        if w.spinning() || (w.busy() && !now) {
            return;
        }
        let all = if self.settings.wheel_chat { self.joined.clone() } else { wheel::parse_items(&self.settings.wheel_lists[self.settings.wheel_tab].items) };
        let items = if self.settings.wheel_remove { wheel::without(&all, &self.won[self.wheel_slot()]) } else { all };
        if w.items != items {
            w.items = items;
            w.clear_winner();
        }
    }

    /// Shortcuts, clicks on the wheel, and its size and place.
    fn wheel_tick(&mut self, ctx: &egui::Context) {
        while let Ok(a) = self.hotkeys.rx.try_recv() {
            match a {
                wheel::Action::Spin => self.wheel_spin(ctx),
                wheel::Action::Show => {
                    let on = !wheel::lock(&self.wheel).shown;
                    self.wheel_visible(ctx, on);
                }
            }
        }
        if std::mem::take(&mut wheel::lock(&self.wheel).open_asked) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let (asked, finished, shown, size, pos) = {
            let mut w = wheel::lock(&self.wheel);
            w.green = self.settings.wheel_green;
            w.button = self.settings.wheel_button;
            w.colorful = self.settings.wheel_colorful;
            w.side = self.obs_side();
            w.update(Instant::now());
            (std::mem::take(&mut w.spin_asked), w.finished.take(), w.shown, w.size, w.pos.map(|p| [p.x, p.y]))
        };
        if asked {
            self.wheel_spin(ctx);
        }
        if let Some(name) = finished
            && self.settings.wheel_remove
        {
            let slot = self.wheel_slot();
            self.won[slot].push(name);
        }
        self.wheel_items(false);
        if shown != self.settings.wheel_shown {
            // Hidden with the wheel's own menu.
            self.settings.wheel_shown = shown;
            self.save_settings();
        }
        if size != self.settings.wheel_size || (pos.is_some() && pos != self.settings.wheel_pos) {
            self.settings.wheel_size = size;
            self.settings.wheel_pos = pos.or(self.settings.wheel_pos);
            self.wheel_moved = Some(Instant::now());
        }
        if self.wheel_moved.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            self.wheel_moved = None;
            self.save_settings();
        }
    }

    /// Only the tip menu can be at a side; the games and the wheel are in the middle.
    fn obs_side(&self) -> f32 {
        if !self.tips_mode() {
            return 0.5;
        }
        OBS_SIDES.iter().find(|s| s.0 == self.settings.obs_side).unwrap_or(&OBS_SIDES[0]).1
    }

    /// Link for OBS; in the wheel settings and in Controls. True when a setting changed.
    fn obs_row(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let side = self.settings.obs_side.clone();
        ui.horizontal(|ui| {
            ui.label("OBS:");
            let copied = self.link_copied.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
            if ui
                .button(if copied { "Copied!" } else { "Copy link" })
                .on_hover_text("In OBS: add a Browser source, paste this link, width 600 and height 600. It shows the game, the wheel or the tip menu, whichever you picked.")
                .clicked()
            {
                ui.ctx().copy_text(obs::link(&self.settings.wheel_web_key, self.settings.wheel_web_lan));
                self.link_copied = Some(Instant::now());
            }
            let mut restart = ui
                .checkbox(&mut self.settings.wheel_web_lan, "Also other PCs")
                .on_hover_text("The link also works on other computers in your own network. Windows may ask to allow it: choose private networks. Copy the link again after ticking this.")
                .changed();
            if ui.button("New link").on_hover_text("The old link stops working").clicked() {
                self.settings.wheel_web_key = stripchat::new_key();
                restart = true;
            }
            if restart {
                changed = true;
                self.link_copied = None;
                self.wheel_web = obs::start(self.wheel.clone(), self.obs_feed.clone(), self.settings.wheel_web_key.clone(), self.settings.wheel_web_lan);
            }
            if self.word_game() {
                changed |= ui.checkbox(&mut self.settings.obs_background, "Background").on_hover_text("Plum background behind the word game in OBS; off = see-through").changed();
            }
            if self.tips_mode() {
                egui::ComboBox::from_id_salt("obs_side")
                    .selected_text(&self.settings.obs_side)
                    .width(64.0)
                    .show_ui(ui, |ui| {
                        for (name, _) in OBS_SIDES {
                            ui.selectable_value(&mut self.settings.obs_side, name.to_string(), name);
                        }
                    })
                    .response
                    .on_hover_text("Side of the OBS picture the tip menu is on");
            }
            changed |= self.settings.obs_side != side;
            let problem = self.wheel_web.problem.lock().map(|p| p.clone()).unwrap_or_default();
            ui.label(RichText::new(problem).color(PINK));
        });
        changed
    }

    fn wheel_panel(&mut self, ui: &mut egui::Ui) {
        if !self.wheel_mode() || self.show_controls {
            return;
        }
        let ctx = ui.ctx().clone();
        egui::Panel::bottom("wheel_panel").frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            let mut changed = false;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("WHEEL ITEMS").strong().color(PINK));
                    if self.settings.wheel_chat {
                        ui.set_width(260.0);
                        ui.label(format!("{} joined with !join", self.joined.len()));
                        egui::ScrollArea::vertical().id_salt("joined").max_height(100.0).show(ui, |ui| {
                            ui.label(RichText::new(self.joined.join(", ")).color(MUTED));
                        });
                        if ui.button("Clear names").clicked() {
                            self.joined.clear();
                            let slot = self.wheel_slot();
                            self.won[slot].clear();
                        }
                    } else {
                        // No other tab while it spins: the winner has to come from the list it started with.
                        let spinning = wheel::lock(&self.wheel).spinning();
                        let hover = "One item per line. Type a line twice to double its chance.";
                        let set = &mut self.settings;
                        let (tab, edited) = list_tabs(ui, "Wheel", &mut set.wheel_lists, &mut set.wheel_tab, !spinning, 5, "one item per line", hover);
                        if tab {
                            self.wheel_items(true);
                        }
                        changed |= tab || edited;
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(RichText::new("SPIN WHEEL").strong().color(PINK));
                    ui.horizontal(|ui| {
                        let (shown, spinning, status) = {
                            let w = wheel::lock(&self.wheel);
                            (w.shown, w.spinning(), w.status())
                        };
                        if ui.add_enabled(!spinning, egui::Button::new("Spin")).clicked() {
                            self.wheel_spin(&ctx);
                        }
                        if ui.button(if shown { "Hide wheel" } else { "Show wheel" }).clicked() {
                            self.wheel_visible(&ctx, !shown);
                        }
                        if ui.button("Only the wheel").on_hover_text("Show the wheel and minimize this window. To come back: right-click the wheel, Open program").clicked() {
                            self.wheel_visible(&ctx, true);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        if ui.button("Reset place").on_hover_text("Bring the wheel back to the top left of the main screen").clicked() {
                            self.wheel_visible(&ctx, true);
                            ctx.send_viewport_cmd_to(wheel::viewport_id(), egui::ViewportCommand::OuterPosition(Pos2::new(60.0, 60.0)));
                        }
                        ui.label(RichText::new(truncate(&status, 40)).color(MUTED));
                    });
                    ui.horizontal(|ui| {
                        let before = self.settings.wheel_chat;
                        ui.radio_value(&mut self.settings.wheel_chat, false, "My items");
                        ui.radio_value(&mut self.settings.wheel_chat, true, "Chat names (!join)");
                        if self.settings.wheel_chat != before {
                            let slot = self.wheel_slot();
                            self.won[slot].clear();
                            changed = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::DragValue::new(&mut self.settings.wheel_secs).range(2..=30).prefix("spin ").suffix(" s")).changed();
                        changed |= ui.checkbox(&mut self.settings.wheel_colorful, "Colourful").on_hover_text("Bright colours instead of pink and plum, also in OBS").changed();
                        changed |= ui.checkbox(&mut self.settings.wheel_button, "SPIN button").on_hover_text("Big SPIN button under the wheel, for who forgets the shortcut").changed();
                        changed |= ui.checkbox(&mut self.settings.wheel_green, "Green background").on_hover_text("For OBS: remove the green with a Chroma Key filter").changed();
                        if ui.checkbox(&mut self.settings.wheel_remove, "Take the winner off").on_hover_text("Each winner leaves the wheel; your list stays as it is").changed() {
                            let slot = self.wheel_slot();
                            self.won[slot].clear();
                            changed = true;
                        }
                        if !self.won[self.wheel_slot()].is_empty() && ui.button("Put winners back").clicked() {
                            let slot = self.wheel_slot();
                            self.won[slot].clear();
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut keys = false;
                        for (label, key) in [("Spin:", &mut self.settings.wheel_spin_key), ("Show / hide:", &mut self.settings.wheel_show_key)] {
                            ui.label(label);
                            let r = ui.add(egui::TextEdit::singleline(key).desired_width(110.0).hint_text("no shortcut")).on_hover_text("Works in every program. Example: Ctrl+Alt+S. Press Enter to use it.");
                            changed |= r.changed();
                            keys |= r.lost_focus();
                        }
                        if keys {
                            self.hotkeys = wheel::Hotkeys::start(&self.settings.wheel_spin_key, &self.settings.wheel_show_key, ctx.clone());
                        }
                    });
                    changed |= self.obs_row(ui);
                    let problem = self.hotkeys.problem.lock().map(|p| p.clone()).unwrap_or_default();
                    if problem.is_empty() {
                        ui.label(RichText::new("In chat, only you can spin it: type !spin").color(MUTED));
                    } else {
                        ui.label(RichText::new(problem).color(PINK));
                    }
                });
            });
            if changed {
                self.save_settings();
            }
        });
    }

    fn tips_panel(&mut self, ui: &mut egui::Ui) {
        if !self.tips_mode() || self.show_controls {
            return;
        }
        egui::Panel::bottom("tips_panel").frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            let mut changed = false;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("TIP MENU ITEMS").strong().color(PINK));
                    let hover = "One line per tip: the amount first, then what they get. Example: 25 song request";
                    let set = &mut self.settings;
                    let (tab, edited) = list_tabs(ui, "Menu", &mut set.tip_lists, &mut set.tip_tab, true, 12, "25 song request", hover);
                    changed |= tab || edited;
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(RichText::new("TIP MENU").strong().color(PINK));
                    ui.horizontal(|ui| {
                        ui.label("Title:");
                        changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.tip_title).desired_width(220.0).char_limit(40).hint_text("no title")).paste_menu().changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Text size:");
                        let size = ui.add(egui::Slider::new(&mut self.settings.tip_size, 40..=200).step_by(5.0).suffix("%"));
                        changed |= size.drag_stopped() || (size.changed() && !size.dragged());
                        if ui.button("Reset").clicked() {
                            self.settings.tip_size = 100;
                            changed = true;
                        }
                        let used = (self.tip_used.get() * 100.0).round() as u32;
                        if used < self.settings.tip_size {
                            ui.label(RichText::new(format!("{used}% is the largest that fits")).color(MUTED));
                        }
                    });
                    changed |= self.obs_row(ui);
                    ui.label(RichText::new("OBS shows only the text of the tab you picked, without a background.").color(MUTED));
                    let lines = wheel::parse_items(&self.settings.tip_lists[self.settings.tip_tab].items).len();
                    if lines > tips::MAX_LINES {
                        ui.label(RichText::new(format!("Only the first {} of {lines} lines fit.", tips::MAX_LINES)).color(PINK));
                    }
                });
            });
            if changed {
                self.save_settings();
            }
        });
    }

    /// The tip menu in the square picture `full`.
    fn paint_tips(&self, p: &egui::Painter, full: Rect) {
        let set = &self.settings;
        let items = wheel::parse_items(&set.tip_lists[set.tip_tab].items);
        let scale = set.tip_size.clamp(40, 200) as f32 / 100.0;
        self.tip_used.set(tips::draw(p, tips::room(full), &set.tip_title, &items, scale, self.obs_side() == 1.0));
    }

    /// `host`: the message is from the streamer.
    fn handle_chat(&mut self, ctx: &egui::Context, user: String, color: [u8; 3], text: String, host: bool) {
        match text.trim().to_lowercase().as_str() {
            "!spin" if host => self.wheel_spin(ctx),
            "!join" if self.settings.wheel_chat && self.joined.len() < wheel::MAX_ITEMS && !self.joined.contains(&user) => self.joined.push(user.clone()),
            _ => {}
        }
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
                kick::KickEvent::Chat { user, color, text, host } => {
                    if is_ignored(&self.settings.ignore_users, &user) {
                        continue;
                    }
                    let c = color.as_deref().and_then(parse_hex).unwrap_or_else(|| name_color(&user));
                    self.handle_chat(ctx, user, c, text, host);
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
                        self.handle_chat(ctx, user, c, format!("is it {g}?"), false);
                    }
                    self.handle_chat(ctx, "alice".into(), name_color("alice"), "[emote:37226:KEKW] nice".into(), false);
                }
            }
        }

        self.wheel_tick(ctx);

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
        self.obs_tick();
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    // ---------- drawing ----------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").frame(egui::Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let rounds = self.settings.rounds_per_game.max(1);
                let wheel = self.wheel_mode();
                let round_label = if wheel {
                    "SPIN WHEEL".to_string()
                } else if self.tips_mode() {
                    "TIP MENU".to_string()
                } else if matches!(self.phase, Phase::GameOver { .. }) {
                    "GAME OVER".to_string()
                } else {
                    format!("ROUND {} / {rounds}", self.round_no.min(rounds))
                };
                ui.label(RichText::new(round_label).size(24.0).strong().color(Color32::WHITE));
                ui.add_space(12.0);
                if wheel {
                    let status = wheel::lock(&self.wheel).status();
                    ui.label(RichText::new(truncate(&status, 40)).size(20.0).color(PINK));
                } else if self.tips_mode() {
                    ui.label(RichText::new(truncate(self.settings.tip_lists[self.settings.tip_tab].name.trim(), 40)).size(20.0).color(PINK));
                } else {
                    ui.label(RichText::new(format!("LEVEL {}", self.level)).size(24.0).strong().color(PINK));
                }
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
                    let words = self.word_game(); // the wheel and the tip menu have no rounds or words
                    ui.checkbox(&mut self.settings.show_chat, "Chat").on_hover_text("Show the chat list on the right");
                    if self.settings.show_chat != chat_before {
                        self.save_settings();
                    }
                    if ui.add_enabled(words, egui::Button::new("New game")).on_hover_text("Start over: round 1, level 1, clear the leaderboard").clicked() {
                        self.start_screen();
                    }
                    let playing = matches!(self.phase, Phase::Playing);
                    if ui.add_enabled(playing, egui::Button::new("End round")).on_hover_text("Stop this round and show the results").clicked() {
                        self.end_round();
                    }
                    ui.add_enabled_ui(words, |ui| self.word_set_combo(ui, "word_set_top", 160.0));
                    self.game_combo(ui);
                    if !words {
                        ui.disable();
                    }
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
                    if !self.word_game() {
                        ui.disable();
                    }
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
                // Left: the stream: one row per chat room, the OBS link and the ignored bots.
                ui.vertical(|ui| {
                    ui.label(RichText::new("STREAM SETUP").strong().color(PINK));
                    let rooms = egui::Grid::new("chat_rooms").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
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
                        ui.separator();
                        changed |= self.obs_row(ui);
                    });
                    ui.horizontal_top(|ui| {
                        ui.label("Ignore").on_hover_text("Bots: their messages are left out of the game and the chat list");
                        let left = ui.cursor().left() - rooms.response.rect.left();
                        let width = (rooms.response.rect.width() - left).clamp(300.0, 520.0);
                        changed |= egui::Frame::new()
                            .stroke(egui::Stroke::new(1.0, PINK))
                            .corner_radius(4.0)
                            .show(ui, |ui| ui.add(egui::TextEdit::multiline(&mut self.settings.ignore_users).desired_rows(2).desired_width(width).hint_text("Type bot names here, separated by commas")).paste_menu())
                            .inner
                            .on_hover_text("Messages from these chat names are left out of the game and the chat list. Separate them with commas.")
                            .changed();
                    });
                });
                ui.separator();
                // Right: game settings and buttons.
                ui.vertical(|ui| {
                    ui.label(RichText::new("GAME SETUP").strong().color(PINK));
                    if !self.word_game() {
                        ui.disable();
                    }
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
        if !self.settings.play_local || !self.word_game() {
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
                        let ctx = ui.ctx().clone();
                        self.handle_chat(&ctx, "host".into(), [200, 200, 255], t, true);
                    }
                    resp.request_focus();
                }
            });
        });
    }

    /// One-line leaderboard under the top bar: the best players with total and this round.
    fn leaderboard_strip(&mut self, ui: &mut egui::Ui) {
        if !self.word_game() {
            return;
        }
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
            if self.wheel_mode() {
                wheel::board(ui, &self.wheel);
                return;
            }
            if self.tips_mode() {
                // The same shape as in OBS, in the middle.
                let space = ui.available_rect_before_wrap();
                let k = (space.width() / stage::SIZE.x).min(space.height() / stage::SIZE.y);
                self.paint_tips(ui.painter(), Rect::from_center_size(space.center(), stage::SIZE * k));
                return;
            }
            if let Phase::GameOver { until } = self.phase {
                self.game_over_screen(ui, until);
                return;
            }
            if matches!(self.phase, Phase::Waiting) {
                let area = ui.available_rect_before_wrap();
                self.make_preview();
                self.paint_preview(ui.painter(), area);
                let size = Vec2::new(320.0, 120.0);
                let rect = Rect::from_center_size(area.center() - Vec2::new(0.0, 30.0), size);
                let start = egui::Button::new(RichText::new("START").size(56.0).strong().color(Color32::WHITE)).fill(RED).corner_radius(18.0);
                if ui.put(rect, start).clicked() {
                    self.reset_game();
                }
                // On a dark plate, so it stays readable over the example.
                let g = ui.painter().layout_no_wrap(format!("{} · {}", self.settings.game, self.settings.word_set), FontId::proportional(18.0), Color32::WHITE);
                let plate = Rect::from_center_size(Pos2::new(area.center().x, rect.bottom() + 30.0), g.size() + Vec2::new(28.0, 14.0));
                ui.painter().rect_filled(plate, 10.0, PANEL);
                ui.painter().galley(plate.center() - g.size() / 2.0, g, Color32::WHITE);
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
            self.paint_round(r.as_ref(), ui.painter(), ui.available_rect_before_wrap());
        });
    }

    /// The round itself, in the window and for OBS.
    fn paint_round(&self, r: &dyn Mode, painter: &egui::Painter, area: Rect) {
        let results = matches!(self.phase, Phase::Results { .. });

        // Big tile row (the mode decides what it shows).
        let top = r.draw_top(painter, area, results);
        let below = r.line_below();
        let mut msg_y = if below.is_some() { area.bottom() - if results { 60.0 } else { 30.0 } } else { top + 18.0 };
        let play_bottom = if below.is_some() { msg_y - 4.0 } else { area.bottom() };

        // Banner / results line.
        let banner_text = match &self.phase {
            Phase::Results { passed, .. } => Some((r.result_banner(*passed, self.level), if *passed { ACCENT } else { Color32::WHITE })),
            _ => self.banner.as_ref().filter(|b| b.2.elapsed() < Duration::from_secs(5)).map(|b| (b.0.clone(), b.1)),
        }
        .or_else(|| below.clone().map(|t| (t, Color32::WHITE)));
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
        let play_top = if below.is_some() { top } else { msg_y + 40.0 };
        let space = Rect::from_min_max(Pos2::new(area.left(), play_top), Pos2::new(area.right(), play_bottom));
        r.draw_body(painter, space, results);
    }

    /// The faint example round of before START.
    fn paint_preview(&self, painter: &egui::Painter, area: Rect) {
        if let Some((_, m)) = &self.preview {
            let mut p = painter.clone();
            p.set_opacity(0.25);
            let mut space = area;
            space.min.y = m.draw_top(&p, area, false);
            if let Some(t) = m.line_below() {
                space.max.y -= 34.0;
                p.text(Pos2::new(area.center().x, area.bottom() - 18.0), Align2::CENTER_CENTER, t, FontId::proportional(24.0), Color32::WHITE);
            } else {
                space.min.y += 58.0;
            }
            m.draw_body(&p, space, false);
        }
    }

    /// Keeps the OBS page up to date with the word game; only while a page is open.
    fn obs_tick(&mut self) {
        if self.wheel_mode() {
            self.obs_feed.set_game(None);
        } else if self.obs_feed.watched() && self.tips_mode() {
            let ctx = self.stage_ctx.clone();
            let full = Rect::from_min_size(Pos2::ZERO, stage::SIZE);
            let area = tips::room(full);
            let picture = stage::picture(&ctx, true, self.obs_side(), |ui| {
                let from = ui.painter().add(egui::Shape::Noop);
                self.paint_tips(ui.painter(), full);
                let x = stage::reach(ui, from);
                if x.min <= x.max {
                    stage::shift(ui, from, (area.width() - x.span()).max(0.0) * self.obs_side() + area.left() - x.min);
                }
            });
            self.obs_feed.set_game(Some(picture));
        } else if self.obs_feed.watched() {
            if matches!(self.phase, Phase::Waiting) {
                self.make_preview();
            }
            let ctx = self.stage_ctx.clone();
            let picture = stage::picture(&ctx, !self.settings.obs_background, self.obs_side(), |ui| self.paint_stage(ui));
            self.obs_feed.set_game(Some(picture));
        } else if !self.obs_feed.has_game() {
            self.obs_feed.set_game(Some(stage::empty()));
        }
    }

    /// The word game as OBS shows it: no buttons or settings, only what viewers need.
    fn paint_stage(&self, ui: &mut egui::Ui) {
        let p = ui.painter().clone();
        let full = Rect::from_min_size(Pos2::ZERO, stage::SIZE);
        if self.settings.obs_background {
            p.rect_filled(full, 24.0, BG);
        }
        let area = full.shrink(20.0);
        if let Phase::GameOver { until } = self.phase {
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| self.game_over_screen(ui, until));
            return;
        }
        let board = Rect::from_min_max(Pos2::new(area.left(), area.top() + 62.0), Pos2::new(area.right(), area.bottom() - 36.0));
        match (&self.phase, &self.round) {
            (Phase::Waiting, _) => self.paint_preview(&p, board),
            (_, Some(r)) => self.paint_round(r.as_ref(), &p, board),
            _ => {}
        }
        // Text after text on one line; returns where the next one starts.
        let line = |x: f32, y: f32, t: String, size: f32, c: Color32| p.text(Pos2::new(x, y), Align2::LEFT_CENTER, t, FontId::proportional(size), c).right();
        let y = area.top() + 16.0;
        let rounds = self.settings.rounds_per_game.max(1);
        // Left to right: (text, size, colour, space before it). The part from `split` on is on the right.
        let mut head = vec![
            (format!("ROUND {} / {rounds}", self.round_no.min(rounds)), 26.0, Color32::WHITE, 0.0),
            (format!("LEVEL {}", self.level), 26.0, PINK, 16.0),
        ];
        let split = head.len();
        if let (Phase::Playing | Phase::Results { .. }, Some(r)) = (&self.phase, &self.round) {
            let g = r.progress();
            head.push((g.text, 22.0, if g.met { ACCENT } else { Color32::WHITE }, 20.0));
            if let Some(goal) = g.goal {
                head.push((goal, 16.0, MUTED, 8.0));
            }
        }
        if let (Phase::Playing, Some(_)) = (&self.phase, &self.round) {
            let left = self.round_remaining();
            let secs = left.as_secs();
            let c = if secs <= 10 { PINK } else { Color32::WHITE };
            head.push((format!("{}:{:02}", secs / 60, secs % 60), 34.0, c, 20.0));
            let frac = left.as_secs_f32() / self.round_duration.as_secs_f32().max(1.0);
            let mut bar = Rect::from_min_size(Pos2::new(area.left(), y + 26.0), Vec2::new(area.width(), 6.0));
            p.rect_filled(bar, 3.0, SLOT);
            bar.set_width(area.width() * frac);
            p.rect_filled(bar, 3.0, if frac < 0.15 { RED } else { PINK });
        }
        // Smaller when it doesn't fit.
        let wide = |part: &[(String, f32, Color32, f32)]| part.iter().map(|(t, size, c, gap)| gap + p.layout_no_wrap(t.clone(), FontId::proportional(*size), *c).size().x).sum::<f32>();
        let k = (area.width() / wide(&head)).min(1.0);
        let right = area.right() - wide(&head[split..]) * k;
        let mut x = area.left();
        for (i, (t, size, c, gap)) in head.into_iter().enumerate() {
            if i == split {
                x = right;
            }
            x = line(x + gap * k, y, t, size * k, c);
        }
        // Leaderboard along the bottom.
        let y = area.bottom() - 10.0;
        let mut top: Vec<(&String, &Score)> = self.scores.iter().collect();
        top.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(a.0.cmp(b.0)));
        if top.is_empty() {
            line(area.left(), y, "Type words in chat to score!".into(), 22.0, MUTED);
        }
        let mut x = area.left();
        for (i, (name, s)) in top.iter().enumerate().take(5) {
            // Only whole entries: stop when the next one doesn't fit.
            let text = format!("{}.{}{}", i + 1, truncate(name, 14), s.points);
            if x + 16.0 + p.layout_no_wrap(text, FontId::proportional(22.0), MUTED).size().x > area.right() {
                break;
            }
            x = line(x, y, format!("{}.", i + 1), 20.0, MUTED);
            x = line(x + 8.0, y, truncate(name, 14), 22.0, rgb(s.color));
            x = line(x + 8.0, y, s.points.to_string(), 22.0, Color32::WHITE) + 24.0;
        }
        if matches!(self.phase, Phase::Waiting) {
            let size = Vec2::new(420.0, 130.0);
            let plate = Rect::from_center_size(board.center(), size);
            p.rect_filled(plate, 18.0, RED);
            p.text(plate.center() - Vec2::new(0.0, 18.0), Align2::CENTER_CENTER, &self.settings.game, FontId::proportional(48.0), Color32::WHITE);
            p.text(plate.center() + Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, "Starting soon", FontId::proportional(22.0), Color32::WHITE);
        }
    }
}

/// Three tabs, each with a name and a list of lines (wheel items, tip menus). Returns whether
/// another tab was picked and whether something was typed. `may_switch`: the tabs can be clicked.
#[allow(clippy::too_many_arguments)]
fn list_tabs(ui: &mut egui::Ui, kind: &str, lists: &mut [WheelList], tab: &mut usize, may_switch: bool, rows: usize, hint: &str, hover: &str) -> (bool, bool) {
    let before = *tab;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(may_switch, |ui| {
            for (i, l) in lists.iter().enumerate() {
                let name = if l.name.trim().is_empty() { format!("{kind} {}", i + 1) } else { truncate(l.name.trim(), 12) };
                ui.selectable_value(tab, i, name);
            }
        });
    });
    let list = &mut lists[*tab];
    ui.horizontal(|ui| {
        ui.label("Tab name:");
        changed |= ui.add(egui::TextEdit::singleline(&mut list.name).desired_width(180.0).char_limit(24)).paste_menu().changed();
    });
    let height = rows as f32 * 15.0 + 10.0;
    egui::ScrollArea::vertical().id_salt((kind, "scroll", *tab)).max_height(height).min_scrolled_height(height).show(ui, |ui| {
        changed |= ui
            .add(egui::TextEdit::multiline(&mut list.items).id_salt((kind, "items", *tab)).desired_width(260.0).desired_rows(rows).hint_text(hint))
            .paste_menu()
            .on_hover_text(hover)
            .changed();
    });
    (*tab != before, changed)
}

/// True if `user` is in the comma-separated `list` (case and a leading @ ignored).
fn is_ignored(list: &str, user: &str) -> bool {
    let norm = |s: &str| s.trim().trim_start_matches('@').to_lowercase();
    let user = norm(user);
    list.split([',', '\n']).map(norm).any(|n| !n.is_empty() && n == user)
}

#[cfg(test)]
mod tests {
    #[test]
    fn wheel_tabs() {
        // Settings of an older version: its list becomes the first tab.
        let mut s: super::Settings = serde_json::from_str(r#"{"wheel_items":"kaas\nbrood"}"#).unwrap();
        s.fix_wheel_lists();
        assert_eq!((s.wheel_lists.len(), s.wheel_lists[0].items.as_str(), s.wheel_lists[2].name.as_str()), (3, "kaas\nbrood", "Wheel 3"));
        // Saved and loaded again: same lists, also an emptied first tab.
        s.wheel_lists[0].items.clear();
        s.wheel_lists[1].items = "a\nb".into();
        s.wheel_tab = 1;
        let mut s: super::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.fix_wheel_lists();
        assert_eq!((s.wheel_lists[0].items.as_str(), s.wheel_lists[1].items.as_str(), s.wheel_tab), ("", "a\nb", 1));
    }

    #[test]
    fn tip_tabs() {
        let mut s = super::Settings::default();
        s.fix_tip_lists();
        assert_eq!((s.tip_lists.len(), s.tip_lists[2].name.as_str()), (3, "Menu 3"));
        // Saved and loaded again: an emptied first menu stays empty.
        s.tip_lists[0].items.clear();
        s.tip_tab = 7;
        let mut s: super::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.fix_tip_lists();
        assert_eq!((s.tip_lists[0].items.as_str(), s.tip_tab), ("", 2));
    }

    #[test]
    fn ignore_list() {
        for (old, new) in [("StreamElements", super::IGNORED_BOTS), ("StreamElements, BotRix", super::IGNORED_BOTS), ("", ""), ("StreamElements, me", "StreamElements, me")] {
            let mut s = super::Settings { ignore_users: old.into(), ..Default::default() };
            s.fix_ignored_bots();
            assert_eq!(s.ignore_users, new);
        }
        let l = super::IGNORED_BOTS;
        assert!(super::is_ignored(l, "streamelements"));
        assert!(super::is_ignored(l, "@StreamElements"));
        assert!(super::is_ignored(l, "BOTRIX"));
        assert!(super::is_ignored(l, "Harmony.fan") && super::is_ignored(l, "harmony"));
        assert!(super::is_ignored("a,\nbob\ncarl", "bob") && super::is_ignored("a,\nbob\ncarl", "carl"));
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
    /// Runs before every `ui`, and also while the window is minimized and not drawn.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    /// The wheel window is see-through; the main window covers itself with its panels.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        wheel::show_window(&ctx, &self.wheel, self.wheel_first_pos);
        self.top_bar(ui);
        self.leaderboard_strip(ui);
        self.controls(ui);
        self.wheel_panel(ui);
        self.tips_panel(ui);
        self.side_panel(ui);
        self.guess_bar(ui);
        self.board(ui);
        self.shortcut_question(&ctx);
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
            // Needed for the see-through wheel window; this window itself is fully covered.
            .with_transparent(true)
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
