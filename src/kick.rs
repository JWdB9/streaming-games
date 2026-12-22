//! Kick chat reader: Kick's web chat is delivered over a public Pusher websocket.
//! No login is needed to read a channel's chat.

use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::Value;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// Fallback public Pusher key and cluster, as kick.com handed them out on 2026-12-16.
/// Each connect asks Kick for the current ones first.
const FALLBACK_KEY: &str = "34bf7a0ff419a2a775b9";
const FALLBACK_CLUSTER: &str = "us2";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

fn pusher_url(key: &str, cluster: &str) -> String {
    format!("wss://ws-{cluster}.pusher.com/app/{key}?protocol=7&client=js&version=8.4.0&flash=false")
}

pub enum KickEvent {
    Status(String),
    Connected(u64),
    /// `host`: written by the streamer (the owner of the chat room), as told by that site.
    Chat { user: String, color: Option<String>, text: String, host: bool },
}

pub struct KickHandle {
    pub rx: Receiver<KickEvent>,
    stop: Arc<AtomicBool>,
}

impl KickHandle {
    pub fn new(rx: Receiver<KickEvent>, stop: Arc<AtomicBool>) -> KickHandle {
        KickHandle { rx, stop }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for KickHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the reader thread. `chatroom_id` 0 means: look it up from the channel name.
pub fn start(channel_slug: String, chatroom_id: u64, repaint: eframe::egui::Context) -> KickHandle {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::spawn(move || run(channel_slug, chatroom_id, tx, stop2, repaint));
    KickHandle { rx, stop }
}

fn send(tx: &Sender<KickEvent>, ctx: &eframe::egui::Context, ev: KickEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn run(slug: String, mut room: u64, tx: Sender<KickEvent>, stop: Arc<AtomicBool>, ctx: eframe::egui::Context) {
    let mut channel_id = 0;
    send(&tx, &ctx, KickEvent::Status(format!("Looking up channel '{slug}'…")));
    match lookup_channel(&slug) {
        Ok((cid, rid)) => {
            channel_id = cid;
            if room == 0 {
                room = rid;
            }
        }
        Err(e) if room == 0 => {
            send(&tx, &ctx, KickEvent::Status(format!("Lookup failed: {e}. Enter the chatroom ID by hand.")));
            return;
        }
        Err(_) => {}
    }
    let mut backoff = 2;
    while !stop.load(Ordering::Relaxed) {
        send(&tx, &ctx, KickEvent::Status(format!("Connecting to chatroom {room}…")));
        match session(&slug, room, channel_id, &tx, &stop, &ctx) {
            Ok(()) => return, // stopped on purpose
            Err(e) => {
                send(&tx, &ctx, KickEvent::Status(format!("Disconnected ({e}); retrying in {backoff} s")));
            }
        }
        for _ in 0..backoff * 10 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        backoff = (backoff * 2).min(30);
    }
}

fn session(slug: &str, room: u64, channel_id: u64, tx: &Sender<KickEvent>, stop: &AtomicBool, ctx: &eframe::egui::Context) -> Result<(), String> {
    let (key, cluster) = credentials(channel_id).unwrap_or_else(|| (FALLBACK_KEY.into(), FALLBACK_CLUSTER.into()));
    let (mut ws, _) = tungstenite::connect(pusher_url(&key, &cluster)).map_err(|e| e.to_string())?;
    set_timeout(&mut ws);
    let sub = serde_json::json!({
        "event": "pusher:subscribe",
        "data": { "auth": "", "channel": format!("chatrooms.{room}.v2") }
    });
    ws.send(Message::text(sub.to_string())).map_err(|e| e.to_string())?;

    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            return Ok(());
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
            {
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => return Err("closed by server".into()),
            _ => continue,
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        match v["event"].as_str().unwrap_or("") {
            "pusher:ping" => {
                let _ = ws.send(Message::text(r#"{"event":"pusher:pong","data":{}}"#));
            }
            "pusher_internal:subscription_succeeded" => send(tx, ctx, KickEvent::Connected(room)),
            "pusher:error" => return Err(format!("pusher error {}", v["data"])),
            "App\\Events\\ChatMessageEvent" => {
                // `data` is itself a JSON string.
                let data: Value = match &v["data"] {
                    Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
                    other => other.clone(),
                };
                let user = data["sender"]["username"].as_str().unwrap_or("?").to_string();
                let color = data["sender"]["identity"]["color"].as_str().map(str::to_string);
                let text = data["content"].as_str().unwrap_or("").to_string();
                let host = is_host(&data["sender"], slug);
                send(tx, ctx, KickEvent::Chat { user, color, text, host });
            }
            _ => {}
        }
    }
}

/// The channel owner has the "broadcaster" badge, and the channel's own name as slug.
fn is_host(sender: &Value, slug: &str) -> bool {
    let badge = sender["identity"]["badges"].as_array().is_some_and(|b| b.iter().any(|b| b["type"] == "broadcaster"));
    let own = sender["slug"].as_str().is_some_and(|s| !s.is_empty() && s.eq_ignore_ascii_case(slug.trim()));
    badge || own
}

/// A read timeout lets the loop notice the stop flag.
pub fn set_timeout(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) {
    let t = Some(Duration::from_millis(500));
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(t);
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.get_mut().set_read_timeout(t);
        }
        _ => {}
    }
}

fn curl(args: &[&str]) -> Option<Value> {
    let mut cmd = std::process::Command::new("curl.exe");
    cmd.args(["-s", "-m", "15", "-A", UA, "-H", "Accept: application/json"]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// kick.com sits behind Cloudflare, which turns away most non-browser HTTP clients,
/// so requests go through Windows' own curl.exe with a browser user agent.
/// Returns (channel id, chatroom id).
pub fn lookup_channel(slug: &str) -> Result<(u64, u64), String> {
    let slug: String = slug.trim().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    if slug.is_empty() {
        return Err("no channel name".into());
    }
    let v = curl(&[&format!("https://kick.com/api/v2/channels/{slug}")]).ok_or("Kick did not return channel data")?;
    match (v["id"].as_u64(), v["chatroom"]["id"].as_u64()) {
        (Some(c), Some(r)) => Ok((c, r)),
        _ => Err("channel not found".into()),
    }
}

/// Asks Kick which Pusher key/cluster its chat currently uses (what kick.com's page does).
fn credentials(channel_id: u64) -> Option<(String, String)> {
    if channel_id == 0 {
        return None;
    }
    let body = r#"{"client":{"id":"anagram-finder","type":"web"},"capabilities":{"accepted_providers":[{"provider":"pusher"}]}}"#;
    let url = format!("https://web.kick.com/api/v1/realtime/channels/{channel_id}/chat/connection");
    let v = curl(&["-X", "POST", "-H", "Content-Type: application/json", "-d", body, &url])?;
    v["data"]["connections"].as_array()?.iter().find(|c| c["provider"] == "pusher").and_then(|c| {
        let cr = &c["credentials"];
        Some((cr["app_key"].as_str()?.to_string(), cr["cluster"].as_str()?.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::is_host;

    #[test]
    fn host_is_the_channel_owner() {
        let v = |j: &str| serde_json::from_str(j).unwrap();
        assert!(is_host(&v(r#"{"username":"Me","slug":"me","identity":{"badges":[]}}"#), "Me"));
        assert!(is_host(&v(r#"{"username":"Me","identity":{"badges":[{"type":"broadcaster","text":"Broadcaster"}]}}"#), "other"));
        assert!(!is_host(&v(r#"{"username":"bob","slug":"bob","identity":{"badges":[{"type":"moderator"}]}}"#), "me"));
        assert!(!is_host(&v(r#"{"username":"bob"}"#), ""));
    }
}
