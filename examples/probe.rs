// Prints Kick chat for a channel for 40 s: cargo run --example probe -- <channel>
#[path = "../src/kick.rs"]
mod kick;
fn main() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let ch = std::env::args().nth(1).unwrap_or("mercedes456".into());
    println!("lookup: {:?}", kick::lookup_channel(&ch));
    let h = kick::start(ch, 0, eframe::egui::Context::default());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(40);
    while std::time::Instant::now() < end {
        if let Ok(ev) = h.rx.recv_timeout(std::time::Duration::from_millis(200)) {
            match ev {
                kick::KickEvent::Status(s) => println!("status: {s}"),
                kick::KickEvent::Connected(r) => println!("connected to {r}"),
                kick::KickEvent::Chat { user, text, .. } => println!("{user}: {text}"),
            }
        }
    }
}
