//! The game or the spin wheel as a small see-through web page, for an OBS Browser source. It
//! only shows them: nothing can be changed, played or spun through it. Without the key in the link every
//! request is refused. Only this PC can reach it, unless other PCs are allowed.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::wheel::{self, Shared};

pub const PORT: u16 = 47823;
const PAGE: &str = include_str!("../assets/obs.html");
/// Open pages at the same time (each keeps one connection).
const MAX_OPEN: usize = 12;

/// What the pages show; stays the same when the server restarts.
#[derive(Default)]
pub struct Feed {
    /// Picture of the word game with its number; None: the wheel is picked.
    game: Mutex<Option<(u64, String)>>,
    /// Pages that are open now.
    watching: AtomicUsize,
}

impl Feed {
    pub fn watched(&self) -> bool {
        self.watching.load(Ordering::Relaxed) > 0
    }

    pub fn has_game(&self) -> bool {
        self.game.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn set_game(&self, picture: Option<String>) {
        let mut g = self.game.lock().unwrap_or_else(|e| e.into_inner());
        let nr = g.as_ref().map_or(0, |x| x.0);
        match picture {
            None => *g = None,
            Some(p) if g.as_ref().is_some_and(|x| x.1 == p) => {}
            Some(p) => *g = Some((nr + 1, p)),
        }
    }
}

pub struct Server {
    stop: Arc<AtomicBool>,
    /// Why it isn't running; empty when all is well.
    pub problem: Arc<Mutex<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// `lan`: also answer other computers in the network.
pub fn start(wheel: Shared, feed: Arc<Feed>, key: String, lan: bool) -> Server {
    let stop = Arc::new(AtomicBool::new(false));
    let problem = Arc::new(Mutex::new(String::new()));
    let (s2, p2) = (stop.clone(), problem.clone());
    std::thread::spawn(move || run(wheel, feed, key, address(lan), s2, p2));
    Server { stop, problem }
}

fn address(lan: bool) -> SocketAddr {
    let ip = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    SocketAddr::from((ip, PORT))
}

/// The link to paste in OBS.
pub fn link(key: &str, lan: bool) -> String {
    let ip = if lan { lan_ip().unwrap_or(Ipv4Addr::LOCALHOST) } else { Ipv4Addr::LOCALHOST };
    format!("http://{ip}:{PORT}/obs?key={key}")
}

/// This PC's address in the home network. "Connecting" a UDP socket sends nothing; it only
/// makes Windows pick the network it would use.
fn lan_ip() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()? {
        SocketAddr::V4(a) if !a.ip().is_unspecified() => Some(*a.ip()),
        _ => None,
    }
}

fn run(wheel: Shared, feed: Arc<Feed>, key: String, addr: SocketAddr, stop: Arc<AtomicBool>, problem: Arc<Mutex<String>>) {
    // After a change of settings the old server needs a moment to let go of the port.
    let mut listener = None;
    let mut err = String::new();
    for _ in 0..20 {
        match TcpListener::bind(addr) {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) => err = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let Some(listener) = listener else {
        *problem.lock().unwrap_or_else(|e| e.into_inner()) = format!("OBS link off: port {PORT} is busy ({err}); is Streaming Games open twice?");
        return;
    };
    let _ = listener.set_nonblocking(true);
    let open = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((s, _)) => {
                if open.fetch_add(1, Ordering::Relaxed) >= MAX_OPEN {
                    open.fetch_sub(1, Ordering::Relaxed);
                    continue; // drops the connection
                }
                let (wheel, feed, key, stop, open) = (wheel.clone(), feed.clone(), key.clone(), stop.clone(), open.clone());
                std::thread::spawn(move || {
                    let _ = serve(s, &wheel, &feed, &key, &stop);
                    open.fetch_sub(1, Ordering::Relaxed);
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Route {
    Page,
    Events,
    Font,
    Forbidden,
    NotFound,
}

/// Reads the first line of a request, such as `GET /wheel?key=abc HTTP/1.1`.
fn route(head: &str, key: &str) -> Route {
    let mut words = head.split_whitespace();
    let (Some("GET"), Some(target)) = (words.next(), words.next()) else { return Route::NotFound };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let page = match path {
        "/obs" | "/wheel" => Route::Page,
        "/font" => Route::Font,
        "/events" => Route::Events,
        _ => return Route::NotFound,
    };
    let key_ok = !key.is_empty() && query.split('&').any(|kv| kv.strip_prefix("key=") == Some(key));
    if key_ok { page } else { Route::Forbidden }
}

fn serve(mut s: TcpStream, wheel: &Shared, feed: &Feed, key: &str, stop: &AtomicBool) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let _ = s.set_nodelay(true);
    let (mut head, mut buf) = (Vec::new(), [0u8; 1024]);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut buf)?;
        if n == 0 || head.len() > 16 * 1024 {
            return Ok(());
        }
        head.extend_from_slice(&buf[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let common = "Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n";
    let answer = |status: &str, kind: &str, body: &str| format!("HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\n{common}\r\n{body}", body.len());
    match route(head.lines().next().unwrap_or(""), key) {
        Route::Page => s.write_all(answer("200 OK", "text/html", PAGE).as_bytes()),
        Route::Font => {
            // The program's own font, so texts have the same width in OBS.
            let fonts = eframe::egui::FontDefinitions::default();
            let Some(f) = fonts.font_data.get("Ubuntu-Light") else { return Ok(()) };
            let font: &[u8] = (*f.font).as_ref();
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: font/ttf\r\nContent-Length: {}\r\n{common}\r\n", font.len()).as_bytes())?;
            s.write_all(font)
        }
        Route::Forbidden => s.write_all(answer("403 Forbidden", "text/plain", "Wrong or missing key: copy the link again in Streaming Games.").as_bytes()),
        Route::NotFound => s.write_all(answer("404 Not Found", "text/plain", "Not found").as_bytes()),
        Route::Events => {
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n{common}\r\nretry: 1500\n\n").as_bytes())?;
            feed.watching.fetch_add(1, Ordering::Relaxed);
            let r = push(&mut s, wheel, feed, stop);
            feed.watching.fetch_sub(1, Ordering::Relaxed);
            r
        }
    }
}

/// Sends the page every change until it is closed.
fn push(s: &mut TcpStream, wheel: &Shared, feed: &Feed, stop: &AtomicBool) -> std::io::Result<()> {
    #[derive(PartialEq)]
    enum Shown {
        Wheel(wheel::Mark),
        Game(u64),
    }
    let mut sent = None;
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let game = feed.game.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (mark, json) = {
            let mut w = wheel::lock(wheel);
            w.update(Instant::now());
            match game {
                // A spin during a word game shows the wheel until the winner has been seen.
                Some((nr, picture)) if !w.busy() => (Shown::Game(nr), picture),
                _ => (Shown::Wheel(w.mark()), w.json()),
            }
        };
        if sent.as_ref() != Some(&mark) {
            s.write_all(format!("data: {json}\n\n").as_bytes())?;
            sent = Some(mark);
            last = Instant::now();
        } else if last.elapsed() > Duration::from_secs(10) {
            s.write_all(b": still here\n\n")?; // notices closed pages
            last = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_the_key() {
        assert_eq!(route("GET /wheel?key=abc HTTP/1.1", "abc"), Route::Page);
        assert_eq!(route("GET /obs?key=abc HTTP/1.1", "abc"), Route::Page);
        assert_eq!(route("GET /font HTTP/1.1", "abc"), Route::Forbidden);
        assert_eq!(route("GET /events?x=1&key=abc HTTP/1.1", "abc"), Route::Events);
        for bad in ["GET /wheel HTTP/1.1", "GET /wheel?key=ab HTTP/1.1", "GET /events?key= HTTP/1.1", "GET /wheel?key=abcd HTTP/1.1"] {
            assert_eq!(route(bad, "abc"), Route::Forbidden, "{bad}");
        }
        assert_eq!(route("GET /wheel?key= HTTP/1.1", ""), Route::Forbidden);
        for bad in ["GET /settings.json?key=abc HTTP/1.1", "POST /wheel?key=abc HTTP/1.1", "GET /../wheel?key=abc HTTP/1.1", ""] {
            assert_eq!(route(bad, "abc"), Route::NotFound, "{bad}");
        }
    }

    #[test]
    fn other_pcs_only_when_allowed() {
        assert!(address(false).ip().is_loopback());
        assert!(address(true).ip().is_unspecified());
        assert_eq!(link("k", false), "http://127.0.0.1:47823/obs?key=k");
        assert!(link("k", true).ends_with(":47823/obs?key=k"));
    }
}
