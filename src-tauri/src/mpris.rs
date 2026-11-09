//! MPRIS source (Linux): what is playing, read from the player over D-Bus.
//!
//! The Spicetify bridge is the first choice: it brings Spotify's own lyrics,
//! the queue and the like button. This is the stand-in for when it is not
//! there (Spicetify not set up, broken by a Spotify update, or a player that
//! is not Spotify at all). It reads the track, position and play state from
//! the player's `org.mpris.MediaPlayer2.Player` interface and hands them to
//! the engine as the same messages the bridge sends, so lyrics (from the cache
//! or LRCLIB), history and the Discord status work unchanged. Transport
//! commands the app would send to the bridge go to the player instead.
//!
//! It only acts while no bridge is connected, and steps back the moment one
//! connects.
//!
//! Config: `[preferences] mpris` = `spotify` (default: Spotify clients only),
//! `any` (any music player; browsers are left out) or `off`.
//! Pushes extras["mpris"] = {player, name, can_seek, can_control} or null.

use crate::bridge::Outbox;
use crate::config::Config;
use crate::engine::Engine;
use futures_util::StreamExt;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use zbus::zvariant;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPS: &str = "org.freedesktop.DBus.Properties";
/// The bridge gets this long (from the app's start, and from the moment it
/// was last connected) before the stand-in takes over, so a Spotify that is
/// still starting, or a bridge that reconnects, is not interrupted.
const GRACE: Duration = Duration::from_secs(6);
/// Position is re-read this often while a player is being followed.
const POLL_ACTIVE: Duration = Duration::from_secs(2);
const POLL_IDLE: Duration = Duration::from_secs(5);
/// Signals arrive in bursts (a track change is several); one read answers them all.
const SETTLE: Duration = Duration::from_millis(40);
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// Never a music player: browsers (a video is not a song), proxies that
/// repeat another player, and phone bridges.
const NOT_MUSIC: &[&str] = &[
    "firefox", "chromium", "chrome", "brave", "edge", "vivaldi", "opera", "zen", "librewolf", "floorp", "epiphany",
    "plasma-browser-integration", "playerctld", "kdeconnect",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Spotify,
    Any,
}

pub fn mode_from(raw: Option<&str>) -> Mode {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("off" | "false" | "0" | "no") => Mode::Off,
        Some("any" | "all") => Mode::Any,
        _ => Mode::Spotify,
    }
}

/// The part of a bus name that names the player: "spotify", "vlc",
/// "mpv.instance123" -> "mpv".
fn player_key(bus_name: &str) -> String {
    let rest = bus_name.strip_prefix(PREFIX).unwrap_or(bus_name);
    rest.split('.').next().unwrap_or(rest).to_ascii_lowercase()
}

fn is_spotify(key: &str) -> bool {
    key.starts_with("spotify") || key == "ncspot" || key.starts_with("librespot") || key == "psst" || key == "spotube"
}

/// May this player be followed in this mode?
pub fn allowed(bus_name: &str, mode: Mode) -> bool {
    let key = player_key(bus_name);
    match mode {
        Mode::Off => false,
        Mode::Spotify => is_spotify(&key),
        Mode::Any => !NOT_MUSIC.iter().any(|n| key.starts_with(n)),
    }
}

/// One player, as read off its properties.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub uri: String,
    pub track_id: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub art: String,
    pub duration_ms: i64,
    pub position_ms: i64,
    pub playing: bool,
    pub stopped: bool,
    pub shuffle: Option<bool>,
    /// 0 off, 1 the context, 2 the track: the bridge's numbering.
    pub repeat: Option<u8>,
    pub volume: Option<f64>,
    pub can_seek: bool,
    pub can_control: bool,
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        // xesam:artist is a list; some players send one string anyway.
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The id Statusify knows the track by. A Spotify client's track becomes the
/// same `spotify:track:<id>` the bridge reports, so history, cached lyrics,
/// pinned lyrics and per-song offsets carry over between the two sources.
/// Anything else gets a stable id made from the player and the song.
pub fn track_uri(player: &str, url: &str, track_id: &str, artist: &str, title: &str, album: &str) -> String {
    for kind in ["track", "episode"] {
        let from_url = url.split_once(&format!("open.spotify.com/{kind}/")).map(|(_, id)| id);
        let from_id = track_id.split_once(&format!("/com/spotify/{kind}/")).map(|(_, id)| id);
        let from_uri = [url, track_id].into_iter().find_map(|s| s.strip_prefix(&format!("spotify:{kind}:")));
        if let Some(id) = from_url.or(from_id).or(from_uri) {
            let id: String = id.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if !id.is_empty() {
                return format!("spotify:{kind}:{id}");
            }
        }
    }
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(format!("{}\n{}\n{}", artist.to_lowercase(), title.to_lowercase(), album.to_lowercase()).as_bytes());
    format!("mpris:{player}:{}", &hex(&digest)[..16])
}

/// A player's properties (GetAll on the Player interface, as JSON) made into
/// a `Player`. None when it has nothing to show: no title, or an advert.
pub fn read_player(bus_name: &str, props: &Value) -> Option<Player> {
    let meta = props.get("Metadata").filter(|m| m.is_object())?;
    let title = text(meta.get("xesam:title"));
    let track_id = text(meta.get("mpris:trackid"));
    let url = text(meta.get("xesam:url"));
    if title.is_empty() || track_id.contains("/ad/") || url.starts_with("spotify:ad:") || track_id.ends_with("/NoTrack") {
        return None;
    }
    let artist = Some(text(meta.get("xesam:artist"))).filter(|a| !a.is_empty()).unwrap_or_else(|| text(meta.get("xesam:albumArtist")));
    let album = text(meta.get("xesam:album"));
    let art = Some(text(meta.get("mpris:artUrl"))).filter(|a| a.starts_with("https://") || a.starts_with("http://")).unwrap_or_default();
    let micros = |v: Option<&Value>| v.and_then(|x| x.as_f64()).map(|us| (us / 1000.0).round() as i64).filter(|ms| *ms >= 0);
    let status = props.get("PlaybackStatus").and_then(|s| s.as_str()).unwrap_or("");
    let flag = |k: &str, default: bool| props.get(k).and_then(|v| v.as_bool()).unwrap_or(default);
    let key = player_key(bus_name);
    Some(Player {
        uri: track_uri(&key, &url, &track_id, &artist, &title, &album),
        track_id,
        artist,
        title,
        album,
        art,
        duration_ms: micros(meta.get("mpris:length")).unwrap_or(0),
        position_ms: micros(props.get("Position")).unwrap_or(0),
        playing: status == "Playing",
        stopped: status == "Stopped",
        shuffle: props.get("Shuffle").and_then(|v| v.as_bool()),
        repeat: props.get("LoopStatus").and_then(|v| v.as_str()).map(|l| match l {
            "Track" => 2,
            "Playlist" => 1,
            _ => 0,
        }),
        volume: props.get("Volume").and_then(|v| v.as_f64()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0)),
        can_seek: flag("CanSeek", false),
        can_control: flag("CanControl", true),
    })
}

/// Which player to follow: one that is playing before one that is not, the
/// one already followed before a newcomer, a Spotify client before the rest.
pub fn pick(players: &[(String, Player)], following: Option<&str>) -> Option<usize> {
    let rank = |(name, p): &(String, Player)| {
        (p.playing as u8, (Some(name.as_str()) == following) as u8, is_spotify(&player_key(name)) as u8, !p.stopped as u8)
    };
    (0..players.len()).max_by_key(|&i| (rank(&players[i]), std::cmp::Reverse(i)))
}

/// A D-Bus value as JSON (what the rest of this file reads).
fn to_json(v: &zvariant::Value<'_>) -> Value {
    use zvariant::Value as V;
    match v {
        V::Str(s) => json!(s.as_str()),
        V::ObjectPath(p) => json!(p.as_str()),
        V::Signature(s) => json!(s.to_string()),
        V::Bool(b) => json!(b),
        V::U8(n) => json!(n),
        V::I16(n) => json!(n),
        V::U16(n) => json!(n),
        V::I32(n) => json!(n),
        V::U32(n) => json!(n),
        V::I64(n) => json!(n),
        V::U64(n) => json!(n),
        V::F64(n) => json!(n),
        V::Value(inner) => to_json(inner),
        V::Array(a) => Value::Array(a.iter().map(to_json).collect()),
        V::Structure(s) => Value::Array(s.fields().iter().map(to_json).collect()),
        V::Dict(d) => {
            let mut m = Map::new();
            for (k, val) in d.iter() {
                let key = match to_json(k) {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                m.insert(key, to_json(val));
            }
            Value::Object(m)
        }
        _ => Value::Null,
    }
}

async fn call<B>(conn: &zbus::Connection, dest: &str, iface: &str, method: &str, body: &B) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zvariant::DynamicType,
{
    match tokio::time::timeout(CALL_TIMEOUT, conn.call_method(Some(dest), PATH, Some(iface), method, body)).await {
        Ok(Ok(m)) => Ok(m),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("no answer".into()),
    }
}

async fn player_names(conn: &zbus::Connection) -> Vec<String> {
    let reply = tokio::time::timeout(
        CALL_TIMEOUT,
        conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &()),
    )
    .await;
    let Ok(Ok(m)) = reply else { return vec![] };
    let mut names: Vec<String> = m.body().deserialize::<Vec<String>>().unwrap_or_default().into_iter().filter(|n| n.starts_with(PREFIX)).collect();
    names.sort();
    names
}

async fn properties(conn: &zbus::Connection, dest: &str, iface: &str) -> Option<Value> {
    let m = call(conn, dest, PROPS, "GetAll", &(iface,)).await.ok()?;
    let body = m.body();
    let all: std::collections::HashMap<String, zvariant::OwnedValue> = body.deserialize().ok()?;
    Some(Value::Object(all.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()))
}

async fn set_property(conn: &zbus::Connection, dest: &str, name: &str, value: zvariant::Value<'_>) -> Result<(), String> {
    call(conn, dest, PROPS, "Set", &(PLAYER, name, value)).await.map(|_| ())
}

/// The player being followed and what was last told to the engine about it.
struct Following {
    name: String,
    identity: String,
    uri: String,
    last: Player,
    state_sent: Value,
    extra_sent: Value,
}

struct Source {
    engine: Arc<Engine>,
    outbox: Outbox,
    config: Arc<Config>,
    conn: zbus::Connection,
    cmd_tx: mpsc::UnboundedSender<Value>,
    following: Option<Following>,
    bridge_seen: Instant,
    like_noted: bool,
}

impl Source {
    fn mode(&self) -> Mode {
        mode_from(self.config.get("preferences", "mpris").as_deref())
    }

    /// Stop following: the player went away, the bridge came back or the
    /// setting was turned off. `pause` when nothing else is going to report.
    fn release(&mut self, why: &str, pause: bool) {
        let Some(f) = self.following.take() else { return };
        self.outbox.set_stand_in(None);
        self.engine.set_extra("mpris", Value::Null);
        crate::log(&format!("MPRIS  ·  no longer following {} ({why})", f.identity));
        if pause {
            self.engine.handle(&json!({"type": "position", "position_ms": f.last.position_ms, "duration_ms": f.last.duration_ms, "is_playing": false}));
        }
    }

    async fn refresh(&mut self) {
        if self.engine.snapshot().bridge_connected {
            self.bridge_seen = Instant::now();
            self.release("the Spicetify bridge is connected", false);
            return;
        }
        let mode = self.mode();
        if mode == Mode::Off {
            self.release("turned off in Settings", true);
            return;
        }
        if self.following.is_none() && self.bridge_seen.elapsed() < GRACE {
            return;
        }
        let mut players = Vec::new();
        for name in player_names(&self.conn).await.into_iter().filter(|n| allowed(n, mode)) {
            if let Some(p) = properties(&self.conn, &name, PLAYER).await.and_then(|props| read_player(&name, &props)) {
                players.push((name, p));
            }
        }
        // The bridge may have connected while the players were being asked.
        if self.engine.snapshot().bridge_connected {
            return;
        }
        let Some(i) = pick(&players, self.following.as_ref().map(|f| f.name.as_str())) else {
            self.release("no player with a song", true);
            return;
        };
        let (name, p) = players.swap_remove(i);
        if self.following.as_ref().is_some_and(|f| f.name != name) {
            self.release("another player is playing", false);
        }
        if self.following.is_none() {
            let identity = properties(&self.conn, &name, "org.mpris.MediaPlayer2")
                .await
                .and_then(|v| v.get("Identity").and_then(|i| i.as_str()).map(str::to_string))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| player_key(&name));
            crate::log(&format!("MPRIS  ·  following {identity} (no Spicetify bridge: lyrics come from the cache and LRCLIB)"));
            self.outbox.set_stand_in(Some(self.cmd_tx.clone()));
            self.following = Some(Following { name: name.clone(), identity, uri: String::new(), last: Player::default(), state_sent: Value::Null, extra_sent: Value::Null });
        }
        let f = self.following.as_mut().unwrap();
        if f.uri != p.uri {
            f.uri = p.uri.clone();
            self.engine.handle(&json!({
                "type": "track_change", "track_uri": p.uri, "artist": p.artist, "title": p.title,
                "album": p.album, "album_art": p.art, "duration_ms": p.duration_ms,
            }));
            // Nobody is going to send lyrics: ask LRCLIB now rather than after the usual wait.
            if self.engine.snapshot().lyrics.is_none() {
                self.engine.fetch_lrclib(p.uri.clone());
            }
        }
        self.engine.handle(&json!({"type": "position", "position_ms": p.position_ms, "duration_ms": p.duration_ms, "is_playing": p.playing}));
        let state = json!({"type": "player_state", "volume": p.volume, "shuffle": p.shuffle, "repeat": p.repeat, "liked": false});
        if f.state_sent != state {
            f.state_sent = state.clone();
            self.engine.handle(&state);
        }
        let extra = json!({"player": f.identity, "name": player_key(&f.name), "can_seek": p.can_seek, "can_control": p.can_control});
        if f.extra_sent != extra {
            f.extra_sent = extra.clone();
            self.engine.set_extra("mpris", extra);
        }
        f.last = p;
    }

    /// A command the app would have sent to the bridge.
    async fn command(&mut self, msg: Value) {
        let Some(f) = self.following.as_ref() else { return };
        let (dest, last) = (f.name.clone(), f.last.clone());
        let kind = msg.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let method = |m: &'static str| call(&self.conn, &dest, PLAYER, m, &());
        let seek_to = |ms: i64| {
            let (conn, dest, last) = (&self.conn, dest.clone(), last.clone());
            async move {
                let ms = ms.clamp(0, last.duration_ms.max(0).max(ms));
                match zvariant::ObjectPath::try_from(last.track_id.as_str()) {
                    Ok(id) => call(conn, &dest, PLAYER, "SetPosition", &(id, ms * 1000)).await,
                    // No usable track id: move by the difference instead.
                    Err(_) => call(conn, &dest, PLAYER, "Seek", &((ms - last.position_ms) * 1000,)).await,
                }
            }
        };
        let done = match kind {
            "skip_track" => method("Next").await.map(|_| ()),
            "player" => match msg.get("action").and_then(|a| a.as_str()).unwrap_or("toggle") {
                "next" => method("Next").await.map(|_| ()),
                "prev" => method("Previous").await.map(|_| ()),
                "pause" => method("Pause").await.map(|_| ()),
                "play" => method("Play").await.map(|_| ()),
                "shuffle" => match last.shuffle {
                    Some(on) => set_property(&self.conn, &dest, "Shuffle", (!on).into()).await,
                    None => Err("this player has no shuffle switch".into()),
                },
                "repeat" => match last.repeat {
                    Some(r) => set_property(&self.conn, &dest, "LoopStatus", ["Playlist", "Track", "None"][(r as usize).min(2)].into()).await,
                    None => Err("this player has no repeat switch".into()),
                },
                "like" => {
                    if !self.like_noted {
                        self.like_noted = true;
                        crate::log("MPRIS  ·  liking a song needs the Spicetify bridge");
                    }
                    Ok(())
                }
                _ => method("PlayPause").await.map(|_| ()),
            },
            "seek" => seek_to(msg.get("position_ms").and_then(|p| p.as_f64()).unwrap_or(0.0) as i64).await.map(|_| ()),
            "volume" => match msg.get("value").and_then(|v| v.as_f64()).filter(|v| v.is_finite()) {
                Some(v) => set_property(&self.conn, &dest, "Volume", v.clamp(0.0, 1.0).into()).await,
                None => Ok(()),
            },
            "skip_instrumental" => {
                let snap = self.engine.snapshot();
                let now = snap.estimated_position(crate::state::now_ms());
                match snap.lyrics.synced.iter().map(|l| l.start_ms).find(|s| *s > now + 500) {
                    Some(next) => seek_to(next).await.map(|_| ()),
                    None => Ok(()),
                }
            }
            // The queue is the bridge's; there is nothing to jump to here.
            _ => Ok(()),
        };
        if let Err(e) = done {
            crate::log(&format!("MPRIS  ·  {kind} failed: {e}"));
        }
    }
}

/// A stream that yields whenever something about a player may have changed.
async fn signals(conn: &zbus::Connection) -> Result<futures_util::stream::SelectAll<zbus::MessageStream>, zbus::Error> {
    use zbus::message::Type;
    let rules = [
        zbus::MatchRule::builder().msg_type(Type::Signal).interface(PROPS)?.member("PropertiesChanged")?.path(PATH)?.build(),
        zbus::MatchRule::builder().msg_type(Type::Signal).interface(PLAYER)?.member("Seeked")?.path(PATH)?.build(),
        zbus::MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")?
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg0ns("org.mpris.MediaPlayer2")?
            .build(),
    ];
    let mut streams = Vec::new();
    for rule in rules {
        streams.push(zbus::MessageStream::for_match_rule(rule, conn, Some(64)).await?);
    }
    Ok(futures_util::stream::select_all(streams))
}

/// Run for the life of the app. Without a session bus there is nothing to
/// read; it is tried again now and then (the bus can start after the app at login).
pub async fn run(engine: Arc<Engine>, outbox: Outbox, config: Arc<Config>) {
    let started = Instant::now();
    let mut said = false;
    loop {
        let conn = match zbus::Connection::session().await {
            Ok(c) => c,
            Err(e) => {
                if !said {
                    said = true;
                    crate::log(&format!("MPRIS  ·  no session bus ({e}); only the Spicetify bridge can be read"));
                }
                tokio::time::sleep(Duration::from_secs(30)).await;
                continue;
            }
        };
        let mut events = match signals(&conn).await {
            Ok(s) => s,
            Err(e) => {
                crate::log(&format!("MPRIS  ·  could not listen for player changes: {e}"));
                tokio::time::sleep(Duration::from_secs(30)).await;
                continue;
            }
        };
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
        let mut src = Source { engine: engine.clone(), outbox: outbox.clone(), config: config.clone(), conn, cmd_tx, following: None, bridge_seen: started, like_noted: false };
        loop {
            src.refresh().await;
            let wait = if src.following.is_some() { POLL_ACTIVE } else { POLL_IDLE.min(GRACE) };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                ev = events.next() => {
                    if ev.is_none() {
                        break; // the bus went away: connect again
                    }
                    // Let the rest of the burst arrive, then read once.
                    let _ = tokio::time::timeout(SETTLE, async { while events.next().await.is_some() {} }).await;
                }
                cmd = cmd_rx.recv() => {
                    if let Some(c) = cmd {
                        src.command(c).await;
                        // The player needs a moment before it reports the new state.
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                }
            }
        }
        src.release("the session bus closed", true);
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spotify_props(status: &str) -> Value {
        json!({
            "PlaybackStatus": status, "Position": 8_359_000i64, "Shuffle": true, "LoopStatus": "Track", "Volume": 0.49987,
            "CanSeek": true, "CanControl": true,
            "Metadata": {
                "mpris:trackid": "/com/spotify/track/7x8O57b6oXzmbwANbSy2wq", "mpris:length": 118_750_000u64,
                "mpris:artUrl": "https://i.scdn.co/image/ab67616d0000b273", "xesam:title": "12 Stout Street",
                "xesam:artist": ["Rx Papi"], "xesam:album": "100 Miles & Walk'in", "xesam:url": "https://open.spotify.com/track/7x8O57b6oXzmbwANbSy2wq",
            },
        })
    }

    #[test]
    fn a_spotify_track_gets_the_bridges_uri() {
        let p = read_player("org.mpris.MediaPlayer2.spotify", &spotify_props("Playing")).unwrap();
        assert_eq!(p.uri, "spotify:track:7x8O57b6oXzmbwANbSy2wq");
        assert_eq!((p.artist.as_str(), p.title.as_str()), ("Rx Papi", "12 Stout Street"));
        assert_eq!((p.duration_ms, p.position_ms), (118_750, 8_359));
        assert!(p.playing && !p.stopped && p.can_seek);
        assert_eq!((p.shuffle, p.repeat), (Some(true), Some(2)));
        assert_eq!(p.art, "https://i.scdn.co/image/ab67616d0000b273");
        // The track id alone is enough, and a query string is not part of the id.
        assert_eq!(track_uri("spotify", "", "/com/spotify/track/abc123", "", "", ""), "spotify:track:abc123");
        assert_eq!(track_uri("spotify", "https://open.spotify.com/track/abc123?si=x", "", "", "", ""), "spotify:track:abc123");
        assert_eq!(track_uri("spotify", "https://open.spotify.com/episode/ep9", "", "", "", ""), "spotify:episode:ep9");
    }

    #[test]
    fn another_players_track_gets_a_stable_id_of_its_own() {
        let a = track_uri("vlc", "file:///music/a.flac", "/org/videolan/vlc/playlist/7", "Artist", "Song", "Album");
        let b = track_uri("vlc", "file:///elsewhere/a.flac", "/org/videolan/vlc/playlist/9", "ARTIST", "song", "album");
        assert_eq!(a, b, "the same song is the same id wherever the file is");
        assert!(a.starts_with("mpris:vlc:") && a.len() == "mpris:vlc:".len() + 16);
        assert_ne!(a, track_uri("vlc", "", "", "Artist", "Other song", "Album"));
    }

    #[test]
    fn nothing_to_show_is_none() {
        assert!(read_player("x", &json!({"PlaybackStatus": "Playing"})).is_none(), "no metadata");
        assert!(read_player("x", &json!({"Metadata": {"xesam:title": "  "}})).is_none(), "no title");
        let ad = json!({"Metadata": {"xesam:title": "Advertisement", "mpris:trackid": "/com/spotify/ad/123"}});
        assert!(read_player("org.mpris.MediaPlayer2.spotify", &ad).is_none());
    }

    #[test]
    fn odd_metadata_is_read_anyway() {
        let p = read_player(
            "org.mpris.MediaPlayer2.mpv.instance42",
            &json!({"PlaybackStatus": "Paused", "Metadata": {"xesam:title": "T", "xesam:artist": "One String", "mpris:artUrl": "file:///tmp/cover.jpg", "mpris:length": 1500000.0}}),
        )
        .unwrap();
        assert_eq!(p.artist, "One String");
        assert_eq!(p.art, "", "a local file is no use to Discord or the page");
        assert_eq!(p.duration_ms, 1500);
        assert!(!p.playing && p.shuffle.is_none() && p.repeat.is_none());
        assert!(p.uri.starts_with("mpris:mpv:"));
    }

    #[test]
    fn modes_decide_which_players_count() {
        assert_eq!(mode_from(None), Mode::Spotify);
        assert_eq!(mode_from(Some(" Any ")), Mode::Any);
        assert_eq!(mode_from(Some("off")), Mode::Off);
        let (spotify, vlc, firefox) = ("org.mpris.MediaPlayer2.spotify", "org.mpris.MediaPlayer2.vlc", "org.mpris.MediaPlayer2.firefox.instance_1_23");
        assert!(allowed(spotify, Mode::Spotify) && !allowed(vlc, Mode::Spotify));
        assert!(allowed(spotify, Mode::Any) && allowed(vlc, Mode::Any));
        assert!(!allowed(firefox, Mode::Any) && !allowed("org.mpris.MediaPlayer2.playerctld", Mode::Any));
        assert!(!allowed(spotify, Mode::Off));
        assert!(allowed("org.mpris.MediaPlayer2.spotifyd.instance9", Mode::Spotify));
    }

    #[test]
    fn the_playing_player_is_followed() {
        let mk = |name: &str, playing: bool| (format!("{PREFIX}{name}"), Player { playing, ..Default::default() });
        let both = vec![mk("vlc", true), mk("spotify", true)];
        assert_eq!(pick(&both, None), Some(1), "Spotify before the rest");
        assert_eq!(pick(&both, Some(&format!("{PREFIX}vlc"))), Some(0), "the one already followed stays");
        let one_playing = vec![mk("spotify", false), mk("vlc", true)];
        assert_eq!(pick(&one_playing, Some(&format!("{PREFIX}spotify"))), Some(1), "playing beats paused");
        assert_eq!(pick(&[], None), None);
    }

    #[test]
    fn dbus_values_become_json() {
        use zvariant::Value as V;
        assert_eq!(to_json(&V::from("x")), json!("x"));
        assert_eq!(to_json(&V::from(118_750_000u64)), json!(118_750_000u64));
        assert_eq!(to_json(&V::Value(Box::new(V::from(true)))), json!(true));
        assert_eq!(to_json(&V::from(vec!["a", "b"])), json!(["a", "b"]));
    }
}
