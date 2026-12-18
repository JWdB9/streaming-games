// Sample rounds per word set: cargo run --release --example rounds
#[path = "../src/game.rs"]
mod game;
fn main() {
    for (list, base) in [("lists/words_dirty.txt", "lists/base_words_dirty.txt"), ("lists/words_dirty.txt", "lists/base_words_dirty.txt")] {
        let mut d = game::Dict::load(std::path::Path::new(list)).unwrap();
        println!("{list}: {} words, base {:?}", d.len(), d.set_base_list(std::path::Path::new(base)));
        let mut rng = game::Rng::new();
        for (len, min) in [(5, 3), (6, 3), (6, 4), (7, 4), (8, 4), (9, 4)] {
            if let Some((b, a)) = d.make_round(&mut rng, len, min, 40, &[]) {
                let a: Vec<String> = a.iter().map(|w| game::show_word(w)).collect();
                println!("  {len}/min{min}: {} -> {} words: {}", game::show_word(&b), a.len(), a.join(" "));
            }
        }
    }
}
