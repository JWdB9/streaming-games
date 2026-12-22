//! Word Search: a letter grid hides words from the list; chat types the words they spot.
//! Found words light up in the grid and fill in their slots with the finder's name.

use std::time::Duration;

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

use super::{Guess, Mode, Progress, RoundCfg};
use crate::game::{Dict, Rng};
use crate::modes::anagram::goal;
use crate::style::*;

struct Placed {
    word: String,
    cells: Vec<usize>,
    found: Option<(String, [u8; 3])>,
    hinted: bool,
}

pub struct WordSearch {
    n: usize,
    grid: Vec<char>,
    words: Vec<Placed>,
    pass_percent: u32,
    hint_secs: u64,
    timed_hints: u64,
}

impl WordSearch {
    #[cfg(test)]
    pub fn word_list(&self) -> Vec<&str> {
        self.words.iter().map(|p| p.word.as_str()).collect()
    }

    pub fn new(dict: &Dict, rng: &mut Rng, cfg: &RoundCfg) -> Option<WordSearch> {
        let lvl = cfg.level as usize;
        // Bigger grid, more words and more directions as the level goes up.
        // Word lengths come from min word .. max letters; the grid grows to fit the longest.
        let min_word = cfg.min_len.clamp(3, 8);
        let max_word = cfg.max_len.clamp(min_word + 2, 12);
        let n = (10 + (lvl - 1) / 2).min(14).max(max_word);
        let count = (8 + (lvl - 1) / 2).min(12);
        let dirs: &[(i32, i32)] = match lvl {
            1 | 2 => &[(1, 0), (0, 1)],
            3 | 4 => &[(1, 0), (0, 1), (1, 1), (1, -1)],
            _ => &[(1, 0), (0, 1), (1, 1), (1, -1), (-1, 0), (0, -1), (-1, -1), (-1, 1)],
        };
        let mut pool: Vec<&str> = (min_word..=max_word).flat_map(|l| dict.base_words_of_len(l)).collect();
        if pool.len() < count {
            return None;
        }
        for _attempt in 0..8 {
            // Pick distinct words, none inside another (so one find never gives away two).
            rng.shuffle(&mut pool);
            // Always hide one word of the full max-letters length, if the list has one.
            if let Some(i) = pool.iter().position(|w| w.len() == max_word) {
                pool.swap(0, i);
            }
            let mut chosen: Vec<&str> = Vec::new();
            for w in pool.iter().copied() {
                if chosen.len() == count {
                    break;
                }
                if chosen.iter().all(|c| !c.contains(w) && !w.contains(c)) {
                    chosen.push(w);
                }
            }
            chosen.sort_by_key(|w| std::cmp::Reverse(w.len()));
            let mut grid: Vec<Option<char>> = vec![None; n * n];
            let mut words = Vec::new();
            for w in chosen {
                if let Some(cells) = place(&mut grid, n, w, dirs, rng) {
                    words.push(Placed { word: w.to_string(), cells, found: None, hinted: false });
                }
            }
            if words.len() < count.min(6) {
                continue;
            }
            // Fill the gaps with letters from the hidden words, so the grid looks like them.
            let letters: Vec<char> = words.iter().flat_map(|p| p.word.chars()).collect();
            let grid = grid.into_iter().map(|c| c.unwrap_or_else(|| letters[rng.below(letters.len())])).collect();
            words.sort_by(|a, b| a.word.len().cmp(&b.word.len()).then(a.word.cmp(&b.word)));
            return Some(WordSearch { n, grid, words, pass_percent: cfg.pass_percent, hint_secs: cfg.hint_secs, timed_hints: 0 });
        }
        None
    }

    fn found_count(&self) -> usize {
        self.words.iter().filter(|w| w.found.is_some()).count()
    }

    /// Marks the first letter of a random unfound word in the grid and its slot.
    fn give_hint(&mut self, rng: &mut Rng) {
        let open: Vec<usize> = (0..self.words.len()).filter(|&i| self.words[i].found.is_none() && !self.words[i].hinted).collect();
        if !open.is_empty() {
            let i = open[rng.below(open.len())];
            self.words[i].hinted = true;
        }
    }
}

/// Tries to put `word` in the grid in one of `dirs`; returns its cells.
fn place(grid: &mut [Option<char>], n: usize, word: &str, dirs: &[(i32, i32)], rng: &mut Rng) -> Option<Vec<usize>> {
    let chars: Vec<char> = word.chars().collect();
    let len = chars.len() as i32;
    for _ in 0..300 {
        let (dx, dy) = dirs[rng.below(dirs.len())];
        let x0 = rng.below(n) as i32;
        let y0 = rng.below(n) as i32;
        let (x1, y1) = (x0 + dx * (len - 1), y0 + dy * (len - 1));
        if x1 < 0 || y1 < 0 || x1 >= n as i32 || y1 >= n as i32 {
            continue;
        }
        let cells: Vec<usize> = (0..len).map(|i| ((y0 + dy * i) as usize) * n + (x0 + dx * i) as usize).collect();
        if cells.iter().zip(&chars).all(|(&c, &ch)| grid[c].is_none() || grid[c] == Some(ch)) {
            for (&c, &ch) in cells.iter().zip(&chars) {
                grid[c] = Some(ch);
            }
            return Some(cells);
        }
    }
    None
}

impl Mode for WordSearch {
    fn progress(&self) -> Progress {
        let need = goal(self.words.len(), self.pass_percent);
        let found = self.found_count();
        Progress { text: format!("{found} / {} words", self.words.len()), goal: Some(format!("(goal {need})")), met: found >= need }
    }

    fn guess(&mut self, word: &str, user: &str, color: [u8; 3], _time_left: f32) -> Guess {
        match self.words.iter_mut().find(|p| p.word == word) {
            Some(p) if p.found.is_some() => Guess::Already,
            Some(p) => {
                p.found = Some((user.to_string(), color));
                Guess::New { points: p.word.len() as u32, counts_word: true, banner: None }
            }
            None => Guess::Miss,
        }
    }

    fn tick(&mut self, elapsed: Duration, rng: &mut Rng) {
        if self.hint_secs > 0 && elapsed.as_secs() / self.hint_secs > self.timed_hints {
            self.give_hint(rng);
            self.timed_hints += 1;
        }
    }

    fn complete(&self) -> bool {
        self.words.iter().all(|w| w.found.is_some())
    }

    fn passed(&self) -> bool {
        self.found_count() >= goal(self.words.len(), self.pass_percent)
    }

    fn hint(&mut self, rng: &mut Rng) {
        self.give_hint(rng);
    }

    fn selftest_guesses(&self) -> Vec<String> {
        self.words.iter().step_by(2).map(|p| p.word.clone()).collect()
    }

    fn draw_top(&self, _painter: &Painter, area: Rect, _results: bool) -> f32 {
        // No tile row: the grid starts right under the banner line.
        area.top() - 14.0
    }

    fn draw_body(&self, painter: &Painter, area: Rect, results: bool) {
        let n = self.n as f32;
        let longest = self.words.iter().map(|p| p.word.len()).max().unwrap_or(4) as f32;
        // Word slots on the right, the grid in the rest.
        // When the area is narrow (chat shown), the word list gets smaller so the grid keeps its size.
        // Narrower still (OBS): the finder's name goes under the word instead of beside it.
        let under = area.width() < 800.0;
        let (row, names_w) = if under { (1.8, 0.0) } else { (1.5, 110.0) };
        let slot_box = 24.0f32
            .min((area.height() - 10.0) / (self.words.len() as f32 * row))
            .min(((area.width() * if under { 0.36 } else { 0.32 } - names_w) / longest - 2.0).max(14.0));
        let slots_w = longest * (slot_box + 2.0) + names_w;
        let grid_w = (area.width() - slots_w - 30.0).max(200.0);
        let cell = (area.height() / n).min(grid_w / n).min(48.0).floor();
        let gx = area.left() + (grid_w - cell * n) / 2.0;
        let gy = area.top();

        let mut cell_fill = vec![SLOT; self.grid.len()];
        let mut cell_text = vec![Color32::WHITE; self.grid.len()];
        let mut cell_ring: Vec<Option<Color32>> = vec![None; self.grid.len()];
        for p in &self.words {
            if p.found.is_some() {
                for &c in &p.cells {
                    cell_fill[c] = RED;
                }
            } else if results {
                for &c in &p.cells {
                    cell_fill[c] = PINK;
                    cell_text[c] = PLUM;
                }
            } else if p.hinted {
                cell_ring[p.cells[0]] = Some(PINK);
            }
        }
        for (i, &ch) in self.grid.iter().enumerate() {
            let (x, y) = ((i % self.n) as f32, (i / self.n) as f32);
            let rect = Rect::from_min_size(Pos2::new(gx + x * cell, gy + y * cell), Vec2::splat(cell)).shrink(1.0);
            // Grid letters fill more of their box than elsewhere, so they stay readable in a small grid.
            painter.rect_filled(rect, cell * 0.15, cell_fill[i]);
            painter.text(rect.center(), Align2::CENTER_CENTER, crate::game::show(ch), FontId::proportional(rect.width() * 0.78), cell_text[i]);
            if let Some(c) = cell_ring[i] {
                painter.rect_stroke(rect, cell * 0.15, Stroke::new(3.0, c), StrokeKind::Inside);
            }
        }

        // Slots: one row per hidden word.
        let sx = gx + cell * n + 30.0;
        for (r, p) in self.words.iter().enumerate() {
            let y = gy + r as f32 * slot_box * row;
            for (i, ch) in p.word.chars().enumerate() {
                let rect = Rect::from_min_size(Pos2::new(sx + i as f32 * (slot_box + 2.0), y), Vec2::splat(slot_box));
                let (fill, text) = match (&p.found, results) {
                    (Some(_), _) => (RED, Some((ch, Color32::WHITE))),
                    (None, true) => (SLOT, Some((ch, PINK))),
                    (None, false) if i == 0 && p.hinted => (SLOT, Some((ch, PINK))),
                    _ => (SLOT, None),
                };
                small_box(painter, rect, text, fill);
            }
            if let Some((user, color)) = &p.found {
                let (at, align) = if under {
                    (Pos2::new(sx, y + slot_box), Align2::LEFT_TOP)
                } else {
                    (Pos2::new(sx + longest * (slot_box + 2.0) + 8.0, y + slot_box / 2.0), Align2::LEFT_CENTER)
                };
                painter.text(
                    at,
                    align,
                    truncate(user, 14),
                    FontId::proportional((slot_box * 0.6).max(11.0)),
                    rgb(*color),
                );
            }
        }
    }

    fn result_banner(&self, passed: bool, next_level: u32) -> String {
        if passed { format!("LEVEL PASSED! Next: level {next_level}") } else { "Not enough words, try this level again".into() }
    }
}
