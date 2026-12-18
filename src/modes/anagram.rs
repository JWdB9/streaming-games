//! Anagram: one scrambled word; chat finds every word that can be made from its letters.

use std::time::{Duration, Instant};

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

use super::{Guess, Mode, Progress, RoundCfg};
use crate::game::{Dict, Rng};
use crate::style::*;

pub struct Found {
    pub user: String,
    pub color: [u8; 3],
}

pub struct Answer {
    pub word: String,
    pub found: Option<Found>,
    /// Letters shown as hints (from the start of the word).
    pub hint: usize,
}

pub struct Anagram {
    base: String,
    letters: Vec<char>,
    answers: Vec<Answer>,
    pass_percent: u32,
    hint_secs: u64,
    shuffle_secs: u64,
    /// Timed hints given so far (manual hints are not counted).
    timed_hints: u64,
    last_shuffle: Instant,
}

impl Anagram {
    pub fn new(dict: &Dict, rng: &mut Rng, cfg: &RoundCfg) -> Option<Anagram> {
        // Short start words (e.g. 3 letters) lower the minimum word length to match.
        let want = cfg.base_len().max(3);
        let top = cfg.max_len.max(want).max(6);
        let min_len = cfg.min_len.max(3).min(want);
        // Try the level's length first, then longer ones up to max letters, then shorter ones.
        // A word is only taken if it gives at least 6 answers; short words with few answers
        // are kept only as a last resort (otherwise the same small word keeps coming back).
        let lens: Vec<usize> = (want..=top).chain((3..want).rev()).collect();
        let mut made: Option<(String, Vec<String>)> = None;
        for len in lens {
            if let Some(m) = dict.make_round(rng, len, min_len.min(len), 40, &cfg.avoid) {
                if m.1.len() >= 6 {
                    made = Some(m);
                    break;
                }
                if made.as_ref().is_none_or(|b| m.1.len() > b.1.len()) {
                    made = Some(m);
                }
            }
        }
        let (base, answers) = made?;
        let mut letters: Vec<char> = base.chars().collect();
        // Never show the base word itself in order.
        for _ in 0..10 {
            rng.shuffle(&mut letters);
            if letters.iter().collect::<String>() != base {
                break;
            }
        }
        Some(Anagram {
            base,
            letters,
            answers: answers.into_iter().map(|word| Answer { word, found: None, hint: 0 }).collect(),
            pass_percent: cfg.pass_percent,
            hint_secs: cfg.hint_secs,
            shuffle_secs: cfg.shuffle_secs,
            timed_hints: 0,
            last_shuffle: Instant::now(),
        })
    }

    #[cfg(test)]
    pub fn answer_count(&self) -> usize {
        self.answers.len()
    }

    #[cfg(test)]
    pub fn base_word(&self) -> &str {
        &self.base
    }

    fn found_count(&self) -> usize {
        self.answers.iter().filter(|a| a.found.is_some()).count()
    }

    fn goal(&self) -> usize {
        goal(self.answers.len(), self.pass_percent)
    }

    /// Reveals one more letter of a random unfound word (never completing it).
    fn give_hint(&mut self, rng: &mut Rng) {
        let open: Vec<usize> = (0..self.answers.len())
            .filter(|&i| self.answers[i].found.is_none() && self.answers[i].hint + 1 < self.answers[i].word.len())
            .collect();
        if !open.is_empty() {
            // Prefer the longest words: they are the hardest.
            let max = open.iter().map(|&i| self.answers[i].word.len()).max().unwrap_or(0);
            let longest: Vec<usize> = open.into_iter().filter(|&i| self.answers[i].word.len() == max).collect();
            let i = longest[rng.below(longest.len())];
            self.answers[i].hint += 1;
        }
    }
}

pub fn goal(total: usize, pct: u32) -> usize {
    ((total as u32 * pct).div_ceil(100) as usize).max(1).min(total)
}

impl Mode for Anagram {
    fn main_word(&self) -> Option<String> {
        Some(self.base.clone())
    }

    fn progress(&self) -> Progress {
        let need = self.goal();
        let found = self.found_count();
        Progress { text: format!("{found} / {} words", self.answers.len()), goal: Some(format!("(goal {need})")), met: found >= need }
    }

    fn guess(&mut self, word: &str, user: &str, color: [u8; 3], _time_left: f32) -> Guess {
        if word.len() < 3 {
            return Guess::Miss;
        }
        let base_len = self.base.len();
        match self.answers.iter_mut().find(|a| a.word == word) {
            Some(a) if a.found.is_some() => Guess::Already,
            Some(a) => {
                a.found = Some(Found { user: user.to_string(), color });
                let full = a.word.len() == base_len;
                let len = a.word.len() as u32;
                // Longer words are worth more; using every letter doubles it.
                let points = if full { len * 2 } else { len };
                let banner = full.then(|| format!("{user} found the full word {}!", crate::game::show_word(&a.word)));
                Guess::New { points, counts_word: true, banner }
            }
            None => Guess::Miss,
        }
    }

    fn tick(&mut self, elapsed: Duration, rng: &mut Rng) {
        if self.shuffle_secs > 0 && self.last_shuffle.elapsed() >= Duration::from_secs(self.shuffle_secs) {
            self.shuffle(rng);
        }
        if self.hint_secs > 0 && elapsed.as_secs() / self.hint_secs > self.timed_hints {
            self.give_hint(rng);
            self.timed_hints += 1;
        }
    }

    fn complete(&self) -> bool {
        self.answers.iter().all(|a| a.found.is_some())
    }

    fn passed(&self) -> bool {
        self.found_count() >= self.goal()
    }

    fn shuffle(&mut self, rng: &mut Rng) {
        rng.shuffle(&mut self.letters);
        self.last_shuffle = Instant::now();
    }

    fn hint(&mut self, rng: &mut Rng) {
        self.give_hint(rng);
    }

    fn selftest_guesses(&self) -> Vec<String> {
        let mut g: Vec<String> = self.answers.iter().step_by(3).map(|a| a.word.clone()).collect();
        g.push(self.base.clone());
        g
    }

    fn draw_top(&self, painter: &Painter, area: Rect, results: bool) -> f32 {
        let (tile, gap, mut x) = tile_row(area, self.letters.len());
        let letters: Vec<char> = if results { self.base.chars().collect() } else { self.letters.clone() };
        for c in letters {
            let rect = Rect::from_min_size(Pos2::new(x, area.top()), Vec2::splat(tile));
            big_tile(painter, rect, Some(c), if results { PINK } else { TILE });
            x += tile + gap;
        }
        area.top() + tile
    }

    fn draw_body(&self, painter: &Painter, space: Rect, results: bool) {
        // Find the largest box size at which every answer fits.
        let words: Vec<usize> = self.answers.iter().map(|a| a.word.len()).collect();
        let mut s = 34.0;
        let (positions, _) = loop {
            let l = layout_slots(&words, s, space.width());
            if l.1 <= space.height() || s <= 12.0 {
                break l;
            }
            s -= 1.0;
        };
        for (a, p) in self.answers.iter().zip(positions) {
            let origin = space.min + p;
            for (i, ch) in a.word.chars().enumerate() {
                let rect = Rect::from_min_size(origin + Vec2::new(i as f32 * (s + 2.0), 0.0), Vec2::splat(s));
                let (fill, text) = match (&a.found, results) {
                    (Some(_), _) => (RED, Some((ch, Color32::WHITE))),
                    (None, true) => (SLOT, Some((ch, PINK))),
                    (None, false) if i < a.hint => (SLOT, Some((ch, PINK))),
                    _ => (SLOT, None),
                };
                small_box(painter, rect, text, fill);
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
    }

    fn result_banner(&self, passed: bool, next_level: u32) -> String {
        if passed { format!("LEVEL PASSED! Next: level {next_level}") } else { "Not enough words, try this level again".into() }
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
