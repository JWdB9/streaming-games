//! Word list and round logic.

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

    /// All words of `len` letters.
    pub fn words_of_len(&self, len: usize) -> Vec<&str> {
        self.words.iter().filter(|w| w.len() == len).map(String::as_str).collect()
    }

    /// Words of `len` letters that may be the secret/scrambled word (the scramble list if set).
    pub fn base_words_of_len(&self, len: usize) -> Vec<&str> {
        if self.base.is_empty() {
            self.words_of_len(len)
        } else {
            self.base.iter().map(|&i| self.words[i].as_str()).filter(|w| w.len() == len).collect()
        }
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
    pub fn make_round(&self, rng: &mut Rng, base_len: usize, min_len: usize, max_words: usize, avoid: &[String]) -> Option<(String, Vec<String>)> {
        // With a scramble list, only its words are scrambled; none of this length means
        // None, so the caller tries another length.
        let candidates: Vec<usize> = if self.base.is_empty() {
            (0..self.words.len()).filter(|&i| self.words[i].len() == base_len).collect()
        } else {
            self.base.iter().copied().filter(|&i| self.words[i].len() == base_len).collect()
        };
        let candidates: Vec<usize> = candidates.into_iter().filter(|&i| !avoid.contains(&self.words[i])).collect();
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
