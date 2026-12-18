//! Word Guess: chat guesses one secret word. Every guess shows which letters are in the
//! right place (deep pink) or in the word but elsewhere (pink). The first letter is given.

use std::collections::HashSet;
use std::time::Duration;

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

use super::{Guess, Mode, Progress, RoundCfg};
use crate::game::{Dict, Rng, show_word};
use crate::style::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Right,
    Elsewhere,
    Absent,
}

struct Row {
    word: String,
    marks: Vec<Mark>,
    user: String,
    color: [u8; 3],
}

pub struct WordGuess {
    word: String,
    /// Positions whose letter is shown at the top.
    known: Vec<bool>,
    rows: Vec<Row>,
    guessed: HashSet<String>,
    valid: HashSet<String>,
    solved: bool,
    hint_secs: u64,
    timed_hints: u64,
    /// A few other words of this length, for self-test mode.
    samples: Vec<String>,
}

/// Wordle-style marks, counting repeated letters correctly.
pub fn marks(secret: &str, guess: &str) -> Vec<Mark> {
    let s: Vec<char> = secret.chars().collect();
    let g: Vec<char> = guess.chars().collect();
    let mut out = vec![Mark::Absent; g.len()];
    let mut left: Vec<char> = Vec::new();
    for i in 0..g.len() {
        if s.get(i) == Some(&g[i]) {
            out[i] = Mark::Right;
        } else if let Some(&c) = s.get(i) {
            left.push(c);
        }
    }
    for i in 0..g.len() {
        if out[i] != Mark::Right {
            if let Some(p) = left.iter().position(|&c| c == g[i]) {
                out[i] = Mark::Elsewhere;
                left.remove(p);
            }
        }
    }
    out
}

impl WordGuess {
    #[cfg(test)]
    pub fn word_len(&self) -> usize {
        self.word.len()
    }

    pub fn new(dict: &Dict, rng: &mut Rng, cfg: &RoundCfg) -> Option<WordGuess> {
        // Start letters (at least 4) at level 1–2, then one more every two levels, up to max letters.
        let start = cfg.start_len.max(4);
        let want = (start + (cfg.level as usize - 1) / 2).min(cfg.max_len.max(start));
        let mut len = want;
        let mut pool = dict.base_words_of_len(len);
        for l in (4..want).rev().chain(want + 1..=cfg.max_len.max(want + 1)) {
            if pool.len() >= 5 {
                break;
            }
            len = l;
            pool = dict.base_words_of_len(len);
        }
        if pool.is_empty() {
            return None;
        }
        let fresh: Vec<&str> = pool.iter().copied().filter(|w| !cfg.avoid.iter().any(|a| a == w)).collect();
        let pick = if fresh.is_empty() { &pool } else { &fresh };
        let word = pick[rng.below(pick.len())].to_string();
        let valid: HashSet<String> = dict.words_of_len(len).into_iter().map(str::to_string).collect();
        let all: Vec<&String> = valid.iter().collect();
        let samples = (0..3).map(|_| all[rng.below(all.len())].clone()).collect();
        let mut known = vec![false; len];
        known[0] = true;
        Some(WordGuess {
            word,
            known,
            rows: Vec::new(),
            guessed: HashSet::new(),
            valid,
            solved: false,
            hint_secs: cfg.hint_secs,
            timed_hints: 0,
            samples,
        })
    }

    fn reveal_one(&mut self, rng: &mut Rng) {
        // Always leave at least two letters to guess.
        let hidden: Vec<usize> = (0..self.known.len()).filter(|&i| !self.known[i]).collect();
        if hidden.len() > 2 {
            let i = hidden[rng.below(hidden.len())];
            self.known[i] = true;
        }
    }
}

impl Mode for WordGuess {
    fn main_word(&self) -> Option<String> {
        Some(self.word.clone())
    }

    fn progress(&self) -> Progress {
        let n = self.rows.len();
        Progress {
            text: format!("{}-letter word", self.word.len()),
            goal: Some(format!("({n} {})", if n == 1 { "guess" } else { "guesses" })),
            met: self.solved,
        }
    }

    fn guess(&mut self, word: &str, user: &str, color: [u8; 3], time_left: f32) -> Guess {
        if self.solved || word.len() != self.word.len() || !self.valid.contains(word) {
            return Guess::Miss;
        }
        if !self.guessed.insert(word.to_string()) {
            return Guess::Already;
        }
        let m = marks(&self.word, word);
        // One point for every letter position this guess reveals first.
        let mut new_letters = 0;
        for (i, mark) in m.iter().enumerate() {
            if *mark == Mark::Right && !self.known[i] {
                self.known[i] = true;
                new_letters += 1;
            }
        }
        self.rows.push(Row { word: word.to_string(), marks: m, user: user.to_string(), color });
        if word == self.word {
            self.solved = true;
            self.known.iter_mut().for_each(|k| *k = true);
            let len = self.word.len() as u32;
            // Faster is worth more: 2 points a letter, plus up to 3 more a letter for speed.
            let points = len * 2 + (len as f32 * 3.0 * time_left.clamp(0.0, 1.0)).round() as u32;
            let banner = Some(format!("{user} guessed {}!", show_word(&self.word)));
            return Guess::New { points, counts_word: true, banner };
        }
        if new_letters > 0 {
            Guess::New { points: new_letters, counts_word: false, banner: None }
        } else {
            Guess::Miss
        }
    }

    fn tick(&mut self, elapsed: Duration, rng: &mut Rng) {
        if self.hint_secs > 0 && !self.solved && elapsed.as_secs() / self.hint_secs > self.timed_hints {
            self.reveal_one(rng);
            self.timed_hints += 1;
        }
    }

    fn complete(&self) -> bool {
        self.solved
    }

    fn passed(&self) -> bool {
        self.solved
    }

    fn hint(&mut self, rng: &mut Rng) {
        self.reveal_one(rng);
    }

    fn selftest_guesses(&self) -> Vec<String> {
        let mut g = self.samples.clone();
        g.push(self.word.clone());
        g
    }

    fn draw_top(&self, painter: &Painter, area: Rect, results: bool) -> f32 {
        let (tile, gap, mut x) = tile_row(area, self.word.len());
        for (i, c) in self.word.chars().enumerate() {
            let rect = Rect::from_min_size(Pos2::new(x, area.top()), Vec2::splat(tile));
            if results {
                big_tile(painter, rect, Some(c), PINK);
            } else if self.known[i] {
                big_tile(painter, rect, Some(c), TILE);
            } else {
                big_tile(painter, rect, None, SLOT);
            }
            x += tile + gap;
        }
        area.top() + tile
    }

    fn draw_body(&self, painter: &Painter, area: Rect, _results: bool) {
        if self.rows.is_empty() {
            painter.text(
                Pos2::new(area.center().x, area.top() + 20.0),
                Align2::CENTER_CENTER,
                format!("Type a {}-letter word in chat!", self.word.len()),
                FontId::proportional(20.0),
                MUTED,
            );
            return;
        }
        let len = self.word.len() as f32;
        let s = ((area.width() * 0.6) / (len * 1.08)).min(44.0);
        let row_h = s + 8.0;
        let fit = ((area.height() / row_h).floor() as usize).max(1);
        let row_w = len * (s + 4.0);
        let x0 = area.center().x - row_w / 2.0;
        // Newest guess on top.
        for (r, row) in self.rows.iter().rev().take(fit).enumerate() {
            let y = area.top() + r as f32 * row_h;
            for (i, (c, mark)) in row.word.chars().zip(&row.marks).enumerate() {
                let rect = Rect::from_min_size(Pos2::new(x0 + i as f32 * (s + 4.0), y), Vec2::splat(s));
                let (fill, col) = match mark {
                    Mark::Right => (RED, Color32::WHITE),
                    Mark::Elsewhere => (PINK, Color32::WHITE),
                    Mark::Absent => (SLOT, MUTED),
                };
                small_box(painter, rect, Some((c, col)), fill);
            }
            painter.text(
                Pos2::new(x0 + row_w + 10.0, y + s / 2.0),
                Align2::LEFT_CENTER,
                truncate(&row.user, 18),
                FontId::proportional((s * 0.4).max(11.0)),
                rgb(row.color),
            );
        }
    }

    fn result_banner(&self, passed: bool, next_level: u32) -> String {
        if passed {
            format!("SOLVED! Next: level {next_level}")
        } else {
            format!("Nobody got it: the word was {}", show_word(&self.word))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Mark::*, marks};

    #[test]
    fn marks_count_repeats() {
        assert_eq!(marks("apple", "apple"), vec![Right; 5]);
        assert_eq!(marks("apple", "paper"), vec![Elsewhere, Elsewhere, Right, Elsewhere, Absent]);
        // Only one L in "world": the second L in "hello" is absent.
        assert_eq!(marks("world", "hello"), vec![Absent, Absent, Absent, Right, Elsewhere]);
    }
}
