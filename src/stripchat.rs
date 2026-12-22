//! Stripchat chat reader, the same way ChatAll does it.
//!
//! Stripchat has no public chat feed, so the chat is read from your own Stripchat room
//! page in Chrome by the small "Streaming Games Bridge" extension (folder `extension`).
//! It reads what that page already receives from Stripchat over its own connection and
//! passes chat messages to this program over a local websocket (127.0.0.1 only). The
//! extension must send the key from Streaming Games' Controls; anything else is refused.

use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::Value;
use tungstenite::Message;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};

use crate::kick::{KickEvent, KickHandle};

/// Local port the extension connects to (ChatAll's own bridge uses 47821).
pub const PORT: u16 = 47822;

/// A new random key for the extension (24 URL-safe characters).
pub fn new_key() -> String {
    use ring::rand::SecureRandom;
    let mut buf = [0u8; 18];
    let _ = ring::rand::SystemRandom::new().fill(&mut buf);
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut o = String::new();
    for c in buf.chunks(3) {
        let n = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
        for i in 0..4 {
            o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    o
}

pub fn start(key: String, ctx: egui::Context) -> KickHandle {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    std::thread::spawn(move || run(key, tx, s, ctx));
    KickHandle::new(rx, stop)
}

fn send(tx: &Sender<KickEvent>, ctx: &egui::Context, ev: KickEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

const WAITING: &str = "Waiting for the Streaming Games Bridge extension in Chrome";

fn run(key: String, tx: Sender<KickEvent>, stop: Arc<AtomicBool>, ctx: egui::Context) {
    // A reader that is just stopping may still hold the port for a moment.
    let mut listener = None;
    let mut err = String::new();
    for _ in 0..20 {
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) => err = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let Some(listener) = listener else {
        send(&tx, &ctx, KickEvent::Status(format!("Port {PORT} is busy ({err}); is Streaming Games open twice?")));
        return;
    };
    let _ = listener.set_nonblocking(true);
    send(&tx, &ctx, KickEvent::Status(WAITING.into()));
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((s, _)) => {
                let _ = s.set_nonblocking(false);
                let msg = match serve(s, &key, &tx, &stop, &ctx) {
                    Ok(()) => WAITING.to_string(),
                    Err(e) => format!("{WAITING} ({e})"),
                };
                if !stop.load(Ordering::Relaxed) {
                    send(&tx, &ctx, KickEvent::Status(msg));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    }
}

fn is_timeout(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
}

const NO_ROOM: &str = "Extension connected; open (or reload) your own Stripchat room in Chrome";

fn serve(stream: TcpStream, key: &str, tx: &Sender<KickEvent>, stop: &AtomicBool, ctx: &egui::Context) -> Result<(), String> {
    let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let origin_ok = req.headers().get("origin").and_then(|o| o.to_str().ok()).is_some_and(|o| o.starts_with("chrome-extension://"));
        let key_ok = !key.is_empty() && req.uri().query().unwrap_or("").split('&').any(|kv| kv.strip_prefix("key=") == Some(key));
        if origin_ok && key_ok {
            Ok(resp)
        } else {
            let mut r = ErrorResponse::new(Some("forbidden".into()));
            *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            Err(r)
        }
    };
    let mut ws = tungstenite::accept_hdr(stream, check).map_err(|_| "refused a connection with a wrong key".to_string())?;
    let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(200)));
    send(tx, ctx, KickEvent::Status(NO_ROOM.into()));
    let mut last_ping = Instant::now();
    // The page says hello every 20 seconds while a room is open; `reading` = that is your room.
    let mut last_hello: Option<Instant> = None;
    let mut shown = String::new();
    // Your own room's name, once the page has said it is yours.
    let mut own_room = String::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            return Ok(());
        }
        // Regular traffic also keeps the extension's background worker awake.
        if last_ping.elapsed() > Duration::from_secs(20) {
            last_ping = Instant::now();
            ws.send(Message::text(r#"{"kind":"ping"}"#)).map_err(|e| e.to_string())?;
        }
        if last_hello.is_some_and(|t| t.elapsed() > Duration::from_secs(50)) {
            last_hello = None;
            shown.clear();
            send(tx, ctx, KickEvent::Status(NO_ROOM.into()));
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(t.as_str()).unwrap_or(Value::Null);
                match parse(&v) {
                    Some(Incoming::Hello { room, me, own }) => {
                        own_room = if own { room.clone() } else { String::new() };
                        let status = if own {
                            format!("Reading Stripchat chat of {room}")
                        } else {
                            format!("Chrome shows {room}'s room, but you are logged in as {me}: open stripchat.com/{me}")
                        };
                        if last_hello.is_none() || status != shown {
                            send(tx, ctx, KickEvent::Status(status.clone()));
                            if own {
                                send(tx, ctx, KickEvent::Connected(0));
                            }
                            shown = status;
                        }
                        last_hello = Some(Instant::now());
                    }
                    Some(Incoming::Chat(mut ev)) => {
                        if let KickEvent::Chat { user, host, .. } = &mut ev {
                            *host = !own_room.is_empty() && user.eq_ignore_ascii_case(&own_room);
                        }
                        send(tx, ctx, ev)
                    }
                    None => {}
                }
            }
            Ok(Message::Close(_)) => return Err("disconnected".into()),
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

enum Incoming {
    Hello { room: String, me: String, own: bool },
    Chat(KickEvent),
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

/// One message from the extension: {"kind":"event","site":"sc","ev":{"t":"chat",...}}.
fn parse(v: &Value) -> Option<Incoming> {
    if v["kind"] != "event" || v["site"] != "sc" {
        return None;
    }
    let e = &v["ev"];
    match e["t"].as_str()? {
        // Older pages sent no "own": they only said hello from your own room.
        "hello" => Some(Incoming::Hello { room: s(&e["room"]), me: s(&e["me"]), own: e["own"].as_bool().unwrap_or(true) }),
        "chat" => {
            let (user, text) = (s(&e["user"]), s(&e["text"]));
            (!user.is_empty() && !text.is_empty()).then(|| Incoming::Chat(KickEvent::Chat { user, color: None, text, host: false }))
        }
        // A tip note counts as a chat line (as on Chaturbate), so tippers can guess too.
        "tip" => {
            let (user, text) = (s(&e["user"]), s(&e["text"]));
            (!user.is_empty() && !text.is_empty()).then(|| Incoming::Chat(KickEvent::Chat { user, color: None, text, host: false }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(j: &str) -> Option<Incoming> {
        parse(&serde_json::from_str(j).unwrap())
    }

    #[test]
    fn parses_extension_messages() {
        assert!(matches!(one(r#"{"kind":"event","site":"sc","ev":{"t":"chat","user":"bob","text":" apple "}}"#),
            Some(Incoming::Chat(KickEvent::Chat { user, text, .. })) if user == "bob" && text == "apple"));
        assert!(matches!(one(r#"{"kind":"event","site":"sc","ev":{"t":"hello","room":"me1","me":"me1"}}"#), Some(Incoming::Hello { room, own: true, .. }) if room == "me1"));
        assert!(matches!(one(r#"{"kind":"event","site":"sc","ev":{"t":"hello","room":"x","me":"me1","own":false}}"#), Some(Incoming::Hello { own: false, .. })));
        assert!(matches!(one(r#"{"kind":"event","site":"sc","ev":{"t":"tip","user":"ann","amount":5,"text":"pear"}}"#), Some(Incoming::Chat(_))));
        assert!(one(r#"{"kind":"event","site":"sc","ev":{"t":"tip","user":"ann","amount":5,"text":""}}"#).is_none());
        assert!(one(r#"{"kind":"event","site":"cb","ev":{"t":"chat","user":"x","text":"y"}}"#).is_none());
        assert!(one(r#"{"kind":"pong"}"#).is_none());
        let k = new_key();
        assert_eq!(k.len(), 24);
        assert_ne!(k, new_key());
    }
}
