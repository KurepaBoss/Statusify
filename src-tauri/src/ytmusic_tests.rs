use super::*;
use std::sync::atomic::AtomicBool;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn song(id: &str) -> Value {
    json!({"title": "Take My Breath", "artist": "The Weeknd", "songDuration": 225, "videoId": id, "isPaused": false,
           "mediaType": "AUDIO", "imageSrc": "https://x/y.jpg", "album": null})
}
fn changed(id: &str) -> Value {
    json!({"type": "VIDEO_CHANGED", "song": song(id), "position": 0})
}
fn pos(p: f64) -> Value {
    json!({"type": "POSITION_CHANGED", "position": p})
}
fn kinds(v: &[Value]) -> Vec<&str> {
    v.iter().map(|m| m["type"].as_str().unwrap()).collect()
}

/// (sent at, reported, real) as recorded from Pear Desktop 3.12.1.
const RECORDED: [(u64, f64, f64); 6] = [(940, 1.0, 1390.0), (1940, 2.0, 2390.0), (3190, 3.0, 3640.0), (4190, 4.0, 4640.0), (4940, 5.0, 5390.0), (5940, 6.0, 6390.0)];

#[test]
fn whole_second_reports_stay_within_a_third_of_a_second_of_the_real_position() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    t.on_message(&changed("a"), t0);
    for (at, reported, real) in RECORDED {
        t.on_message(&pos(reported), t0 + ms(at));
        let err = t.position(t0 + ms(at)) - real;
        assert!(err.abs() <= 330.0, "{reported}: off by {err}");
    }
    // Between reports the clock runs on.
    assert!((t.position(t0 + ms(6440)) - 6890.0).abs() <= 330.0);
}

#[test]
fn a_song_is_passed_on_when_it_moves_and_its_second_announcement_is_ignored() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    assert!(t.on_message(&changed("a"), t0).is_empty(), "could still be an ad");
    assert!(t.on_message(&pos(0.0), t0 + ms(100)).is_empty());
    let out = t.on_message(&pos(1.0), t0 + ms(900));
    assert_eq!(kinds(&out), ["player_state", "track_change", "position", "lyrics"]);
    assert_eq!(out[1]["track_uri"], "ytmusic:track:a");
    assert_eq!(out[2]["is_playing"], true);
    let before = t.position(t0 + ms(1400));
    assert!(t.on_message(&changed("a"), t0 + ms(1400)).is_empty());
    assert_eq!(t.position(t0 + ms(1400)), before);
}

#[test]
fn a_seek_is_exact_and_the_rounded_reports_after_it_do_not_spoil_it() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    t.on_message(&changed("a"), t0);
    t.on_message(&pos(11.0), t0 + ms(100));
    t.on_message(&pos(60.4), t0 + ms(200));
    assert_eq!(t.position(t0 + ms(200)), 60400.0);
    t.on_message(&json!({"type": "PLAYER_STATE_CHANGED", "isPlaying": true, "position": 60}), t0 + ms(200));
    assert_eq!(t.position(t0 + ms(200)), 60400.0);
    t.on_message(&pos(60.0), t0 + ms(570));
    assert!((t.position(t0 + ms(570)) - 60770.0).abs() < 1.0);
}

#[test]
fn pause_freezes_and_play_resumes_where_it_was() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    t.on_message(&changed("a"), t0);
    t.on_message(&pos(6.0), t0 + ms(100));
    let state = |p: bool| json!({"type": "PLAYER_STATE_CHANGED", "isPlaying": p, "position": 6});
    let out = t.on_message(&state(false), t0 + ms(300));
    assert_eq!(out[0]["is_playing"], false);
    let at = t.position(t0 + ms(300));
    assert_eq!(t.position(t0 + ms(9000)), at);
    assert!(t.tick(t0 + ms(9000)).is_empty());
    t.on_message(&state(true), t0 + ms(9000));
    assert_eq!(t.position(t0 + ms(9000)), at);
    assert!((t.position(t0 + ms(9200)) - at - 200.0).abs() < 1.0);
}

#[test]
fn an_ad_or_a_stall_counts_as_paused_until_the_song_moves_again() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    t.on_message(&changed("a"), t0);
    t.on_message(&pos(5.0), t0 + ms(100));
    assert!(t.tick(t0 + ms(2900)).is_empty());
    let out = t.tick(t0 + ms(3200));
    assert_eq!(out[0]["is_playing"], false);
    assert!(out[0]["position_ms"].as_i64().unwrap() < 6000, "stays where it was last seen");
    let out = t.on_message(&pos(6.0), t0 + ms(20000));
    assert_eq!(out[0]["is_playing"], true);
}

#[test]
fn a_new_song_during_an_ad_takes_the_old_one_down() {
    let t0 = Instant::now();
    let mut t = Translator::new(t0);
    t.on_message(&changed("a"), t0);
    t.on_message(&pos(5.0), t0);
    assert_eq!(kinds(&t.on_message(&changed("b"), t0 + ms(500))), ["paused"]);
    assert_eq!(kinds(&t.state(t0 + ms(600))), ["player_state"], "b has not started");
}

#[test]
fn upload_titles_are_split_and_clean_ones_left_alone() {
    let f = |t: &str, a: &str, k: &str| split_title(t, a, k);
    assert_eq!(f("ABBA - Waterloo", "someone99", "USER_GENERATED_CONTENT"), ("Waterloo".into(), "ABBA".into()));
    assert_eq!(f("Mr.Kitty - After Dark", "mr.kitty", "AUDIO"), ("After Dark".into(), "mr.kitty".into()));
    assert_eq!(f("Sweater - Live", "X", "AUDIO"), ("Sweater - Live".into(), "X".into()));
}

fn quiet() -> Arc<Engine> {
    let mut e = Engine::new(None, |_| {});
    Arc::get_mut(&mut e).unwrap().lrclib_enabled = AtomicBool::new(false);
    e
}
fn track(uri: &str) -> Value {
    json!({"type": "track_change", "track_uri": uri, "artist": "A", "title": uri, "duration_ms": 100000})
}
fn at(playing: bool) -> Value {
    json!({"type": "position", "position_ms": 1000, "duration_ms": 100000, "is_playing": playing})
}

#[tokio::test]
async fn the_player_that_started_last_is_followed_and_gets_the_commands() {
    let (e, out) = (quiet(), Outbox::default());
    let (stx, mut srx) = mpsc::unbounded_channel();
    let (ytx, mut yrx) = mpsc::unbounded_channel();
    let (sp, _) = Lease::take(&out, &e, 1, stx, Source::Spotify);
    sp.feed(&track("spotify"));
    sp.feed(&at(true));
    let (yt, _) = Lease::take(&out, &e, SLOT_ID, ytx, Source::YtMusic);
    let title = || e.snapshot().track.unwrap().title;

    // Connected and paused: Spotify stays.
    yt.feed(&track("yt"));
    yt.feed(&at(false));
    assert_eq!((title().as_str(), out.source()), ("spotify", Some(Source::Spotify)));

    // It starts: asked for its state, which then gets through.
    yt.feed(&at(true));
    assert_eq!(yrx.try_recv().unwrap()["type"], "request_state");
    yt.feed(&track("yt"));
    assert_eq!(title(), "yt");
    // Spotify plays on without taking over again.
    sp.feed(&at(true));
    sp.feed(&track("spotify 2"));
    assert_eq!(title(), "yt");
    out.send(json!({"type": "player", "action": "next"}));
    assert_eq!(yrx.try_recv().unwrap()["action"], "next");
    assert!(srx.try_recv().is_err());

    // YouTube Music pauses while Spotify plays: back to Spotify.
    yt.feed(&at(false));
    assert_eq!(srx.try_recv().unwrap()["type"], "request_state");
    sp.feed(&track("spotify 2"));
    assert_eq!(title(), "spotify 2");

    // Closing one player is not a disconnect while the other is there.
    drop(yt);
    assert!(e.snapshot().bridge_connected);
    drop(sp);
    assert!(!e.snapshot().bridge_connected);
}

/// What the app sends in Estonian, through the engine, to the real LRCLIB:
/// cargo test --lib live_translated -- --ignored
#[tokio::test]
#[ignore]
async fn live_translated_artists_get_their_lyrics() {
    for (artist, title, secs) in [("Lady Gaga ja Bruno Mars", "Die With A Smile", 252), ("Timbaland", "Apologize (osaleb OneRepublic)", 185)] {
        let e = Engine::new(None, |_| {});
        let now = Instant::now();
        let mut t = Translator::new(now);
        let song = json!({"type": "VIDEO_CHANGED", "isPlaying": true, "song": {"videoId": "x1", "title": title, "artist": artist, "songDuration": secs}});
        for m in t.on_message(&song, now).into_iter().chain(t.on_message(&json!({"type": "POSITION_CHANGED", "position": 60}), now)) {
            e.handle(&m);
        }
        for _ in 0..200 {
            if !e.snapshot().lyrics.is_none() {
                break;
            }
            tokio::time::sleep(ms(100)).await;
        }
        assert_eq!(e.snapshot().lyrics.mode, "synced", "{artist}: {title}");
    }
}

/// Against a real Pear Desktop with a song playing:
/// cargo test --lib live_pear -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn live_pear_desktop() {
    let dir = std::env::temp_dir().join(format!("statusify-yt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("statusify.cfg"), "[preferences]\nytmusic = true\n").unwrap();
    let e = Engine::new(None, |_| {});
    e.set_config(Arc::new(crate::config::Config::open(&dir)));
    tokio::spawn(run(e.clone(), Outbox::default(), BASE.into(), Board::new(e.clone())));
    let mut last = String::new();
    for _ in 0..400 {
        tokio::time::sleep(ms(100)).await;
        let s = e.snapshot();
        let p = s.estimated_position(crate::state::now_ms());
        let (line, _) = crate::lyrics::select_line(&s.lyrics, p, s.duration_ms);
        let now = format!("{} | playing {} | {} ({}) | {line}", s.track.map(|t| t.title).unwrap_or_default(), s.is_playing, s.lyrics.mode, s.lyrics.source);
        if now != last {
            println!("LIVE {} {p} {now}", crate::state::now_ms());
            last = now;
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
