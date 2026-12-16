//! Game modes. The window, top bar, leaderboard, chat and rounds are shared; a mode only
//! decides what a round is, which chat words score, and what the play area shows.

use std::time::Duration;

use eframe::egui::{Painter, Rect};

use crate::game::{Dict, Rng};

pub mod anagram;
pub mod guess;
pub mod search;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameKind {
    Anagram,
    WordGuess,
    WordSearch,
}

impl GameKind {
    pub const ALL: [GameKind; 3] = [GameKind::Anagram, GameKind::WordGuess, GameKind::WordSearch];

    pub fn name(self) -> &'static str {
        match self {
            GameKind::Anagram => "Anagram",
            GameKind::WordGuess => "Word Guess",
            GameKind::WordSearch => "Word Search",
        }
    }

    pub fn from_name(s: &str) -> GameKind {
        Self::ALL.into_iter().find(|k| k.name() == s).unwrap_or(GameKind::Anagram)
    }
}

/// Settings a mode needs to set up a round.
pub struct RoundCfg {
    pub level: u32,
    pub min_len: usize,
    pub start_len: usize,
    pub max_len: usize,
    pub hint_secs: u64,
    pub shuffle_secs: u64,
    pub pass_percent: u32,
}

impl RoundCfg {
    /// Word length for this level: one letter longer every two levels.
    pub fn base_len(&self) -> usize {
        (self.start_len + (self.level as usize - 1) / 2).min(self.max_len.max(self.start_len))
    }
}

pub enum Guess {
    /// Points scored; `counts_word` adds one to the player's word count;
    /// `banner` is shown big for a few seconds.
    New { points: u32, counts_word: bool, banner: Option<String> },
    Already,
    Miss,
}

/// Top-bar progress: main text, optional goal text, and whether the goal is met.
pub struct Progress {
    pub text: String,
    pub goal: Option<String>,
    pub met: bool,
}

pub trait Mode {
    fn progress(&self) -> Progress;
    /// A normalized chat word. `time_left` is the part of the round still to go (1.0 … 0.0).
    fn guess(&mut self, word: &str, user: &str, color: [u8; 3], time_left: f32) -> Guess;
    /// Called every frame while the round runs.
    fn tick(&mut self, _elapsed: Duration, _rng: &mut Rng) {}
    /// True when nothing is left to find (the round ends early).
    fn complete(&self) -> bool;
    /// Did the round reach its goal (next level)?
    fn passed(&self) -> bool;
    fn shuffle(&mut self, _rng: &mut Rng) {}
    fn hint(&mut self, _rng: &mut Rng) {}
    /// Words fake players type in self-test mode.
    fn selftest_guesses(&self) -> Vec<String>;
    /// Draws the big tile row at the top of `area`; returns the y just below it.
    fn draw_top(&self, painter: &Painter, area: Rect, results: bool) -> f32;
    /// Draws the rest of the play area.
    fn draw_body(&self, painter: &Painter, area: Rect, results: bool);
    /// Line shown on the results screen.
    fn result_banner(&self, passed: bool, next_level: u32) -> String;
}

pub fn new_round(kind: GameKind, dict: &Dict, rng: &mut Rng, cfg: &RoundCfg) -> Option<Box<dyn Mode>> {
    match kind {
        GameKind::Anagram => anagram::Anagram::new(dict, rng, cfg).map(|m| Box::new(m) as Box<dyn Mode>),
        GameKind::WordGuess => guess::WordGuess::new(dict, rng, cfg).map(|m| Box::new(m) as Box<dyn Mode>),
        GameKind::WordSearch => search::WordSearch::new(dict, rng, cfg).map(|m| Box::new(m) as Box<dyn Mode>),
    }
}
