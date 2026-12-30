//! The app's live state, as the UI sees it.

use crate::lyrics::Lyrics;
use serde::Serialize;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Default, PartialEq)]
pub struct Track {
    pub uri: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub album_art: String,
    pub blacklisted: bool,
    /// Every artist, "A, B", when the player names more than one ("" = just `artist`).
    pub artists: String,
    /// The song's page on the web, when its uri does not say it.
    pub link: String,
}

/// Cloned many times a second, so the big parts (lyrics, extras) are shared.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Snapshot {
    pub track: Option<Track>,
    pub position_ms: i64,
    /// Wall-clock (epoch ms) when position_ms was reported, so the UI and the
    /// presence loop can extrapolate between bridge updates.
    pub position_at_ms: i64,
    pub duration_ms: i64,
    pub is_playing: bool,
    pub lyrics: Arc<Lyrics>,
    pub bridge_connected: bool,
    pub discord_user: Option<String>,
    pub note: String,
    /// Feature data (Engine::set_extra), e.g. extras["translation"].
    pub extras: Arc<serde_json::Map<String, serde_json::Value>>,
}

/// A position report that changed nothing else: all the UI needs of it.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Position {
    /// The track it is for ("" = none).
    pub uri: String,
    pub position_ms: i64,
    pub position_at_ms: i64,
}

impl Snapshot {
    pub fn estimated_position(&self, now_ms: i64) -> i64 {
        let mut p = self.position_ms;
        if self.is_playing {
            p += (now_ms - self.position_at_ms).max(0);
        }
        if self.duration_ms > 0 {
            p = p.min(self.duration_ms);
        }
        p
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}
