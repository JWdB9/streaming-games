//! Chaturbate chat reader, through Chaturbate's official Events API.
//! The broadcaster makes a token at chaturbate.com/statsapi/authtoken/ with the
//! "Events API" permission; that gives a URL like
//! https://eventsapi.chaturbate.com/events/<username>/<token>/
//! Loading it returns recent events plus a `nextUrl` to load next (long polling).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use serde_json::Value;

use crate::kick::{KickEvent as ChatEvent, KickHandle as ChatHandle};

const HOSTS: [&str; 2] = ["https://eventsapi.chaturbate.com/events/", "https://events.testbed.cb.dev/events/"];
/// Seconds the server may hold a poll open before answering with no events.
const LONG_POLL: u32 = 10;

/// Finds the Events API URL in what was pasted: the bare URL, or the page text a browser
/// shows when the URL is opened (`{"events":[],"nextUrl":"https://…"}`).
/// Returns just `https://…/events/<username>/<token>/`.
pub fn clean_url(pasted: &str) -> String {
    for h in HOSTS {
        if let Some(i) = pasted.find(h) {
            let rest = &pasted[i + h.len()..];
            let parts: Vec<&str> = rest.split(['/', '?', '"', ' ', '\n', '\r']).take(2).collect();
            if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
                return format!("{h}{}/{}/", parts[0], parts[1]);
            }
        }
    }
    pasted.trim().to_string()
}

/// Checks the pasted Events API URL; returns the start URL to poll.
pub fn check_url(url: &str) -> Result<String, String> {
    let url = clean_url(url);
    let url = url.as_str();
    let Some(host) = HOSTS.iter().find(|h| url.starts_with(**h)) else {
        return Err("paste the Events API URL (https://eventsapi.chaturbate.com/events/…)".into());
    };
    let parts: Vec<&str> = url[host.len()..].split(['/', '?']).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return Err("the URL needs your username and token".into());
    }
    Ok(format!("{host}{}/{}/?timeout={LONG_POLL}", parts[0], parts[1]))
}

/// The username in an Events API URL (for the status line; never shows the token).
pub fn user_of(url: &str) -> String {
    let url = clean_url(url);
    HOSTS
        .iter()
        .find_map(|h| url.strip_prefix(*h))
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("")
        .to_string()
}

pub fn start(url: String, repaint: eframe::egui::Context) -> ChatHandle {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::spawn(move || run(url, tx, stop2, repaint));
    ChatHandle::new(rx, stop)
}

fn send(tx: &Sender<ChatEvent>, ctx: &eframe::egui::Context, ev: ChatEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn run(url: String, tx: Sender<ChatEvent>, stop: Arc<AtomicBool>, ctx: eframe::egui::Context) {
    let mut next = match check_url(&url) {
        Ok(u) => u,
        Err(e) => {
            send(&tx, &ctx, ChatEvent::Status(e));
            return;
        }
    };
    let name = user_of(&url);
    send(&tx, &ctx, ChatEvent::Status(format!("Connecting to Chaturbate {name}…")));
    let mut connected = false;
    let mut backoff = 2;
    while !stop.load(Ordering::Relaxed) {
        match poll(&next) {
            Ok((mut events, next_url)) => {
                mark_host(&mut events, &name);
                if !connected {
                    connected = true;
                    send(&tx, &ctx, ChatEvent::Connected(0));
                }
                backoff = 2;
                if let Some(n) = next_url {
                    next = n;
                }
                for ev in events {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    send(&tx, &ctx, ev);
                }
            }
            Err(Fail::Auth) => {
                send(&tx, &ctx, ChatEvent::Status("Chaturbate refused the token: make a new Events API URL".into()));
                return;
            }
            Err(Fail::Other(e)) => {
                connected = false;
                send(&tx, &ctx, ChatEvent::Status(format!("Chaturbate: {e}; retrying in {backoff} s")));
                for _ in 0..backoff * 10 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                backoff = (backoff * 2).min(30);
            }
        }
    }
}

enum Fail {
    Auth,
    Other(String),
}

/// One long poll: returns the chat messages and the URL to load next.
fn poll(url: &str) -> Result<(Vec<ChatEvent>, Option<String>), Fail> {
    let mut cmd = std::process::Command::new("curl.exe");
    let max = (LONG_POLL + 15).to_string();
    cmd.args(["-s", "-m", &max, "-H", "Accept: application/json", "-w", "\n%{http_code}", url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| Fail::Other(e.to_string()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    let code: u16 = code.trim().parse().unwrap_or(0);
    let json: Option<Value> = serde_json::from_str(body).ok();
    match code {
        200 => {
            let v = json.ok_or_else(|| Fail::Other("unreadable answer".into()))?;
            Ok(parse(&v))
        }
        // A long poll that waited too long still carries the next URL.
        400 if json.as_ref().is_some_and(|v| v["nextUrl"].is_string()) => Ok((Vec::new(), json.as_ref().and_then(next_url))),
        401 | 403 => Err(Fail::Auth),
        0 => Err(Fail::Other("no connection".into())),
        c => Err(Fail::Other(format!("HTTP {c}"))),
    }
}

fn next_url(v: &Value) -> Option<String> {
    let n = v["nextUrl"].as_str()?;
    // Only follow URLs on Chaturbate's own Events API hosts.
    HOSTS.iter().any(|h| n.starts_with(h)).then(|| n.to_string())
}

/// Marks the messages of the account whose token this is: the streamer.
fn mark_host(events: &mut [ChatEvent], name: &str) {
    for e in events {
        if let ChatEvent::Chat { user, host, .. } = e {
            *host = !name.is_empty() && user.eq_ignore_ascii_case(name);
        }
    }
}

/// Picks the chat messages out of one Events API answer.
fn parse(v: &Value) -> (Vec<ChatEvent>, Option<String>) {
    let mut out = Vec::new();
    for e in v["events"].as_array().into_iter().flatten() {
        let method = e["method"].as_str().unwrap_or("");
        let o = &e["object"];
        let (user, msg) = match method {
            "chatMessage" => (o["user"]["username"].as_str(), &o["message"]),
            // Tip notes can carry a guess too.
            "tip" => (o["user"]["username"].as_str(), &o["tip"]),
            _ => continue,
        };
        let Some(user) = user else { continue };
        let text = msg["message"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let color = msg["color"].as_str().filter(|c| c.starts_with('#') && c.len() == 7).map(str::to_string);
        out.push(ChatEvent::Chat { user: user.to_string(), color, text: text.to_string(), host: false });
    }
    (out, next_url(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_check() {
        assert_eq!(
            check_url("https://eventsapi.chaturbate.com/events/jwdb9/abc123XYZ/").unwrap(),
            "https://eventsapi.chaturbate.com/events/jwdb9/abc123XYZ/?timeout=10"
        );
        assert!(check_url("https://example.com/events/a/b/").is_err());
        assert!(check_url("https://eventsapi.chaturbate.com/events/jwdb9/").is_err());
        assert_eq!(user_of("https://eventsapi.chaturbate.com/events/jwdb9/secret/"), "jwdb9");
        // Page text copied from the browser instead of the link.
        let page = r#"{"events":[],"nextUrl":"https://eventsapi.chaturbate.com/events/jwdb9/Tok123/?i=17975&timeout=10"}"#;
        assert_eq!(clean_url(page), "https://eventsapi.chaturbate.com/events/jwdb9/Tok123/");
        assert_eq!(check_url(page).unwrap(), "https://eventsapi.chaturbate.com/events/jwdb9/Tok123/?timeout=10");
    }

    #[test]
    fn parses_chat() {
        let v: Value = serde_json::from_str(
            r##"{"events":[
                {"method":"chatMessage","id":"1","object":{"message":{"color":"#494949","bgColor":null,"message":"is it liners","font":"default"},"user":{"username":"viewer1","inFanclub":false}}},
                {"method":"userEnter","id":"2","object":{"user":{"username":"viewer2"}}},
                {"method":"tip","id":"3","object":{"tip":{"tokens":25,"isAnon":false,"message":"rinse"},"user":{"username":"viewer3"}}}
            ],"nextUrl":"https://eventsapi.chaturbate.com/events/jwdb9/tok/?i=3&timeout=10"}"##,
        )
        .unwrap();
        let (mut events, next) = parse(&v);
        mark_host(&mut events, "Viewer3");
        assert!(matches!(events[0], ChatEvent::Chat { host: false, .. }));
        assert!(matches!(events[1], ChatEvent::Chat { host: true, .. }));
        assert_eq!(events.len(), 2);
        match &events[0] {
            ChatEvent::Chat { user, color, text, .. } => {
                assert_eq!((user.as_str(), color.as_deref(), text.as_str()), ("viewer1", Some("#494949"), "is it liners"));
            }
            _ => panic!(),
        }
        assert_eq!(next.as_deref(), Some("https://eventsapi.chaturbate.com/events/jwdb9/tok/?i=3&timeout=10"));
        // A nextUrl to another host is ignored.
        let bad: Value = serde_json::from_str(r#"{"events":[],"nextUrl":"https://evil.example/x"}"#).unwrap();
        assert!(parse(&bad).1.is_none());
    }
}
