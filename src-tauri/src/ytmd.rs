//! YouTube Music through YouTube Music Desktop App (github.com/ytmdesktop/ytmdesktop)
//! and its "Companion server" on 127.0.0.1:9863.
//!
//! Seen with 2.1.0: the whole player state arrives over Socket.IO about four
//! times a second, with the exact position and a flag for ads. While a song
//! changes the old position is still sent, also once more with the first
//! "Playing" of the new one: a position counts only once it has moved.
//!
//! Access: the user turns on "Enable companion authorization" there, we get a
//! code, the app shows the same code and asks to allow us (for 30 seconds),
//! and we keep the token it hands out.

use super::*;
use std::collections::VecDeque;

pub const BASE: &str = "127.0.0.1:9863";
const NAMESPACE: &str = "/api/v1/realtime";
const SLOT_ID: u64 = u64::MAX - 1;
/// It answers five questions for access a minute, no more.
const ASK_AGAIN: Duration = Duration::from_secs(13);
/// It takes two commands a second.
const COMMAND_GAP: Duration = Duration::from_millis(520);
/// The app gives the user 30 seconds.
const ANSWER: Duration = Duration::from_secs(40);
/// Our own clock is brought in line this often while nothing is odd.
const RESYNC: Duration = Duration::from_secs(1);
const OFF_BY_MS: f64 = 150.0;
const SEEK_WAIT: Duration = Duration::from_millis(1800);
const SILENT: Duration = Duration::from_secs(60);

pub struct State {
    t: Translator,
    options: Value,
    playing: Option<bool>,
    synced: Option<Instant>,
    /// The position in the last update, as sent.
    raw: f64,
    /// We just asked for this position (ms): what comes from elsewhere is not
    /// believed until it gets there, or until then.
    seeking: Option<(f64, Instant)>,
}

impl State {
    pub fn new(now: Instant) -> Self {
        State { t: Translator { precise: true, ..Translator::new(now) }, options: Value::Null, playing: None, synced: None, raw: f64::NAN, seeking: None }
    }

    /// One "state-update".
    pub fn on_state(&mut self, s: &Value, now: Instant) -> Vec<Value> {
        let (p, v) = (&s["player"], &s["video"]);
        let mut out = vec![];
        let liked = v["likeStatus"] == 2;
        let options = json!({"volume": p["volume"], "muted": p["muted"], "shuffle": p["queue"]["shuffleEnabled"] == true,
            "repeat": match p["queue"]["repeatMode"].as_i64() { Some(1) => "ALL", Some(2) => "ONE", _ => "NONE" }});
        if options != self.options || liked != self.t.liked {
            self.t.liked = liked;
            out.extend(self.t.on_message(&options, now));
            self.options = options;
        }
        let ad = p["adPlaying"] == true;
        let playing = match p["trackState"].as_i64() {
            _ if ad => Some(false),
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        };
        let id = v["id"].as_str().unwrap_or("");
        if !id.is_empty() && !v["title"].as_str().unwrap_or("").is_empty() {
            let new = self.t.song.as_ref().is_none_or(|x| x.id != id);
            // Until a song is passed on its details may still be filled in.
            if new || !self.t.announced {
                let art = v["thumbnails"].as_array().and_then(|a| a.iter().max_by_key(|t| t["width"].as_i64().unwrap_or(0))).map(|t| t["url"].clone());
                out.extend(self.t.on_message(
                    &json!({"type": "VIDEO_CHANGED", "isPlaying": true, "song": {"videoId": id, "title": v["title"], "artist": v["author"],
                        "album": v["album"], "imageSrc": art, "songDuration": v["durationSeconds"]}}),
                    now,
                ));
            }
            if new {
                self.playing = None;
                self.synced = None;
                self.seeking = None;
            }
        }
        let pos = p["videoProgress"].as_f64().unwrap_or(0.0);
        let mut old = pos == std::mem::replace(&mut self.raw, pos);
        if let Some((to, until)) = self.seeking {
            if now < until && (pos * 1000.0 - to).abs() > 1500.0 {
                old = true;
            } else if !old {
                self.seeking = None;
            }
        }
        let Some(playing) = playing else { return out };
        if self.t.song.is_none() {
            return out;
        }
        if self.playing != Some(playing) {
            self.playing = Some(playing);
            self.synced = None;
            // The position during an ad is the ad's.
            let at = if ad || old { Value::Null } else { json!(pos) };
            out.extend(self.t.on_message(&json!({"type": "PLAYER_STATE_CHANGED", "isPlaying": playing, "position": at}), now));
        }
        if ad || old {
            return out;
        }
        if !self.t.announced && !playing && pos > 0.0 {
            // Opened on a paused song: it does not move, show it.
            self.t.announced = true;
            out.extend(self.t.state(now));
        }
        let off = (self.t.position(now) - pos * 1000.0).abs() > OFF_BY_MS;
        if off || (playing && self.synced.is_none_or(|x| now - x >= RESYNC)) {
            self.synced = Some(now);
            out.extend(self.t.on_message(&json!({"type": "POSITION_CHANGED", "position": pos}), now));
        }
        out
    }

    /// The app takes a moment to seek. Be there at once, so that the next press
    /// of a seek key goes on from the new place.
    fn seek(&mut self, secs: f64, now: Instant) -> Vec<Value> {
        if !self.t.announced {
            return vec![];
        }
        self.seeking = Some((secs * 1000.0, now + SEEK_WAIT));
        self.t.on_message(&json!({"type": "POSITION_CHANGED", "position": secs}), now)
    }

    /// Our command as one of the app's.
    fn command(&self, m: &Value, engine: &Engine) -> Option<Value> {
        let (path, body) = super::command(m, engine)?;
        Some(match path {
            "next" | "previous" | "play" | "pause" | "shuffle" => json!({"command": path}),
            "toggle-play" => json!({"command": "playPause"}),
            "like" => json!({"command": "toggleLike"}),
            "seek-to" => json!({"command": "seekTo", "data": body["seconds"]}),
            "volume" => json!({"command": "setVolume", "data": body["volume"]}),
            "switch-repeat" => json!({"command": "repeatMode", "data": (self.t.repeat + 1) % 3}),
            _ => return None,
        })
    }
}

/// Commands waiting for their turn. Dragging a slider sends many; only the
/// last value matters.
#[derive(Default)]
struct Queue(VecDeque<Value>);

impl Queue {
    fn push(&mut self, c: Value) {
        if c.get("data").is_some() {
            self.0.retain(|q| q["command"] != c["command"]);
        }
        self.0.push_back(c);
        while self.0.len() > 6 {
            self.0.pop_front();
        }
    }
}

enum Ask {
    /// Nothing listens there, or it is something else.
    Absent,
    /// It is there, but does not take requests for access now.
    Locked,
    Refused,
}

struct Api {
    http: reqwest::Client,
    base: String,
}

impl Api {
    async fn post(&self, path: &str, body: Value, limit: Duration) -> Option<(u16, Value)> {
        let r = self.http.post(format!("http://{}/api/v1/{path}", self.base)).json(&body).timeout(limit).send().await.ok()?;
        let code = r.status().as_u16();
        Some((code, r.json().await.unwrap_or(Value::Null)))
    }

    async fn token(&self, on_code: impl FnOnce(&str)) -> Result<String, Ask> {
        let id = "statusify";
        let body = json!({"appId": id, "appVersion": env!("CARGO_PKG_VERSION"), "appName": CLIENT_ID});
        let (status, v) = self.post("auth/requestcode", body, Duration::from_secs(5)).await.ok_or(Ask::Absent)?;
        let Some(code) = v["code"].as_str().filter(|_| status == 200) else {
            return Err(if status == 403 || status == 429 { Ask::Locked } else { Ask::Absent });
        };
        on_code(code);
        let (_, v) = self.post("auth/request", json!({"appId": id, "code": code}), ANSWER).await.ok_or(Ask::Absent)?;
        v["token"].as_str().map(str::to_string).ok_or(Ask::Refused)
    }

    async fn command(&self, token: &str, body: &Value) -> bool {
        let r = self.http.post(format!("http://{}/api/v1/command", self.base)).header("authorization", token).json(body).timeout(Duration::from_secs(3)).send().await;
        r.is_ok_and(|r| r.status().is_success())
    }
}

fn saved_token(e: &Engine) -> Option<String> {
    e.config()?.get("ytmdesktop", "token").filter(|t| !t.trim().is_empty())
}

/// Keep a connection to YouTube Music Desktop App while the setting is on.
pub async fn run(engine: Arc<Engine>, outbox: Outbox, base: String, board: Arc<Board>) {
    let api = Arc::new(Api { http: reqwest::Client::builder().no_proxy().build().expect("http client"), base });
    let mut refused = false;
    let mut asked: Option<Instant> = None;
    loop {
        if !enabled(&engine) {
            refused = false;
            asked = None;
            board.set(App::Ytmd, "off", "");
            tokio::time::sleep(Duration::from_millis(700)).await;
            continue;
        }
        if refused {
            // Never nag: asked again only after off and on.
            tokio::time::sleep(Duration::from_millis(700)).await;
            continue;
        }
        if !tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(&api.base)).await.is_ok_and(|r| r.is_ok()) {
            board.set(App::Ytmd, "searching", "");
        } else if let Some(token) = saved_token(&engine) {
            if session(&api, &token, &engine, &outbox, &board).await == End::BadToken {
                if let Some(c) = engine.config() {
                    c.remove("ytmdesktop", "token");
                }
                continue;
            }
            if enabled(&engine) {
                board.set(App::Ytmd, "searching", "");
            }
        } else if asked.is_none_or(|a| a.elapsed() >= ASK_AGAIN) {
            asked = Some(Instant::now());
            match api.token(|code| board.set(App::Ytmd, "waiting", code)).await {
                Ok(token) => {
                    if let Some(c) = engine.config() {
                        c.set("ytmdesktop", "token", &token);
                    }
                    continue;
                }
                Err(Ask::Refused) => {
                    refused = true;
                    board.set(App::Ytmd, "denied", "");
                    continue;
                }
                Err(Ask::Locked) => board.set(App::Ytmd, "locked", ""),
                Err(Ask::Absent) => board.set(App::Ytmd, "searching", ""),
            }
        }
        for _ in 0..4 {
            if !enabled(&engine) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
    }
}

#[derive(PartialEq)]
enum End {
    Closed,
    BadToken,
}

/// One Socket.IO text frame, as far as we need the protocol.
#[derive(Debug, PartialEq)]
enum Frame {
    Open,
    Ping,
    Joined,
    Rejected,
    State(Value),
    Other,
}

fn frame(text: &str) -> Frame {
    if text == "2" {
        return Frame::Ping;
    }
    if text.starts_with('0') {
        return Frame::Open;
    }
    let mine = |kind: &str| text.strip_prefix(kind).and_then(|r| r.strip_prefix(NAMESPACE));
    if mine("40").is_some() {
        return Frame::Joined;
    }
    if mine("44").is_some() {
        return Frame::Rejected;
    }
    let event = mine("42").and_then(|r| r.strip_prefix(',')).and_then(|r| serde_json::from_str::<Value>(r).ok());
    match event {
        Some(mut e) if e[0] == "state-update" => Frame::State(e[1].take()),
        _ => Frame::Other,
    }
}

async fn session(api: &Arc<Api>, token: &str, engine: &Arc<Engine>, outbox: &Outbox, board: &Board) -> End {
    use futures_util::SinkExt;
    let url = format!("ws://{}/socket.io/?EIO=4&transport=websocket", api.base);
    let Ok(Ok((mut ws, _))) = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(url)).await else { return End::Closed };
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    // Taken once we are let in.
    let mut tx = Some(tx);
    let mut lease: Option<Lease> = None;
    let mut st = State::new(Instant::now());
    let mut queue = Queue::default();
    let mut sent = Instant::now() - COMMAND_GAP;
    let mut heard = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    loop {
        let out = tokio::select! {
            m = ws.next() => {
                let Some(Ok(m)) = m else { return End::Closed };
                heard = Instant::now();
                let Message::Text(text) = m else { continue };
                match frame(&text) {
                    Frame::Open => {
                        let _ = ws.send(Message::text(format!("40{NAMESPACE},{}", json!({"token": token})))).await;
                        continue;
                    }
                    Frame::Ping => {
                        let _ = ws.send(Message::text("3")).await;
                        continue;
                    }
                    Frame::Joined => {
                        if let Some(tx) = tx.take() {
                            lease = Some(Lease::take(outbox, engine, SLOT_ID, tx, Source::YtMusic).0);
                            board.set(App::Ytmd, "connected", "");
                            // Nothing is sent until something changes; ask once.
                            let r = api.http.get(format!("http://{}/api/v1/state", api.base)).header("authorization", token).timeout(Duration::from_secs(3)).send().await;
                            match r { Ok(r) if r.status().is_success() => st.on_state(&r.json().await.unwrap_or(Value::Null), Instant::now()), _ => vec![] }
                        } else {
                            continue;
                        }
                    }
                    Frame::Rejected => return End::BadToken,
                    Frame::State(s) => st.on_state(&s, Instant::now()),
                    Frame::Other => continue,
                }
            }
            cmd = rx.recv(), if tx.is_none() => {
                let Some(cmd) = cmd else { return End::Closed };
                if cmd["type"] == "request_state" {
                    st.t.state(Instant::now())
                } else {
                    let Some(c) = st.command(&cmd, engine) else { continue };
                    let to = c["data"].as_f64().filter(|_| c["command"] == "seekTo");
                    queue.push(c);
                    to.map_or(vec![], |s| st.seek(s, Instant::now()))
                }
            }
            _ = tick.tick() => {
                if !enabled(engine) || heard.elapsed() > SILENT {
                    return End::Closed;
                }
                st.t.tick(Instant::now())
            }
        };
        if sent.elapsed() >= COMMAND_GAP {
            if let Some(c) = queue.0.pop_front() {
                sent = Instant::now();
                let (api, token) = (api.clone(), token.to_string());
                tokio::spawn(async move {
                    if !api.command(&token, &c).await {
                        crate::log(&format!("YouTube Music: {} failed", c["command"].as_str().unwrap_or("command")));
                    }
                });
            }
        }
        if let Some(l) = &lease {
            for v in out {
                l.feed(&v);
            }
        }
    }
}

#[cfg(test)]
#[path = "ytmd_tests.rs"]
mod tests;
