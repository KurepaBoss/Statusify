//! What the Discord profile shows, and when (port of main.py's rpc_loop).
//!
//! Every publish decision re-plans the next 30 s of song with the beam-search
//! planner (engine::plan, port of statusify_presence_plan.py) under Discord's
//! 5-per-20-s SET_ACTIVITY limit, then acts on the plan's first update. The
//! loop also handles: the RPC switch (clear once on the falling edge), pause
//! (clear, or a "⏸ Paused" presence with show_paused_rpc), the blacklist, the
//! settle time after a track change (rapid skips would burn the budget), the
//! hold after a burst of seeks, the per-track lyric offset, instrumental
//! markers, and counting lines the song moved past before their words reached
//! Discord.
//!
//! Every SET_ACTIVITY frame, the paused indicator included, goes through one
//! ledger and never leaves while it is full. Discord's own client sends at most
//! 5 changes of the user's presence per 20 s and holds back the newest one when
//! that is used up. The limit is shared with changes we never see (idle, a
//! detected game, another app), so the planner avoids filling it
//! (plan::FULL_WEIGHT).
//! A clear never waits: the connection hangs up and dials again
//! (discord::Update) and Discord drops the closed socket's activity at once.
//! That is a change of the presence too, so it does take a slot. A slot counts
//! from Discord's answer, not from when we sent. A pause is acted on only
//! once it has lasted PAUSE_HOLD, so a quick pause/resume sends nothing. The
//! paused indicator, being a frame, also leaves a slot free for the resume.
//! The ledger survives a Discord reconnect.
//!
//! `Presence::tick` is pure (snapshot + clock + settings in, effects out) so
//! it is tested headless; `run_loop` drives it against the engine.

use crate::censor::{censor, Hide};
use crate::font::{units, Font};
use crate::engine::plan::{self, Kind, Limits, Publish, Unit};
use crate::engine::Engine;
use crate::lyrics::{instrumental_gaps, join_lines, Lyrics};
use crate::state::Snapshot;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Discord's limit on changes of the user's presence per RATE_WINDOW, whoever
/// makes them.
pub const RATE_CALLS: usize = 5;
pub const RATE_WINDOW: Duration = Duration::from_secs(20);
pub const MAX_STATE: usize = 128;
/// A seek, a stall or a big offset change moves playback off the clock a
/// plan was made on; past this much drift, plan again from here.
pub const PLAN_DRIFT_MS: f64 = 1500.0;
/// After a track change nothing is sent for this long (rapid skips) when its
/// lyrics are not known yet, so the bridge's answer usually lands before the
/// first frame, and during a skip burst.
pub const CALIBRATION: Duration = Duration::from_millis(1500);
/// The same wait once the lyrics are known (pinned, prefetched, cached, or
/// they have just arrived) and the change is the first in a while.
pub const KNOWN_SETTLE: Duration = Duration::from_millis(400);
/// Resuming the track that was paused (lyrics known) only debounces
/// pause/play spam; without lyrics it waits CALIBRATION like any first frame.
pub const RESUME_SETTLE: Duration = Duration::from_millis(300);
/// A pause takes the profile down only once it has lasted this long. A quick
/// pause and resume (a mis-press, a Bluetooth hiccup, a bridge blip) leaves
/// the profile alone and sends nothing, instead of a clear and a republish.
pub const PAUSE_HOLD: Duration = Duration::from_millis(1500);
/// Slots a pause must leave free before it shows the paused indicator
/// (show_paused_rpc): the resume that follows can always put the presence
/// back at once. An indicator that took the last slot would leave the
/// profile showing "Paused", with music playing, until the window freed one
/// (up to 20 s). A plain clear never waits (it is a hang-up), so it needs
/// no reserve.
pub const PAUSE_RESERVE: usize = 1;
/// A resume with the profile still up leaves its progress bar behind by the
/// time the song stood still. Up to this much is left alone; past it one
/// frame puts the bar right ...
pub const BAR_TOLERANCE: Duration = Duration::from_millis(1500);
/// ... once play has been steady for this long, so toggling does not spend
/// frames on a cosmetic fix.
pub const BAR_SETTLE: Duration = Duration::from_millis(2000);
/// A track change this soon after the previous one is part of a skip burst.
pub const BURST_WINDOW: Duration = Duration::from_millis(3000);
/// A seek this soon after the previous one is a drag, not a click: the
/// destination is published once the position has been still for SEEK_SETTLE.
pub const SEEK_BURST: Duration = Duration::from_millis(2000);
pub const SEEK_SETTLE: Duration = Duration::from_millis(500);
/// A seek that lands on the text already on the profile sends nothing by
/// itself; this long after it one frame puts the progress bar right.
pub const SEEK_BAR: Duration = Duration::from_millis(1000);
pub const DEFAULT_INSTRUMENTAL: &str = "🎵 ─ ─ ─ ─ ─ ─ ─ ─ ─ 🎵";
/// The second button, unless the user has other plans for it.
pub const GET_LABEL: &str = "Get Statusify";
pub const REPO: &str = "https://github.com/KurepaBoss/Statusify";
/// Discord's limits for a button; past them it drops the whole status.
pub const BUTTON_LABEL: usize = 32;
pub const BUTTON_URL: usize = 512;
pub const PAUSED_TEXT: &str = "\u{23f8} Paused";

/// What the member list shows after "Listening to": the song (DETAILS) or
/// the Discord application's name (NAME).
pub const STATUS_DISPLAY_NAME: i64 = 0;
pub const STATUS_DISPLAY_DETAILS: i64 = 2;

/// The settings the loop follows, read live from statusify.cfg every tick.
#[derive(Clone, Debug)]
pub struct Settings {
    pub enabled: bool,
    pub show_paused: bool,
    pub status_shows_song: bool,
    pub link_track: bool,
    pub listen_button: bool,
    /// (label, address) of the button after it.
    pub second_button: Option<(String, String)>,
    /// Name every artist of a song, not only the first.
    pub all_artists: bool,
    pub lyric_font: Font,
    /// For the title, the artists and the album.
    pub song_font: Font,
    /// Shown instead of every album cover: a link, or the name of a picture
    /// uploaded to the Discord application. "" = the cover.
    pub custom_image: String,
    /// What follows "Listening to" (a template without the lyric); "" = the
    /// player's or the application's own name.
    pub heading: String,
    /// The small picture in the corner of the cover: a link, or "" for none.
    pub badge: String,
    /// A lyric too long for one line of the card goes on where the album is.
    pub wrap_lyrics: bool,
    /// The album name on the card's third line, when no lyric needs it.
    pub show_album: bool,
    /// Stars over swear words or slurs in the song, artist, album and lyric (`censor`).
    pub censor_swears: Hide,
    pub instrumental_text: String,
    pub offset_ms: i64,
    /// What the two text lines of the status say (see `render_template`).
    pub details_template: String,
    pub state_template: String,
}

/// The status as it has always been: the song on the first line, the lyric on the second.
pub const DEFAULT_DETAILS_TEMPLATE: &str = "{title} — {artist}";
pub const DEFAULT_STATE_TEMPLATE: &str = "{lyric}";

/// The words a status template can use.
pub struct TemplateVars<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub lyric: &'a str,
}

/// Fill a status template: `{title}`, `{artist}`, `{album}` and `{lyric}` are
/// replaced; anything else, an unknown `{word}` included, is kept as typed.
/// One pass, so a song called "{lyric}" is not expanded again.
pub fn render_template(template: &str, v: &TemplateVars) -> String {
    let mut out = String::with_capacity(template.len() + v.lyric.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let known = [("{title}", v.title), ("{artist}", v.artist), ("{album}", v.album), ("{lyric}", v.lyric)];
        match known.iter().find(|(name, _)| tail.starts_with(name)) {
            Some((name, value)) => {
                out.push_str(value);
                rest = &tail[name.len()..];
            }
            None => {
                out.push('{');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// What stands before and after the lyric on a line that holds nothing else
/// but a little decoration ("♪ {lyric}"). Such a line can go on to a second.
fn lyric_frame(template: &str) -> Option<(&str, &str)> {
    let (before, after) = template.trim().split_once("{lyric}")?;
    let plain = |s: &str| !s.contains('{');
    (plain(before) && plain(after) && before.chars().chain(after.chars()).count() <= 6).then_some((before, after))
}

/// How many characters of lyric fit on the lyric line once the rest of its
/// template is written out. The planner packs lines up to this, so a prefix
/// never pushes the end of a lyric off the line.
pub fn state_room(template: &str, title: &str, artist: &str, album: &str) -> usize {
    if !template.contains("{lyric}") {
        return MAX_STATE;
    }
    let fixed = render_template(template, &TemplateVars { title, artist, album, lyric: "" }).chars().count();
    // A template that leaves almost nothing is cut at the end instead.
    MAX_STATE.saturating_sub(fixed).max(32)
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            show_paused: false,
            status_shows_song: true,
            link_track: true,
            listen_button: true,
            second_button: Some((GET_LABEL.into(), REPO.into())),
            all_artists: true,
            lyric_font: Font::Normal,
            song_font: Font::Normal,
            custom_image: String::new(),
            heading: String::new(),
            badge: String::new(),
            wrap_lyrics: true,
            show_album: true,
            censor_swears: Hide::Nothing,
            instrumental_text: DEFAULT_INSTRUMENTAL.into(),
            offset_ms: 0,
            details_template: DEFAULT_DETAILS_TEMPLATE.into(),
            state_template: DEFAULT_STATE_TEMPLATE.into(),
        }
    }
}

impl Settings {
    pub fn from_engine(e: &Engine, snap: &Snapshot) -> Self {
        let mut s = Settings { enabled: e.core.rpc_enabled(), ..Default::default() };
        if let Some(c) = e.config() {
            s.show_paused = c.get_bool("preferences", "show_paused_rpc", false);
            s.status_shows_song = c.get_bool("preferences", "status_shows_song", true);
            s.link_track = c.get_bool("preferences", "link_track", true);
            s.listen_button = c.get_bool("preferences", "listen_button", true);
            s.all_artists = c.get_bool("preferences", "all_artists", true);
            s.second_button = match c.get_or("preferences", "second_button", "").trim() {
                "off" => None,
                "custom" => own_button(&c.get_or("preferences", "button_label", ""), &c.get_or("preferences", "button_url", "")),
                _ => s.second_button,
            };
            s.lyric_font = Font::named(&c.get_or("preferences", "status_font", ""));
            s.song_font = Font::named(&c.get_or("preferences", "status_song_font", ""));
            s.custom_image = c.get_or("preferences", "custom_image", "").trim().to_string();
            s.heading = match c.get_or("preferences", "status_name", "").trim() {
                "artist" => "{artist}".into(),
                "song" => "{title}".into(),
                "custom" => c.get_or("preferences", "status_name_text", "").trim().to_string(),
                _ => String::new(),
            };
            s.badge = match c.get_or("preferences", "status_badge", "").trim() {
                "custom" => c.get_or("preferences", "badge_image", "").trim().to_string(),
                name => badge_url(name).unwrap_or_default(),
            };
            s.wrap_lyrics = c.get_bool("preferences", "wrap_lyrics", true);
            s.show_album = c.get_bool("preferences", "show_album", true);
            s.censor_swears = Hide::read(&c);
            let t = c.get_or("preferences", "instrumental_text", "");
            if !t.is_empty() {
                s.instrumental_text = t;
            }
            let template = |key: &str, default: &str| Some(c.get_or("preferences", key, "")).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| default.into());
            s.details_template = template("status_details_template", DEFAULT_DETAILS_TEMPLATE);
            s.state_template = template("status_state_template", DEFAULT_STATE_TEMPLATE);
        }
        s.offset_ms = e.offset_ms_for(snap.track.as_ref().map_or("", |t| t.uri.as_str()));
        s
    }
}

impl Settings {
    /// The artists as the status names them.
    fn artist_of<'a>(&self, t: &'a crate::state::Track) -> &'a str {
        if self.all_artists && !t.artists.is_empty() { &t.artists } else { &t.artist }
    }
    /// What the planner may put into one update. In a font
    /// whose letters count twice only half as many fit on a line; a lyric that
    /// goes on to a second line has room for them all.
    fn lyric_limits(&self, title: &str, artist: &str, album: &str) -> Limits {
        let lim = Limits { calls: RATE_CALLS, window_ms: RATE_WINDOW.as_secs_f64() * 1000.0, even: true, miss: plan::DROPPED_COST, unseen: plan::UNSEEN_COST, ..Default::default() };
        let template = self.lyric_template();
        let room = state_room(template, title, artist, album);
        if self.two_lines() {
            let decoration = lyric_frame(&self.state_template).map_or(0, |(a, b)| a.chars().chain(b.chars()).count());
            // The halves are never quite alike.
            let max_state = if self.lyric_font.is_double() { room.min(MAX_STATE * 7 / 8) } else { room };
            return Limits { max_state, card: Some(self.lyric_font.card_line() - decoration), two_lines: true, ..lim };
        }
        // One line: what is behind its "…" is not read.
        let prefix = template.split_once("{lyric}").map_or(0, |(before, _)| {
            render_template(before, &TemplateVars { title, artist, album, lyric: "" }).trim_start().chars().count()
        });
        let card = Some(self.lyric_font.card_line().saturating_sub(prefix)).filter(|c| *c as i64 >= plan::READABLE);
        if self.lyric_font.is_double() {
            Limits { max_state: self.double_room(title, artist, album), font: self.lyric_font, card, ..lim }
        } else {
            Limits { max_state: room, card, ..lim }
        }
    }

    /// The template of the line the lyric is on; "Above the song" puts it on the first.
    fn lyric_template(&self) -> &str {
        let on_top = !self.state_template.contains("{lyric}") && self.details_template.contains("{lyric}");
        if on_top { &self.details_template } else { &self.state_template }
    }

    /// Does a long lyric go on where the album is?
    fn two_lines(&self) -> bool {
        self.wrap_lyrics && lyric_frame(&self.state_template).is_some()
    }

    /// What is left for the lyric on its line, in `font::units`.
    fn double_room(&self, title: &str, artist: &str, album: &str) -> usize {
        let [title, artist, album] = [title, artist, album].map(|t| self.song_font.apply(t));
        let fixed = render_template(self.lyric_template(), &TemplateVars { title: &title, artist: &artist, album: &album, lyric: "" });
        MAX_STATE.saturating_sub(units(&fixed)).max(64)
    }
}

/// The badges that come with Statusify (scripts/badges.py draws them) and
/// their files in public/badges. Discord loads them from the repository, from
/// the commit that added them, so they stay the same for a shared look.
pub const BADGES: &[(&str, &str)] = &[
    ("vinyl", "vinyl.gif"), ("equalizer", "equalizer.gif"), ("cassette", "cassette.png"), ("headphones", "headphones.png"), ("note", "note.png"),
    ("heart", "heart.png"), ("brokenheart", "brokenheart.png"), ("star", "star.png"), ("moon", "moon.png"), ("flame", "flame.png"),
];
const BADGE_BASE: &str = "https://raw.githubusercontent.com/KurepaBoss/Statusify/1a690b729f3a9496ebdbc2cea022eef57a6f8239/public/badges/";

pub fn badge_url(name: &str) -> Option<String> {
    BADGES.iter().find(|(n, _)| *n == name).map(|(_, file)| format!("{BADGE_BASE}{file}"))
}

/// The user's own button; None until it has both a text and a link.
fn own_button(label: &str, url: &str) -> Option<(String, String)> {
    let (label, url) = (cut_units(label.trim(), BUTTON_LABEL), url.trim());
    let link = url.starts_with("https://") || url.starts_with("http://");
    (!label.is_empty() && link && url.len() <= BUTTON_URL).then(|| (label, url.to_string()))
}

/// The places a song can be opened at. Only these: a player's own address
/// for a song can be a private server's, with the password in it.
fn place(url: &str) -> Option<&'static str> {
    let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    Some(match host {
        "open.spotify.com" => "Spotify",
        "music.youtube.com" => "YouTube Music",
        "www.youtube.com" | "youtube.com" | "youtu.be" => "YouTube",
        "soundcloud.com" | "www.soundcloud.com" => "SoundCloud",
        _ => return None,
    })
}

/// The song's page, from its uri or else from the link its player gave.
pub fn track_url(uri: &str, link: &str) -> Option<String> {
    if let Some(id) = uri.strip_prefix(crate::ytmusic::URI) {
        return Some(format!("https://music.youtube.com/watch?v={id}"));
    }
    if let Some(id) = uri.strip_prefix("spotify:track:") {
        return Some(format!("https://open.spotify.com/track/{id}"));
    }
    (link.len() <= 256 && place(link).is_some()).then(|| link.to_string())
}

/// The first `n` units of `s` (font::units), never half a character.
fn cut_units(s: &str, n: usize) -> String {
    let mut left = n;
    s.chars().take_while(|c| { let fits = c.len_utf16() <= left; left = left.saturating_sub(c.len_utf16()); fits }).collect()
}

/// A text for Discord: in the font if that fits its limit, else plain.
fn fit(styled: String, plain: &str) -> String {
    if units(&styled) <= MAX_STATE { styled } else { cut_units(plain, MAX_STATE) }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Discord shows each text field of the card on one line and ends it in "…"
/// at about this many characters.
pub const CARD_LINE: usize = 34;

/// A lyric in two halves, for the second and third line of the card; None
/// when it fits on one. Several sung lines are parted between two of them, a
/// single one at the space that leaves the halves most alike.
pub fn wrap_lyric(lines: &[&str], card_line: usize) -> Option<(String, String)> {
    let len = |s: &str| s.chars().count();
    let whole = join_lines(lines);
    if len(&whole) <= card_line {
        return None;
    }
    let halves: Vec<(String, String)> = if lines.len() > 1 {
        (1..lines.len()).map(|k| (join_lines(&lines[..k]), join_lines(&lines[k..]))).collect()
    } else {
        whole.match_indices(' ').map(|(i, _)| (whole[..i].trim().to_string(), whole[i..].trim().to_string())).collect()
    };
    // Discord rejects an activity with a text field shorter than 2 characters.
    halves.into_iter().filter(|(a, b)| len(a) >= 2 && len(b) >= 2).min_by_key(|(a, b)| len(a).max(len(b)))
}

/// Everything one SET_ACTIVITY activity is built from.
pub struct ActivityInput<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub art: &'a str,
    pub uri: &'a str,
    /// Its page on the web, if the uri does not say it.
    pub link: &'a str,
    pub lines: &'a [String],
    /// (position, duration) for the progress bar; None for none.
    pub timing: Option<(i64, i64)>,
}

/// The activity: type 2 (Listening) so it sits beside a game instead of
/// fighting it for the Playing slot.
pub fn activity(a: &ActivityInput, s: &Settings, now_ms: i64) -> Value {
    let hide = s.censor_swears;
    if hide != Hide::Nothing {
        // Before anything is built from them, so no field can miss out.
        let lines: Vec<String> = a.lines.iter().map(|l| censor(l, hide).into_owned()).collect();
        let (title, artist, album) = (censor(a.title, hide), censor(a.artist, hide), censor(a.album, hide));
        let clean = ActivityInput { title: &title, artist: &artist, album: &album, lines: &lines, ..*a };
        return activity(&clean, &Settings { censor_swears: Hide::Nothing, ..s.clone() }, now_ms);
    }
    // Too many artists for the line: the last ones are left out whole.
    let mut artist = a.artist;
    while units(a.title) + units(artist) + 3 > MAX_STATE {
        let Some((fewer, _)) = artist.rsplit_once(", ") else { break };
        artist = fewer;
    }
    let a = &ActivityInput { artist, ..*a };
    let label = cut_units(&format!("{} — {}", a.title, a.artist), MAX_STATE);
    let (lyric_font, song_font) = (s.lyric_font, s.song_font);
    let styled = [a.title, a.artist, a.album].map(|t| song_font.apply(t));
    // A template filled in, in the font if that fits.
    let fill = |template: &str, lyric: &str| {
        let in_font = TemplateVars { title: &styled[0], artist: &styled[1], album: &styled[2], lyric: &lyric_font.apply(lyric) };
        let plain = TemplateVars { title: a.title, artist: a.artist, album: a.album, lyric };
        fit(render_template(template, &in_font).trim().to_string(), render_template(template, &plain).trim())
    };
    let f: Vec<&str> = a.lines.iter().map(String::as_str).filter(|l| !l.is_empty()).collect();
    let mut lyric = if f.is_empty() { String::new() } else { join_lines(&f) };
    if lyric_font.is_double() && !s.two_lines() {
        // Too long for the font: cut behind the card's "…", not put in plain letters.
        let room = s.double_room(a.title, a.artist, a.album);
        if units(&lyric_font.apply(&lyric)) > room {
            while units(&lyric_font.apply(&lyric)) + 1 > room && lyric.pop().is_some() {}
            lyric.truncate(lyric.trim_end().len());
            lyric.push('…');
        }
    }
    // The first line. Discord rejects an activity with a text field shorter
    // than 2 characters, so a template that comes out empty (the lyric on the
    // first line, between lines) says the song instead.
    // So does one with only the decoration left, like a pair of quotes.
    let bare = lyric.is_empty() && s.details_template.contains("{lyric}");
    let details = Some(fill(&s.details_template, &lyric))
        .filter(|d| d.chars().count() >= 2 && !(bare && !d.chars().any(char::is_alphanumeric)))
        .unwrap_or_else(|| label.clone());
    // Hover text on the cover: the album. Discord rejects the whole activity
    // if a text field is shorter than 2 characters.
    let hover = [a.album.trim(), a.artist, label.as_str()]
        .into_iter()
        .find(|x| x.trim().chars().count() >= 2)
        .unwrap_or(&label)
        .to_string();
    let picture = [s.custom_image.as_str(), a.art].into_iter().find(|x| !x.is_empty()).unwrap_or("spotify");
    let mut act = json!({
        "type": 2,
        "details": details,
        "status_display_type": if s.status_shows_song { STATUS_DISPLAY_DETAILS } else { STATUS_DISPLAY_NAME },
        "assets": {"large_image": picture},
    });
    if !s.badge.is_empty() {
        act["assets"]["small_image"] = json!(s.badge);
    }
    if s.show_album {
        act["assets"]["large_text"] = json!(fit(song_font.apply(&hover), &hover));
    }
    let page = track_url(a.uri, a.link);
    if let (true, Some(url)) = (s.link_track, &page) {
        act["details_url"] = json!(url);
        act["assets"]["large_url"] = json!(url);
    }
    // Buttons ride in the same payload: free against the rate budget.
    let mut buttons = vec![];
    if let (true, Some(url)) = (s.listen_button, &page) {
        buttons.push(json!({"label": format!("Play on {}", place(url).unwrap_or("Spotify")), "url": url}));
    }
    if let Some((label, url)) = &s.second_button {
        buttons.push(json!({"label": label, "url": url}));
    }
    if !buttons.is_empty() {
        act["buttons"] = json!(buttons);
    }
    act["state"] = json!(if s.state_template == DEFAULT_STATE_TEMPLATE {
        if f.is_empty() { "— ".to_string() } else { fit(lyric_font.apply(&lyric), &lyric) }
    } else {
        let room = state_room(&s.state_template, a.title, a.artist, a.album);
        let shown = cut(&lyric, room);
        let line = fill(&s.state_template, &shown);
        // Only decoration left (a note, a pair of quotes around nothing): the usual dash.
        if line.chars().any(char::is_alphanumeric) && line.chars().count() >= 2 { line } else { "— ".to_string() }
    });
    if let (true, Some((before, after))) = (s.wrap_lyrics, lyric_frame(&s.state_template)) {
        let decoration = before.chars().chain(after.chars()).count();
        if let Some((one, two)) = wrap_lyric(&f, lyric_font.card_line() - decoration) {
            let halves = (format!("{before}{}", lyric_font.apply(&one)), format!("{}{after}", lyric_font.apply(&two)));
            let plain = (format!("{before}{one}"), format!("{two}{after}"));
            // Never one half in the font and one not.
            let (first, second) = if units(&halves.0).max(units(&halves.1)) <= MAX_STATE { halves } else { plain };
            act["state"] = json!(cut_units(&first, MAX_STATE));
            act["assets"]["large_text"] = json!(cut_units(&second, MAX_STATE));
            // Discord puts the cover's link on this line too, and a lyric is
            // not a link. The title still opens the song.
            if let Some(assets) = act["assets"].as_object_mut() {
                assets.remove("large_url");
            }
        }
    }
    // "Listening to ...": the Discord application's own name unless told.
    if a.uri.starts_with(crate::ytmusic::URI) {
        act["name"] = json!("YouTube Music");
    } else if page.as_deref().and_then(place) == Some("SoundCloud") {
        act["name"] = json!("SoundCloud");
    }
    let own = render_template(&s.heading, &TemplateVars { title: a.title, artist: a.artist, album: a.album, lyric: "" });
    let own = cut_units(own.trim(), MAX_STATE);
    if own.chars().count() >= 2 {
        act["name"] = json!(own);
    }
    // Milliseconds: whole seconds let the progress bar drift up to 1 s.
    if let Some((pos, dur)) = a.timing {
        if dur > 0 {
            let start = now_ms - pos;
            act["timestamps"] = json!({"start": start, "end": start + dur});
        }
    }
    act
}

/// The current track's activity carrying `lines`.
pub fn build_activity(snap: &Snapshot, lines: &[String], timed: bool, s: &Settings, now_ms: i64) -> Value {
    let t = snap.track.as_ref().expect("track");
    activity(
        &ActivityInput {
            title: &t.title,
            artist: s.artist_of(t),
            album: &t.album,
            art: &t.album_art,
            uri: &t.uri,
            link: &t.link,
            lines,
            timing: timed.then(|| (snap.estimated_position(now_ms), snap.duration_ms)),
        },
        s,
        now_ms,
    )
}

/// The "Test presence" activity, to verify Discord without a song.
pub fn test_activity(s: &Settings, now_ms: i64) -> Value {
    activity(
        &ActivityInput {
            title: "Statusify test",
            artist: "If you can see this, RPC works",
            album: "",
            art: "",
            uri: "",
            link: "",
            lines: &["✓ Test presence".to_string()],
            timing: None,
        },
        s,
        now_ms,
    )
}

/// What a tick asks the outside world to do.
#[derive(Debug, PartialEq)]
pub enum Effect {
    /// SET_ACTIVITY: Some(activity), or None to clear.
    Send(Option<Value>),
    /// What Discord now shows, for the UI ("" = nothing / title only).
    Line(String),
    /// The song moved past a line whose words never reached Discord.
    Dropped,
    /// The sung line waits for the rate limit this many seconds.
    RateLimited(f64),
    Log(String),
}

type UnitKey = Option<(Kind, i64)>;

/// Why the first frame of a track (or of a resume) waits.
#[derive(Clone, Copy, Debug)]
enum Settle {
    /// A new track: KNOWN_SETTLE once its lyrics are known, else CALIBRATION.
    Track,
    /// A new track soon after another one: skipping, so CALIBRATION.
    Burst,
    /// The paused track plays on: RESUME_SETTLE once its lyrics are known,
    /// else CALIBRATION like any first frame.
    Resume,
}

impl Settle {
    fn wait(self, lyrics_known: bool) -> Duration {
        match self {
            Settle::Track if lyrics_known => KNOWN_SETTLE,
            Settle::Resume if lyrics_known => RESUME_SETTLE,
            Settle::Track | Settle::Burst | Settle::Resume => CALIBRATION,
        }
    }
}

/// A clear (or the paused indicator) that is due but waits for a free slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owed {
    /// Playback paused and stayed paused for PAUSE_HOLD.
    Pause,
    /// The RPC switch went off.
    Off,
    /// A blacklisted track began.
    Blacklist,
}

/// One change of the presence in the ledger.
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// When Discord answered it; until then, when it was sent.
    at: Instant,
    /// A hang-up (a clear, a dropped connection), not a frame.
    clear: bool,
    answered: bool,
}

pub struct Presence {
    fresh: bool,
    /// Our presence changes of the last RATE_WINDOW: every SET_ACTIVITY, the
    /// paused indicator included, and every hang-up that took a presence down.
    /// Survives a Discord reconnect.
    rl: VecDeque<Slot>,
    /// plan::FULL_WEIGHT. A field only so that a test can show what it is for
    /// by taking it away.
    full: f64,
    last_uri: Option<String>,
    was_playing: bool,
    /// When the current track (or resume) began, and why it waits.
    settle: Option<(Instant, Settle)>,
    /// When the last new track began (not a resume): burst detection.
    last_change: Option<Instant>,
    /// The track that was playing when playback paused.
    resume_uri: Option<String>,
    /// Playback paused at this instant (and at this song position) and the
    /// profile has not been touched yet: a pause is only acted on once it
    /// has lasted PAUSE_HOLD.
    pause_since: Option<(Instant, f64)>,
    /// A clear (or the paused indicator) that is due and waits for a slot.
    owed: Option<Owed>,
    /// Slots a pause leaves free (PAUSE_RESERVE). A field only so that a test
    /// can show what the reserve is for by taking it away.
    pause_reserve: usize,
    /// While the profile stayed up through short pauses: how long the song
    /// stood still since the last frame, i.e. how far the progress bar on
    /// Discord is ahead of the song. (A song that kept playing, as when only
    /// the bridge connection blinked, did not stand still.)
    bar_behind: Duration,
    /// Put the bar right at this instant if it is still behind then.
    bar_fix_at: Option<Instant>,
    last_jump: Option<Instant>,
    /// Put the progress bar right at this instant: a seek moved the song and
    /// no frame has gone out since.
    seek_fix_at: Option<Instant>,
    /// The song position the progress bar on Discord was drawn from, and when.
    bar_at: Option<(f64, Instant)>,
    /// Nothing is published before this: a seek burst is still going on.
    hold_until: Option<Instant>,
    rpc_was_enabled: bool,
    /// What Discord shows for this track as texts (plan::TITLE / plan::GAP
    /// stand for the title-only presence and the instrumental marker). Not
    /// the last text *published*: a hook coming back after the marker
    /// replaced it must not be skipped as a duplicate.
    shown: Vec<String>,
    upcoming: Option<Vec<Publish>>,
    plan_src: Option<(Arc<Lyrics>, i64)>,
    plan_anchor: (f64, Instant),
    units: Vec<Unit>,
    cur_key: UnitKey,
    cur_line: Option<String>,
    cur_seen: bool,
    rl_noted: Option<(Option<String>, UnitKey)>,
    /// Does Discord hold a presence from us? Clearing nothing would hang up
    /// the connection for nothing.
    have_presence: bool,
}

impl Presence {
    pub fn new(enabled: bool, now: Instant) -> Self {
        Presence {
            fresh: true,
            rl: VecDeque::new(),
            full: plan::FULL_WEIGHT,
            last_uri: None,
            was_playing: false,
            settle: None,
            last_change: None,
            resume_uri: None,
            pause_since: None,
            owed: None,
            pause_reserve: PAUSE_RESERVE,
            bar_behind: Duration::ZERO,
            bar_fix_at: None,
            last_jump: None,
            seek_fix_at: None,
            bar_at: None,
            hold_until: None,
            rpc_was_enabled: enabled,
            shown: vec![],
            upcoming: None,
            plan_src: None,
            plan_anchor: (0.0, now),
            units: vec![],
            cur_key: None,
            cur_line: None,
            cur_seen: false,
            rl_noted: None,
            have_presence: false,
        }
    }

    /// Discord went away. What it showed went with the connection, so start
    /// over like a fresh loop once it is back; the ledger does not: Discord
    /// counts what was sent, not on which connection, and a Discord that
    /// hangs up right after READY would otherwise hand out 5 fresh frames
    /// per cycle.
    fn restart(&mut self, enabled: bool, now: Instant) {
        if self.have_presence {
            self.cleared(now);
        }
        let (rl, full) = (std::mem::take(&mut self.rl), self.full);
        *self = Presence::new(enabled, now);
        self.rl = rl;
        self.full = full;
    }

    /// Forget what was published so the next tick starts clean.
    fn reset_track_state(&mut self) {
        self.last_uri = None;
        self.was_playing = false;
        self.settle = None;
        self.last_jump = None;
        self.seek_fix_at = None;
        self.hold_until = None;
        self.pause_since = None;
        self.bar_behind = Duration::ZERO;
        self.bar_fix_at = None;
        self.shown.clear();
        self.upcoming = None;
        self.cur_key = None;
    }

    /// Nothing is sent before this: the settle after a track change or a
    /// resume, or the hold during a burst of seeks.
    fn gate_until(&self, lyrics_known: bool) -> Option<Instant> {
        let settle = self.settle.map(|(since, kind)| since + kind.wait(lyrics_known));
        match (settle, self.hold_until) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }

    fn prune(&mut self, now: Instant) {
        while self.rl.front().is_some_and(|s| now.saturating_duration_since(s.at) >= RATE_WINDOW) {
            self.rl.pop_front();
        }
    }

    /// Slots left in the window.
    fn free_slots(&mut self, now: Instant) -> usize {
        self.prune(now);
        RATE_CALLS.saturating_sub(self.rl.len())
    }

    fn note(&mut self, now: Instant, clear: bool) {
        self.rl.push_back(Slot { at: now, clear, answered: clear });
    }

    /// The presence went down with its connection: Discord counts that.
    fn cleared(&mut self, now: Instant) {
        self.note(now, true);
        self.have_presence = false;
    }

    /// Discord answered the last frame at `at`. It can take seconds (a new
    /// cover), and only then does Discord count the change; a hang-up queued
    /// behind the frame waited for the same answer.
    pub fn answered(&mut self, at: Instant) {
        let Some(i) = self.rl.iter().position(|s| !s.answered) else { return };
        let mut moved = Duration::ZERO;
        for s in self.rl.range_mut(i..) {
            s.answered = true;
            moved = moved.max(at.saturating_duration_since(s.at));
            s.at = s.at.max(at);
        }
        if moved > Duration::from_millis(100) {
            self.upcoming = None; // planned with slots that free later now
        }
    }

    fn avail(&mut self, now: Instant) -> bool {
        self.free_slots(now) > 0
    }

    /// Is there a slot for a frame sent outside the loop (the test presence)?
    pub fn has_slot(&mut self, now: Instant) -> bool {
        self.avail(now)
    }

    /// A presence frame went out.
    fn sent(&mut self, now: Instant) {
        self.note(now, false);
        self.have_presence = true;
        self.owed = None;
        self.seek_fix_at = None;
        self.bar_at = None;
        self.bar_behind = Duration::ZERO;
        self.bar_fix_at = None;
    }

    /// Account for a frame sent outside the plan (the test presence) and
    /// re-plan from an unknown screen.
    pub fn record_external(&mut self, now: Instant) {
        self.sent(now);
        self.shown.clear();
        self.upcoming = None;
    }

    /// Send what is owed: a clear at once (it is a hang-up, not a frame, see
    /// discord::Update), the paused indicator as soon as the ledger has a
    /// slot for it and PAUSE_RESERVE more.
    fn settle_owed(&mut self, snap: &Snapshot, now: Instant, now_ms: i64, s: &Settings, out: &mut Vec<Effect>) {
        let Some(why) = self.owed else { return };
        let indicator = why == Owed::Pause && s.show_paused && snap.track.as_ref().is_some_and(|t| !t.blacklisted);
        if !indicator {
            // A clear goes out at once: the connection hangs up instead of
            // sending a frame (discord::Update), so it never waits. It does
            // take a slot.
            self.owed = None;
            if self.have_presence {
                out.push(Effect::Send(None));
                self.cleared(now);
                out.push(Effect::Log("RPC cleared".into()));
            }
            if why == Owed::Pause {
                out.push(Effect::Line(String::new()));
            }
            return;
        }
        // The paused indicator is a real frame: it waits for a slot and
        // leaves PAUSE_RESERVE free for the resume.
        if self.free_slots(now) <= self.pause_reserve {
            return;
        }
        self.owed = None;
        self.note(now, false);
        out.push(Effect::Send(Some(build_activity(snap, &[PAUSED_TEXT.to_string()], false, s, now_ms))));
        self.have_presence = true;
        out.push(Effect::Log("RPC paused indicator".into()));
        out.push(Effect::Line(String::new()));
    }

    /// The same track plays on after a pause shorter than PAUSE_HOLD. The
    /// profile was not touched, so there is nothing to put back; only its
    /// progress bar ran on while the song stood still (`moved`: how far the
    /// song got meanwhile).
    fn resumed_quickly(&mut self, away: Duration, moved: Duration, now: Instant) {
        if self.have_presence {
            self.bar_behind += away.saturating_sub(moved);
            // Past the tolerance one frame puts the bar right, once play has
            // been steady for BAR_SETTLE (a toggling thumb postpones it).
            self.bar_fix_at = (self.bar_behind > BAR_TOLERANCE).then_some(now + BAR_SETTLE);
        } else {
            // Nothing is up yet: the first frame still waits, counted from
            // the resume.
            self.settle = Some((now, Settle::Resume));
            self.upcoming = None;
        }
    }

    fn unit_at(&self, pos: f64) -> Option<&Unit> {
        let i = self.units.partition_point(|u| (u.start as f64) <= pos);
        let u = self.units.get(i.checked_sub(1)?)?;
        (pos < u.end as f64).then_some(u)
    }

    fn cur_in_shown(&self) -> bool {
        self.cur_line.as_ref().is_some_and(|l| self.shown.contains(l))
    }

    /// Nothing to do until something changes: no Discord, or not playing (or
    /// switched off) with no pause to act on and no clear owed.
    pub fn idle(&self, snap: &Snapshot, s: &Settings) -> bool {
        snap.discord_user.is_none() || ((!snap.is_playing || !s.enabled) && self.pause_since.is_none() && self.owed.is_none())
    }

    pub fn tick(&mut self, snap: &Snapshot, now: Instant, now_ms: i64, s: &Settings) -> Vec<Effect> {
        let mut out = Vec::new();
        if snap.discord_user.is_none() {
            // Not connected: start over like a fresh loop once it reconnects.
            if !self.fresh {
                self.restart(s.enabled, now);
            }
            return out;
        }
        self.fresh = false;
        if !s.enabled {
            if self.rpc_was_enabled {
                self.rpc_was_enabled = false;
                self.reset_track_state();
                self.resume_uri = None;
                self.owed = Some(Owed::Off);
                out.push(Effect::Line(String::new()));
                out.push(Effect::Log("RPC disabled".into()));
            }
            self.settle_owed(snap, now, now_ms, s, &mut out);
            return out;
        }
        if !self.rpc_was_enabled {
            // Re-enabled: republish the current track from scratch. Playing,
            // the next frame replaces whatever is still up; paused, none is
            // coming, so a clear that is still owed stays owed.
            self.reset_track_state();
            self.rpc_was_enabled = true;
            if snap.is_playing {
                self.owed = None;
            }
            out.push(Effect::Log("RPC enabled".into()));
        }
        if !snap.is_playing {
            if self.was_playing {
                // The pause. Nothing is sent yet: a quick pause and resume
                // (a mis-press, a Bluetooth hiccup, a bridge blip) must not
                // cost the hang-up and the republished frame a clear would.
                self.was_playing = false;
                self.resume_uri = self.last_uri.clone();
                self.pause_since = Some((now, (snap.estimated_position(now_ms) - s.offset_ms) as f64));
            }
            if self.pause_since.is_some_and(|(t, _)| now.saturating_duration_since(t) >= PAUSE_HOLD) {
                self.pause_since = None;
                self.reset_track_state();
                self.owed = Some(Owed::Pause);
            }
            self.settle_owed(snap, now, now_ms, s, &mut out);
            return out;
        }
        self.was_playing = true;
        let Some(track) = snap.track.as_ref().filter(|t| !t.title.is_empty()) else { return out };
        // A pause, if there was one, is over; so is its claim on resume_uri.
        let paused = self.pause_since.take();
        let away = paused.map(|(t, _)| now.saturating_duration_since(t));
        let resume_uri = self.resume_uri.take();
        match away {
            // PAUSE_HOLD passed without a tick (the loop was suspended): as
            // if it had been acted on.
            Some(d) if d >= PAUSE_HOLD => self.reset_track_state(),
            Some(d) if self.last_uri.as_deref() == Some(track.uri.as_str()) => {
                let at_pause = paused.map_or(0.0, |(_, p)| p);
                let moved = ((snap.estimated_position(now_ms) - s.offset_ms) as f64 - at_pause).max(0.0);
                self.resumed_quickly(d, Duration::from_millis(moved as u64), now);
            }
            _ => {}
        }
        // Blacklist: clear what we published for this track, then stay silent.
        if track.blacklisted {
            if self.last_uri.as_deref() != Some(track.uri.as_str()) {
                self.last_uri = Some(track.uri.clone());
                self.shown.clear();
                self.upcoming = None;
                self.owed = Some(Owed::Blacklist);
                out.push(Effect::Line("— blacklisted —".into()));
            }
            self.settle_owed(snap, now, now_ms, s, &mut out);
            return out;
        }
        // What was owed (a clear) is moot: the frame this track sends
        // replaces whatever is up.
        self.owed = None;
        if self.last_uri.as_deref() != Some(track.uri.as_str()) {
            let resumed = resume_uri.is_some_and(|u| u == track.uri);
            self.last_uri = Some(track.uri.clone());
            self.shown.clear();
            self.upcoming = None;
            self.cur_key = None;
            self.last_jump = None;
        self.seek_fix_at = None;
            self.hold_until = None;
            self.bar_behind = Duration::ZERO;
            self.bar_fix_at = None;
            let kind = if resumed {
                Settle::Resume
            } else {
                let burst = self.last_change.is_some_and(|t| now.saturating_duration_since(t) < BURST_WINDOW);
                self.last_change = Some(now);
                if burst { Settle::Burst } else { Settle::Track }
            };
            self.settle = Some((now, kind));
        }
        let known = !snap.lyrics.is_none();
        if self.bar_fix_at.is_some_and(|t| now >= t) {
            // The pauses left the bar behind: say where the song is now (the
            // planner sends one frame for the sung line, when a slot allows).
            self.bar_fix_at = None;
            self.shown.clear();
            self.upcoming = None;
        }

        if self.seek_fix_at.is_some_and(|t| now >= t) {
            self.seek_fix_at = None;
            self.shown.clear();
            self.upcoming = None;
        }
        let pos = (snap.estimated_position(now_ms) - s.offset_ms) as f64;
        let since_anchor = now.saturating_duration_since(self.plan_anchor.1).as_secs_f64() * 1000.0;
        let jumped = self.plan_src.is_some() && (pos - self.plan_anchor.0 - since_anchor).abs() > PLAN_DRIFT_MS;
        if jumped {
            self.cur_key = None; // a seek: lines jumped over were not dropped
            let drag = self.last_jump.is_some_and(|t| now.saturating_duration_since(t) < SEEK_BURST);
            self.last_jump = Some(now);
            // Short pauses move the bar too; those are bar_fix_at's to repair.
            let paused = self.bar_behind.as_secs_f64() * 1000.0;
            let off = self.bar_at.map_or(0.0, |(p, t)| pos - p - now.saturating_duration_since(t).as_secs_f64() * 1000.0 + paused);
            self.seek_fix_at = (off.abs() > PLAN_DRIFT_MS).then_some(now + SEEK_BAR);
            if drag {
                self.hold_until = Some(now + SEEK_SETTLE);
            }
        }
        let src_changed = self
            .plan_src
            .as_ref()
            .is_none_or(|(l, d)| *d != snap.duration_ms || !(Arc::ptr_eq(l, &snap.lyrics) || *l == snap.lyrics));
        if self.upcoming.is_none() || jumped || src_changed || pos >= self.plan_anchor.0 + plan::PLAN_HORIZON_MS / 2.0 {
            // Re-plan: after every send, when the lyrics change, after a
            // seek, and before the horizon runs out.
            self.prune(now);
            if src_changed {
                let gaps = if snap.lyrics.mode == "synced" { instrumental_gaps(&snap.lyrics.synced, snap.duration_ms) } else { vec![] };
                self.units = plan::build_units(&snap.lyrics, snap.duration_ms, &gaps);
                self.plan_src = Some((snap.lyrics.clone(), snap.duration_ms));
            }
            let hist: Vec<f64> = self.rl.iter().map(|x| pos - now.saturating_duration_since(x.at).as_secs_f64() * 1000.0).collect();
            let wait = self.gate_until(known).map_or(0.0, |c| c.saturating_duration_since(now).as_secs_f64() * 1000.0);
            let lim = Limits { full: self.full, ..s.lyric_limits(&track.title, s.artist_of(track), &track.album) };
            self.upcoming = Some(plan::plan(&self.units, pos, &hist, &self.shown, pos + wait, lim));
            self.plan_anchor = (pos, now);
        }

        // Count a line as dropped when the song moves past it unseen.
        let u = self.unit_at(pos).cloned();
        let key: UnitKey = u.as_ref().map(|u| (u.kind, u.start));
        if key != self.cur_key {
            if self.cur_key.is_some() && !self.cur_seen {
                if let Some(l) = &self.cur_line {
                    out.push(Effect::Dropped);
                    out.push(Effect::Log(format!("Dropped  ·  {}", cut(l, 40))));
                }
            }
            self.cur_key = key;
            self.cur_seen = false;
            self.cur_line = u.as_ref().filter(|u| u.kind == Kind::Line).map(|u| u.text.clone());
        }
        if self.cur_in_shown() {
            self.cur_seen = true;
        }

        let Some(ev) = self.upcoming.as_ref().and_then(|v| v.first()).cloned() else { return out };
        if pos >= ev.end as f64 {
            self.upcoming = None; // overtaken (a stall, a late tick): re-plan
            return out;
        }
        if pos < ev.t {
            // The sung line is not on Discord and the budget says wait.
            let calibrated = self.gate_until(known).is_none_or(|c| now >= c);
            let noted = Some((self.last_uri.clone(), key));
            if self.cur_line.is_some() && !self.cur_seen && calibrated && self.rl_noted != noted {
                self.rl_noted = noted;
                let w = (ev.t - pos) / 1000.0;
                out.push(Effect::Log(format!("Rate limited  ·  {w:.1}s")));
                out.push(Effect::RateLimited(w));
            }
            return out;
        }
        if !self.avail(now) {
            return out; // a hair early by the ledger's clock
        }
        match ev.kind {
            Kind::Line => {
                out.push(Effect::Send(Some(build_activity(snap, &ev.lines, true, s, now_ms))));
                let refs: Vec<&str> = ev.lines.iter().map(String::as_str).collect();
                let display = join_lines(&refs);
                out.push(Effect::Log(format!("RPC ({}L)  ·  {}", ev.lines.len(), cut(&display, 55))));
                out.push(Effect::Line(display));
            }
            Kind::Gap => {
                out.push(Effect::Send(Some(build_activity(snap, &[s.instrumental_text.clone()], true, s, now_ms))));
                out.push(Effect::Log(format!("RPC instrumental  (gap {:.1}s)", (ev.end - ev.start) as f64 / 1000.0)));
                out.push(Effect::Line(s.instrumental_text.clone()));
            }
            _ => {
                out.push(Effect::Send(Some(build_activity(snap, &[], true, s, now_ms))));
                out.push(Effect::Log(format!("RPC title-only  ·  {} — {}", track.artist, track.title)));
                out.push(Effect::Line(String::new()));
            }
        }
        self.sent(now);
        self.bar_at = Some((pos, now));
        self.shown = plan::shown_for(&ev);
        if self.cur_in_shown() {
            self.cur_seen = true;
        }
        self.upcoming = None; // re-plan from what is on screen now
        out
    }
}

/// The settings, read again only when they or the track change.
#[derive(Default)]
pub struct SettingsCache(Option<(Option<u64>, String, Settings)>);

impl SettingsCache {
    pub fn get(&mut self, e: &Engine, snap: &Snapshot) -> &Settings {
        let rev = e.config().map(|c| c.revision()); // before the values
        let uri = snap.track.as_ref().map_or("", |t| t.uri.as_str());
        if !self.0.as_ref().is_some_and(|(r, u, _)| *r == rev && u == uri) {
            self.0 = Some((rev, uri.to_string(), Settings::from_engine(e, snap)));
        }
        let s = &mut self.0.as_mut().unwrap().2;
        s.enabled = e.core.rpc_enabled(); // not in the file
        s
    }
}

/// How often the loop looks when nothing is playing. It is woken at once when
/// something changes; this is for what has no wake-up (the RPC switch, the
/// test button).
const IDLE_TICK: Duration = Duration::from_millis(250);

/// Drive the presence against the engine forever, sending to Discord.
pub async fn run_loop(engine: Arc<Engine>, tx: mpsc::UnboundedSender<crate::discord::Update>) {
    engine.core.with(|c| c.presence_running = true);
    let mut p = Presence::new(engine.core.rpc_enabled(), Instant::now());
    let mut test_waiting = false;
    let mut settings = SettingsCache::default();
    let mut idle = false;
    loop {
        if idle {
            tokio::select! {
                _ = tokio::time::sleep(IDLE_TICK) => {}
                _ = engine.wake.notified() => {}
            }
        } else {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let snap = engine.snapshot();
        let now = Instant::now();
        let now_ms = crate::state::now_ms();
        let s = settings.get(&engine, &snap);
        if let Some(at) = crate::discord::LINK.take_answer() {
            p.answered(at);
        }
        if engine.core.with(|c| std::mem::take(&mut c.test_request)) {
            if snap.discord_user.is_some() {
                if p.has_slot(now) {
                    let _ = tx.send(Some(test_activity(s, now_ms)));
                    p.record_external(now);
                    test_waiting = false;
                    crate::log("Test presence sent — check your Discord profile");
                } else {
                    // Discord would drop it: send it as soon as a slot frees.
                    engine.core.with(|c| c.test_request = true);
                    if !test_waiting {
                        test_waiting = true;
                        crate::log("Test presence waits for a free slot (Discord allows 5 updates per 20 s)");
                    }
                }
            } else {
                crate::log("Test presence: not connected to Discord");
            }
        }
        for e in p.tick(&snap, now, now_ms, s) {
            match e {
                Effect::Send(u) => {
                    let _ = tx.send(u);
                }
                Effect::Line(l) => engine.core.with(|c| c.discord_line = l),
                Effect::Dropped => engine.core.with(|c| c.dropped_lines += 1),
                Effect::RateLimited(w) => engine.core.with(|c| c.rate_limited = Some((w, now_ms))),
                Effect::Log(m) => crate::log(&m),
            }
        }
        idle = p.idle(&snap, s);
    }
}

#[cfg(test)]
#[path = "core_presence_tests.rs"]
mod tests;
