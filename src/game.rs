//! Word list and round logic.

use std::time::{Duration, Instant};

/// a–z plus ñ. Inside the game ñ is stored as '{' (the byte after 'z'), so every letter
/// is one byte; `show` turns it back into Ñ for the screen.
type Counts = [u8; 27];
const ENYE: char = '{';

/// Lower-cases a word, drops accents (canción -> cancion) and keeps ñ.
/// None if it has anything other than letters.
pub fn normalize(word: &str) -> Option<String> {
    let mut out = String::with_capacity(word.len());
    for c in word.trim().trim_start_matches('\u{feff}').chars().flat_map(char::to_lowercase) {
        out.push(match c {
            'a'..='z' => c,
            'ñ' => ENYE,
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            _ => return None,
        });
    }
    Some(out)
}

/// Upper-case letter for the screen.
pub fn show(c: char) -> char {
    if c == ENYE { 'Ñ' } else { c.to_ascii_uppercase() }
}

pub fn show_word(w: &str) -> String {
    w.chars().map(show).collect()
}

fn counts(w: &str) -> Counts {
    let mut c = [0u8; 27];
    for b in w.bytes() {
        c[(b - b'a') as usize] += 1;
    }
    c
}

fn fits(sub: &Counts, base: &Counts) -> bool {
    sub.iter().zip(base).all(|(a, b)| a <= b)
}

pub struct Dict {
    words: Vec<String>,
    counts: Vec<Counts>,
    /// Words the scrambled base word may be picked from (indices into `words`); empty = any.
    base: Vec<usize>,
}

impl Dict {
    /// One word per line; words of 3–12 letters (a–z, accents, ñ) are kept.
    pub fn load(path: &std::path::Path) -> Result<Dict, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut words: Vec<String> = text
            .lines()
            .filter_map(normalize)
            .filter(|w| w.len() >= 3 && w.len() <= 12)
            .collect();
        words.sort();
        words.dedup();
        if words.is_empty() {
            return Err(format!("{}: no usable words", path.display()));
        }
        let counts = words.iter().map(|w| counts(w)).collect();
        Ok(Dict { words, counts, base: Vec::new() })
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// Limits base words to those in a list of common words (one per line).
    /// Returns how many of them are in the dictionary.
    pub fn set_base_list(&mut self, path: &std::path::Path) -> Result<usize, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut base: Vec<usize> = text
            .lines()
            .filter_map(|l| self.words.binary_search(&normalize(l)?).ok())
            .collect();
        base.sort();
        base.dedup();
        self.base = base;
        Ok(self.base.len())
    }

    /// Picks a base word of `base_len` letters with a playable number of sub-words.
    pub fn make_round(&self, rng: &mut Rng, base_len: usize, min_len: usize, max_words: usize) -> Option<(String, Vec<String>)> {
        // With a scramble list, only its words are scrambled; none of this length means
        // None, so the caller tries another length.
        let candidates: Vec<usize> = if self.base.is_empty() {
            (0..self.words.len()).filter(|&i| self.words[i].len() == base_len).collect()
        } else {
            self.base.iter().copied().filter(|&i| self.words[i].len() == base_len).collect()
        };
        if candidates.is_empty() {
            return None;
        }
        let mut best: Option<(String, Vec<String>)> = None;
        for _ in 0..300 {
            let bi = candidates[rng.below(candidates.len())];
            let bc = &self.counts[bi];
            let mut answers: Vec<String> = (0..self.words.len())
                .filter(|&i| {
                    let l = self.words[i].len();
                    l >= min_len && l <= base_len && fits(&self.counts[i], bc)
                })
                .map(|i| self.words[i].clone())
                .collect();
            answers.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
            let n = answers.len();
            if (6..=max_words).contains(&n) {
                return Some((self.words[bi].clone(), answers));
            }
            let better = match &best {
                None => true,
                Some((_, a)) => n <= max_words && n > a.len(),
            };
            if better && n <= max_words {
                best = Some((self.words[bi].clone(), answers));
            }
        }
        best
    }
}

/// Small xorshift generator; plenty for shuffling letters.
pub struct Rng(u64);

impl Rng {
    pub fn new() -> Rng {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Rng(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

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

pub struct Round {
    pub base: String,
    pub letters: Vec<char>,
    pub answers: Vec<Answer>,
    pub started: Instant,
    pub duration: Duration,
    pub hints_given: u32,
    pub last_shuffle: Instant,
}

pub enum GuessResult {
    New { points: u32, word: String, full: bool },
    Already,
    Miss,
}

impl Round {
    pub fn new(base: String, answers: Vec<String>, duration: Duration, rng: &mut Rng) -> Round {
        let mut letters: Vec<char> = base.chars().collect();
        // Never show the base word itself in order.
        for _ in 0..10 {
            rng.shuffle(&mut letters);
            if letters.iter().collect::<String>() != base {
                break;
            }
        }
        let answers = answers.into_iter().map(|word| Answer { word, found: None, hint: 0 }).collect();
        Round { base, letters, answers, started: Instant::now(), duration, hints_given: 0, last_shuffle: Instant::now() }
    }

    pub fn remaining(&self) -> Duration {
        self.duration.saturating_sub(self.started.elapsed())
    }

    pub fn found_count(&self) -> usize {
        self.answers.iter().filter(|a| a.found.is_some()).count()
    }

    pub fn all_found(&self) -> bool {
        self.answers.iter().all(|a| a.found.is_some())
    }

    pub fn guess(&mut self, word: &str, user: &str, color: [u8; 3]) -> GuessResult {
        let base_len = self.base.len();
        match self.answers.iter_mut().find(|a| a.word == word) {
            Some(a) if a.found.is_some() => GuessResult::Already,
            Some(a) => {
                a.found = Some(Found { user: user.to_string(), color });
                let full = a.word.len() == base_len;
                let len = a.word.len() as u32;
                // Longer words are worth more; using every letter doubles it.
                let points = if full { len * 2 } else { len };
                GuessResult::New { points, word: a.word.clone(), full }
            }
            None => GuessResult::Miss,
        }
    }

    /// Reveals one more letter of a random unfound word (never completing it).
    pub fn give_hint(&mut self, rng: &mut Rng) {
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
        self.hints_given += 1;
    }

    pub fn shuffle(&mut self, rng: &mut Rng) {
        rng.shuffle(&mut self.letters);
        self.last_shuffle = Instant::now();
    }
}
