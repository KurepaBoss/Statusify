//! YouTube Music, through Pear Desktop (github.com/pear-devs/pear-desktop)
//! and its "API Server" plugin on 127.0.0.1:26538. The other app is in ytmd.rs.
//!
//! `Translator` turns the plugin's messages into the ones the Spicetify
//! bridge sends, so the engine does not know the difference. It is pure
//! (messages + clock in, messages out), so it is tested headless; `run`
//! connects it. What the plugin does that needs care (seen with 3.12.1):
//!
//! - Positions are whole seconds, sent once a second and behind: at "7" the
//!   song is somewhere in 7.3 .. 7.6 s. Only a seek reports the exact time.
//!   So the time runs on our own clock and a report only pulls it back into
//!   the window that the report allows.
//! - A song can be announced twice, the second time over a second in and
//!   again with position 0. The repeat is not a new song.
//! - During an ad no position arrives. A song is passed on only once it moves,
//!   and one that stops moving counts as paused.

use crate::bridge::{Lease, Outbox, Source};
use crate::engine::Engine;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

pub const BASE: &str = "127.0.0.1:26538";
/// Track uris are this + the video id.
pub const URI: &str = "ytmusic:track:";
/// The name Pear Desktop shows in its "allow this app?" question.
const CLIENT_ID: &str = "Statusify";
/// Our place in the outbox (the WebSocket server counts up from 1).
const SLOT_ID: u64 = u64::MAX;
/// Where in second N the song can be when "N" is reported (ms after N).
const LAG: (f64, f64) = (300.0, 640.0);
/// The same once a seek has told the exact time: our clock is the better one.
const LAG_EXACT: (f64, f64) = (0.0, 900.0);
/// Further off than this is a seek or a stall, not drift.
const JUMP_MS: f64 = 1000.0;
/// Playing, but no position for this long: an ad, or buffering.
const STALL: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_secs(4);
/// How long the user has to answer Pear Desktop's question.
const ANSWER: Duration = Duration::from_secs(180);

#[path = "ytmd.rs"]
pub mod ytmd;

/// The apps that can play YouTube Music for us.
#[derive(Clone, Copy, PartialEq)]
pub enum App {
    Pear = 0,
    Ytmd = 1,
}

/// Publishes extras.ytmusic {status, app, code}: how the connection to each
/// app stands, and shows the one that got furthest.
pub struct Board {
    engine: Arc<Engine>,
    seen: std::sync::Mutex<[(&'static str, String); 2]>,
}

impl Board {
    pub fn new(engine: Arc<Engine>) -> Arc<Self> {
        Arc::new(Board { engine, seen: std::sync::Mutex::new([("off", String::new()), ("off", String::new())]) })
    }

    pub fn set(&self, app: App, status: &'static str, code: &str) {
        let mut g = self.seen.lock().unwrap();
        let new = (status, code.to_string());
        if g[app as usize] == new && self.engine.snapshot().extras.contains_key("ytmusic") {
            return;
        }
        let name = |a: App| if a == App::Pear { "pear" } else { "ytmdesktop" };
        if status != "off" && g[app as usize].0 != status {
            crate::log(&format!("YouTube Music ({}): {status}", name(app)));
        }
        g[app as usize] = new;
        let rank = |s: &str| ["off", "searching", "locked", "denied", "waiting", "connected"].iter().position(|x| *x == s);
        let best = if rank(g[1].0) > rank(g[0].0) { App::Ytmd } else { App::Pear };
        let (status, code) = &g[best as usize];
        let app = if matches!(*status, "off" | "searching") { "" } else { name(best) };
        self.engine.set_extra("ytmusic", json!({"status": status, "app": app, "code": code}));
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Song {
    id: String,
    title: String,
    artist: String,
    album: String,
    art: String,
    duration_ms: i64,
}

/// "Artist - Title" uploads: use the two halves. Songs and official videos
/// already have a clean title; there only a repeated artist name is dropped.
fn split_title(title: &str, artist: &str, kind: &str) -> (String, String) {
    if let Some((left, right)) = title.split_once(" - ") {
        let (l, r) = (left.trim(), right.trim());
        if !l.is_empty() && !r.is_empty() {
            if l.to_lowercase() == artist.trim().to_lowercase() {
                return (r.into(), artist.into());
            }
            if kind == "USER_GENERATED_CONTENT" {
                return (r.into(), l.into());
            }
        }
    }
    (title.into(), artist.into())
}

impl Song {
    fn from(v: &Value) -> Option<Song> {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let id = s("videoId");
        if id.is_empty() {
            return None;
        }
        let (title, artist) = split_title(&s("title"), &s("artist"), &s("mediaType"));
        let secs = v.get("songDuration").and_then(|x| x.as_f64()).filter(|d| d.is_finite()).unwrap_or(0.0);
        Some(Song { id, title, artist, album: s("album"), art: s("imageSrc"), duration_ms: (secs * 1000.0) as i64 })
    }
    fn uri(&self) -> String {
        format!("{URI}{}", self.id)
    }
}

pub struct Translator {
    song: Option<Song>,
    /// The engine has been told about `song`.
    announced: bool,
    playing: bool,
    /// Playing, but the position stands still.
    stalled: bool,
    anchor: (f64, Instant),
    /// The clock runs from an exactly known position.
    exact: bool,
    last_report: Instant,
    /// Every reported position is exact, whole seconds too (ytmd.rs).
    precise: bool,
    volume: f64,
    muted: bool,
    shuffle: bool,
    repeat: u8,
    pub liked: bool,
}

impl Translator {
    pub fn new(now: Instant) -> Self {
        Translator {
            song: None,
            announced: false,
            playing: false,
            stalled: false,
            anchor: (0.0, now),
            exact: false,
            last_report: now,
            precise: false,
            volume: 1.0,
            muted: false,
            shuffle: false,
            repeat: 0,
            liked: false,
        }
    }

    fn running(&self) -> bool {
        self.playing && !self.stalled
    }

    pub fn position(&self, now: Instant) -> f64 {
        let run = if self.running() { (now - self.anchor.1).as_secs_f64() * 1000.0 } else { 0.0 };
        let p = self.anchor.0 + run;
        match self.song.as_ref().map_or(0, |s| s.duration_ms) {
            0 => p,
            d => p.min(d as f64),
        }
    }

    /// Bring the clock in line with a reported position (seconds).
    fn correct(&mut self, secs: f64, now: Instant) {
        let ms = secs * 1000.0;
        let est = self.position(now);
        let lag = if self.exact { LAG_EXACT } else { LAG };
        let p = if self.precise || secs.fract() > 0.001 {
            self.exact = true;
            ms
        } else if (est - (ms + (LAG.0 + LAG.1) / 2.0)).abs() > JUMP_MS {
            self.exact = false;
            ms + (LAG.0 + LAG.1) / 2.0
        } else {
            est.clamp(ms + lag.0, ms + lag.1)
        };
        self.anchor = (p, now);
    }

    fn position_msg(&self, now: Instant) -> Value {
        json!({"type": "position", "position_ms": self.position(now) as i64,
               "duration_ms": self.song.as_ref().map_or(0, |s| s.duration_ms), "is_playing": self.running()})
    }

    pub fn player_state(&self) -> Value {
        json!({"type": "player_state", "volume": if self.muted { 0.0 } else { self.volume },
               "shuffle": self.shuffle, "repeat": self.repeat, "liked": self.liked})
    }

    /// Everything the engine needs to pick up from here (request_state).
    pub fn state(&self, now: Instant) -> Vec<Value> {
        let mut out = vec![self.player_state()];
        if let Some(s) = self.song.as_ref().filter(|_| self.announced) {
            out.push(json!({"type": "track_change", "track_uri": s.uri(), "artist": s.artist, "title": s.title,
                            "album": s.album, "album_art": s.art, "duration_ms": s.duration_ms}));
            out.push(self.position_msg(now));
            // No lyrics of its own: straight to LRCLIB (cached ones stay up).
            out.push(json!({"type": "lyrics", "track_uri": s.uri(), "mode": "none", "source": "YouTube Music"}));
        }
        out
    }

    /// One message from the plugin.
    pub fn on_message(&mut self, m: &Value, now: Instant) -> Vec<Value> {
        let pos = m.get("position").and_then(|p| p.as_f64()).filter(|p| p.is_finite() && *p >= 0.0);
        let mut out = vec![];
        let mut options = false;
        if let Some(v) = m.get("volume").and_then(|v| v.as_f64()) {
            self.volume = (v / 100.0).clamp(0.0, 1.0);
            options = true;
        }
        if let Some(v) = m.get("muted").and_then(|v| v.as_bool()) {
            self.muted = v;
            options = true;
        }
        if let Some(v) = m.get("shuffle").and_then(|v| v.as_bool()) {
            self.shuffle = v;
            options = true;
        }
        if let Some(v) = m.get("repeat").and_then(|v| v.as_str()) {
            self.repeat = match v {
                "ALL" => 1,
                "ONE" => 2,
                _ => 0,
            };
            options = true;
        }
        if options {
            out.push(self.player_state());
        }
        match m.get("type").and_then(|t| t.as_str()).unwrap_or("") {
            "PLAYER_INFO" | "VIDEO_CHANGED" => {
                let Some(song) = m.get("song").and_then(Song::from) else { return out };
                if self.song.as_ref().is_some_and(|s| s.id == song.id) {
                    if !self.announced {
                        self.song = Some(song); // the album can come later
                    }
                    return out;
                }
                let paused = m["song"].get("isPaused").and_then(|p| p.as_bool()).unwrap_or(false);
                let playing = m.get("isPlaying").and_then(|p| p.as_bool()).unwrap_or(!paused);
                if self.announced && self.running() {
                    out.push(json!({"type": "paused"}));
                }
                self.song = Some(song);
                self.playing = playing;
                self.stalled = false;
                self.announced = false;
                self.liked = false;
                self.exact = false;
                self.anchor = (pos.unwrap_or(0.0) * 1000.0, now);
                self.last_report = now;
                if !playing {
                    // Opened on a paused song: nothing will move, show it.
                    self.announced = true;
                    out.extend(self.state(now));
                }
            }
            "POSITION_CHANGED" => {
                let Some(p) = pos else { return out };
                if self.song.is_none() {
                    return out;
                }
                self.last_report = now;
                self.correct(p, now);
                self.stalled = false;
                if self.announced {
                    out.push(self.position_msg(now));
                } else if p > 0.0 {
                    self.announced = true;
                    out.extend(self.state(now));
                }
            }
            "PLAYER_STATE_CHANGED" => {
                let playing = m.get("isPlaying").and_then(|p| p.as_bool()).unwrap_or(false);
                let est = self.position(now);
                // Rounded down here, so anything within that second is right.
                let p = pos.map_or(est, |s| {
                    let ms = s * 1000.0;
                    if self.precise || s.fract() > 0.001 {
                        return ms;
                    }
                    if (ms - 50.0..ms + JUMP_MS + 50.0).contains(&est) { est } else { ms + 500.0 }
                });
                self.anchor = (p, now);
                self.playing = playing;
                self.stalled = false;
                self.last_report = now;
                if self.announced {
                    out.push(self.position_msg(now));
                }
            }
            _ => {}
        }
        out
    }

    /// Call about twice a second: notices that the song stands still.
    pub fn tick(&mut self, now: Instant) -> Vec<Value> {
        if self.announced && self.running() && now - self.last_report >= STALL {
            self.anchor = (self.position(self.last_report.max(self.anchor.1)), now);
            self.stalled = true;
            self.exact = false;
            return vec![self.position_msg(now)];
        }
        vec![]
    }
}

/// The plugin call for one of the app's commands: path, body.
fn command(m: &Value, engine: &Engine) -> Option<(&'static str, Value)> {
    let seek = |ms: i64| ("seek-to", json!({"seconds": ms.max(0) as f64 / 1000.0}));
    Some(match m.get("type")?.as_str()? {
        "skip_track" => ("next", json!({})),
        "seek" => seek(m.get("position_ms")?.as_i64()?),
        "volume" => ("volume", json!({"volume": (m.get("value")?.as_f64()?.clamp(0.0, 1.0) * 100.0).round()})),
        "player" => match m.get("action")?.as_str()? {
            "next" => ("next", json!({})),
            "prev" => ("previous", json!({})),
            "play" => ("play", json!({})),
            "pause" => ("pause", json!({})),
            "shuffle" => ("shuffle", json!({})),
            "repeat" => ("switch-repeat", json!({"iteration": 1})),
            "like" => ("like", json!({})),
            _ => ("toggle-play", json!({})),
        },
        "skip_instrumental" => {
            let s = engine.snapshot();
            let pos = s.estimated_position(crate::state::now_ms());
            seek(s.lyrics.synced.iter().find(|l| l.start_ms > pos + 500)?.start_ms)
        }
        _ => return None,
    })
}

struct Client {
    http: reqwest::Client,
    base: String,
}

enum Denied {
    /// Nothing is listening, or it is not the plugin.
    Absent,
    /// The user pressed Deny.
    Refused,
}

impl Client {
    /// Ask for access. Pear Desktop asks the user the first time and
    /// remembers the answer, so nothing has to be stored on our side.
    async fn token(&self, on_wait: impl FnOnce()) -> Result<String, Denied> {
        let call = self.http.post(format!("http://{}/auth/{CLIENT_ID}", self.base)).timeout(ANSWER).send();
        tokio::pin!(call);
        let r = match tokio::time::timeout(Duration::from_millis(1500), &mut call).await {
            Ok(r) => r,
            Err(_) => {
                on_wait();
                call.await
            }
        };
        let r = r.map_err(|_| Denied::Absent)?;
        if r.status() == reqwest::StatusCode::FORBIDDEN {
            return Err(Denied::Refused);
        }
        let v: Value = r.json().await.map_err(|_| Denied::Absent)?;
        v.get("accessToken").and_then(|t| t.as_str()).map(str::to_string).ok_or(Denied::Absent)
    }

    async fn post(&self, token: &str, path: &str, body: Value) -> bool {
        let r = self.http.post(format!("http://{}/api/v1/{path}", self.base)).bearer_auth(token).json(&body).timeout(Duration::from_secs(3)).send().await;
        r.is_ok_and(|r| r.status().is_success())
    }

    async fn liked(&self, token: &str) -> Option<bool> {
        let r = self.http.get(format!("http://{}/api/v1/like-state", self.base)).bearer_auth(token).timeout(Duration::from_secs(3)).send().await.ok()?;
        let v: Value = r.json().await.ok()?;
        Some(v.get("state")?.as_str()? == "LIKE")
    }
}

fn enabled(e: &Engine) -> bool {
    e.config().is_some_and(|c| c.get_bool("preferences", "ytmusic", false))
}

/// Keep a connection to Pear Desktop while the setting is on.
pub async fn run(engine: Arc<Engine>, outbox: Outbox, base: String, board: Arc<Board>) {
    let c = Client { http: reqwest::Client::builder().no_proxy().build().expect("http client"), base };
    let mut refused = false;
    loop {
        let status = |s: &'static str| board.set(App::Pear, s, "");
        if !enabled(&engine) {
            refused = false;
            status("off");
            tokio::time::sleep(Duration::from_millis(700)).await;
            continue;
        }
        if refused {
            // Never nag: asked again only after off and on.
            tokio::time::sleep(Duration::from_millis(700)).await;
            continue;
        }
        // Nothing listens: the common case, checked without a request.
        if tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(&c.base)).await.is_ok_and(|r| r.is_ok()) {
            match c.token(|| status("waiting")).await {
                Ok(token) => {
                    if let Ok((ws, _)) = tokio_tungstenite::connect_async(format!("ws://{}/api/v1/ws?token={token}", c.base)).await {
                        status("connected");
                        session(&c, &token, ws, &engine, &outbox).await;
                    }
                }
                Err(Denied::Refused) => {
                    refused = true;
                    status("denied");
                    continue;
                }
                Err(Denied::Absent) => {}
            }
        }
        if enabled(&engine) {
            status("searching");
            tokio::time::sleep(RETRY).await;
        }
    }
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn session(c: &Client, token: &str, mut ws: Ws, engine: &Arc<Engine>, outbox: &Outbox) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let (lease, _) = Lease::take(outbox, engine, SLOT_ID, tx, Source::YtMusic);
    let mut t = Translator::new(Instant::now());
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    // The like button has no message of its own: read a moment after a new
    // song and after pressing it.
    let mut like_at: Option<Instant> = None;
    let mut song = None;
    loop {
        let out = tokio::select! {
            m = ws.next() => {
                let Some(Ok(m)) = m else { break };
                let Message::Text(text) = m else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                t.on_message(&v, Instant::now())
            }
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                if cmd["type"] == "request_state" {
                    t.state(Instant::now())
                } else {
                    if let Some((path, body)) = command(&cmd, engine) {
                        if !c.post(token, path, body).await {
                            crate::log(&format!("YouTube Music: {path} failed"));
                        }
                        if path == "like" {
                            like_at = Some(Instant::now() + Duration::from_millis(400));
                        }
                    }
                    vec![]
                }
            }
            _ = tick.tick() => {
                if !enabled(engine) {
                    break;
                }
                if like_at.is_some_and(|a| Instant::now() >= a) {
                    like_at = None;
                    if let Some(l) = c.liked(token).await {
                        t.liked = l;
                        lease.feed(&t.player_state());
                    }
                }
                t.tick(Instant::now())
            }
        };
        let id = t.song.as_ref().map(|s| s.id.clone());
        if id != song {
            song = id;
            like_at = Some(Instant::now() + Duration::from_millis(1500));
        }
        for v in out {
            lease.feed(&v);
        }
    }
}

#[cfg(test)]
#[path = "ytmusic_tests.rs"]
mod tests;
