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
    /// Words used in recent rounds; a mode picks another if it can.
    pub avoid: Vec<String>,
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
    /// The round's main word (scrambled word, word to guess), kept so it is not repeated soon.
    fn main_word(&self) -> Option<String> {
        None
    }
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
    /// A line below the play area. A game that has one shows the messages there too, so the play
    /// area gets the space above.
    fn line_below(&self) -> Option<String> {
        None
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn cfg(level: u32, min_len: usize, start_len: usize, max_len: usize) -> RoundCfg {
        RoundCfg { level, min_len, start_len, max_len, hint_secs: 0, shuffle_secs: 0, pass_percent: 50, avoid: Vec::new() }
    }

    /// Every word list, every game, a few letter settings: rounds can be made and follow them.
    #[test]
    fn letter_settings_in_each_game() {
        let lists = [("words_a1", "base_words_a1"), ("words_b1", "base_words_b1"), ("words_common", "base_words"), ("words_es_a1", "base_words_es_a1"), ("words_es", "base_words_es")];
        let mut rng = Rng::new();
        for (w, b) in lists {
            let mut d = Dict::load(std::path::Path::new(&format!("lists/{w}.txt"))).unwrap();
            d.set_base_list(std::path::Path::new(&format!("lists/{b}.txt"))).unwrap();
            for (min, start, max) in [(3, 3, 6), (4, 4, 9), (3, 5, 12)] {
                // Anagram: at least 6 answers, and not the same word every round.
                let mut bases = HashSet::new();
                for level in [1, 1, 1, 1, 1, 5] {
                    let mut c = cfg(level, min, start, max);
                    c.avoid = bases.iter().cloned().collect();
                    let a = anagram::Anagram::new(&d, &mut rng, &c).unwrap();
                    assert!(a.answer_count() >= 6, "{w} {min}/{start}/{max}: {} has {} answers", a.base_word(), a.answer_count());
                    bases.insert(a.base_word().to_string());
                }
                assert!(bases.len() == 6, "{w} {min}/{start}/{max}: same words {bases:?}");
                // Word Search: lengths inside min..max, and one word of max letters.
                let s = search::WordSearch::new(&d, &mut rng, &cfg(1, min, start, max)).unwrap();
                let lens: Vec<usize> = s.word_list().iter().map(|w| w.len()).collect();
                assert!(lens.iter().all(|&l| l >= min && l <= max.max(min + 2)), "{w} {min}/{start}/{max}: {lens:?}");
                assert_eq!(lens.iter().max(), Some(&max.max(min + 2)), "{w} {min}/{start}/{max}: {lens:?}");
                // Word Guess: start letters (at least 4) at level 1.
                let g = guess::WordGuess::new(&d, &mut rng, &cfg(1, min, start, max)).unwrap();
                assert_eq!(g.word_len(), start.max(4), "{w} {min}/{start}/{max}");
            }
        }
    }
}
