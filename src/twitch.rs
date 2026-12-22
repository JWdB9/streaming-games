//! Twitch chat reader: Twitch chat is IRC over a websocket. Reading a channel needs no
//! login: anonymous "justinfan" nicknames may join and read any channel.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use tungstenite::Message;

use crate::kick::{KickEvent as ChatEvent, KickHandle as ChatHandle};

const URL: &str = "wss://irc-ws.chat.twitch.tv:443";

/// Starts the reader thread for `channel_name` (the name in twitch.tv/<name>).
pub fn start(channel_name: String, repaint: eframe::egui::Context) -> ChatHandle {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let name = channel_name.trim().trim_start_matches('#').to_lowercase();
    std::thread::spawn(move || run(name, tx, stop2, repaint));
    ChatHandle::new(rx, stop)
}

fn send(tx: &Sender<ChatEvent>, ctx: &eframe::egui::Context, ev: ChatEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn run(name: String, tx: Sender<ChatEvent>, stop: Arc<AtomicBool>, ctx: eframe::egui::Context) {
    let mut backoff = 2;
    while !stop.load(Ordering::Relaxed) {
        send(&tx, &ctx, ChatEvent::Status(format!("Connecting to Twitch #{name}…")));
        match session(&name, &tx, &stop, &ctx) {
            Ok(()) => return,
            Err(e) => send(&tx, &ctx, ChatEvent::Status(format!("Twitch disconnected ({e}); retrying in {backoff} s"))),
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

fn session(name: &str, tx: &Sender<ChatEvent>, stop: &AtomicBool, ctx: &eframe::egui::Context) -> Result<(), String> {
    let (mut ws, _) = tungstenite::connect(URL).map_err(|e| e.to_string())?;
    crate::kick::set_timeout(&mut ws);
    let nick = format!("justinfan{}", 10000 + std::process::id() % 80000);
    for line in ["CAP REQ :twitch.tv/tags twitch.tv/commands".to_string(), "PASS SCHMOOPIIE".into(), format!("NICK {nick}"), format!("JOIN #{name}")] {
        ws.send(Message::text(line)).map_err(|e| e.to_string())?;
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            return Ok(());
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => return Err("closed by Twitch".into()),
            _ => continue,
        };
        for line in text.split("\r\n").filter(|l| !l.is_empty()) {
            if let Some(rest) = line.strip_prefix("PING") {
                ws.send(Message::text(format!("PONG{rest}"))).map_err(|e| e.to_string())?;
                continue;
            }
            match parse(line) {
                Some(Line::Joined) => send(tx, ctx, ChatEvent::Connected(0)),
                Some(Line::Chat { user, color, text, host }) => send(tx, ctx, ChatEvent::Chat { user, color, text, host }),
                Some(Line::Notice(n)) => send(tx, ctx, ChatEvent::Status(format!("Twitch: {n}"))),
                None => {}
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Line {
    Joined,
    Chat { user: String, color: Option<String>, text: String, host: bool },
    Notice(String),
}

/// Parses one IRC line such as
/// `@color=#FF0000;display-name=Bob :bob!bob@bob.tmi.twitch.tv PRIVMSG #chan :hello`.
fn parse(line: &str) -> Option<Line> {
    let (tags, rest) = match line.strip_prefix('@') {
        Some(l) => l.split_once(' ')?,
        None => ("", line),
    };
    let (prefix, rest) = match rest.strip_prefix(':') {
        Some(r) => r.split_once(' ')?,
        None => ("", rest),
    };
    let (command, params) = rest.split_once(' ').unwrap_or((rest, ""));
    let tag = |k: &str| tags.split(';').find_map(|t| t.strip_prefix(k)?.strip_prefix('=')).filter(|v| !v.is_empty());
    match command {
        "366" => Some(Line::Joined), // end of the user list: the join worked
        "PRIVMSG" => {
            let (room, msg) = params.split_once(" :")?;
            // "/me" messages come wrapped as \x01ACTION ...\x01.
            let msg = msg.strip_prefix("\u{1}ACTION ").map(|m| m.trim_end_matches('\u{1}')).unwrap_or(msg);
            let login = prefix.split('!').next().unwrap_or(prefix);
            let user = tag("display-name").unwrap_or(login).to_string();
            // The streamer: the broadcaster badge, or the login name that is the channel's name.
            let host = tag("badges").is_some_and(|b| b.split(',').any(|b| b.starts_with("broadcaster/")))
                || (!login.is_empty() && room.trim().strip_prefix('#') == Some(login));
            Some(Line::Chat { user, color: tag("color").map(str::to_string), text: msg.to_string(), host })
        }
        "NOTICE" => params.split_once(" :").map(|(_, m)| Line::Notice(m.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, parse};

    #[test]
    fn parses_chat_lines() {
        assert_eq!(
            parse("@badge-info=;color=#1E90FF;display-name=JWdB9;emotes= :jwdb9!jwdb9@jwdb9.tmi.twitch.tv PRIVMSG #jwdb9 :is it liners?"),
            Some(Line::Chat { user: "JWdB9".into(), color: Some("#1E90FF".into()), text: "is it liners?".into(), host: true })
        );
        assert_eq!(
            parse("@color=;display-name= :bob!bob@bob.tmi.twitch.tv PRIVMSG #x :\u{1}ACTION waves\u{1}"),
            Some(Line::Chat { user: "bob".into(), color: None, text: "waves".into(), host: false })
        );
        // A viewer can't pass for the streamer with a display name.
        assert!(matches!(parse("@badges=moderator/1;display-name=x :bob!bob@bob.tmi.twitch.tv PRIVMSG #x :!spin"), Some(Line::Chat { host: false, .. })));
        assert!(matches!(parse("@badges=broadcaster/1,premium/1;display-name=X :x!x@x.tmi.twitch.tv PRIVMSG #x :!spin"), Some(Line::Chat { host: true, .. })));
        assert_eq!(parse(":justinfan1.tmi.twitch.tv 366 justinfan1 #jwdb9 :End of /NAMES list"), Some(Line::Joined));
    }
}
