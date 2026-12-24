use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// A state-update the way 2.1.0 sends it.
fn st(id: &str, track: i64, pos: f64, ad: bool) -> Value {
    json!({"player": {"trackState": track, "videoProgress": pos, "volume": 100, "muted": false, "adPlaying": ad,
                      "queue": {"repeatMode": 0, "shuffleEnabled": false}},
           "video": {"id": id, "title": "Save Your Tears", "author": "The Weeknd", "album": null, "likeStatus": 1, "durationSeconds": 249,
                     "thumbnails": [{"url": "small", "width": 400}, {"url": "big", "width": 853}, {"url": "mid", "width": 800}]}})
}
fn kinds(v: &[Value]) -> Vec<&str> {
    v.iter().map(|m| m["type"].as_str().unwrap()).collect()
}

#[test]
fn a_song_after_an_ad_starts_at_its_own_time_not_the_ads() {
    // As recorded: the ad's last position comes once more with the song's first "Playing".
    let t0 = Instant::now();
    let mut s = State::new(t0);
    let steps = [(0, -1, 14.2, true), (100, -1, 14.741, true), (110, -1, 14.741, false), (160, 2, 14.741, false), (260, 1, 14.741, false)];
    for (at, track, pos, ad) in steps {
        assert!(!kinds(&s.on_state(&st("a", track, pos, ad), t0 + ms(at))).contains(&"track_change"), "at {at}");
    }
    let out = s.on_state(&st("a", 1, 0.160487, false), t0 + ms(390));
    let track = out.iter().find(|m| m["type"] == "track_change").expect("the song is passed on");
    assert_eq!((&track["track_uri"], &track["album_art"], &track["duration_ms"]), (&json!("ytmusic:track:a"), &json!("big"), &json!(249000)));
    assert_eq!(s.t.position(t0 + ms(390)) as i64, 160);
}

#[test]
fn a_position_that_comes_twice_does_not_pull_the_clock_back() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_state(&st("a", 1, 7.6, false), t0);
    // The volume changes 240 ms later: same position again.
    let mut v = st("a", 1, 7.6, false);
    v["player"]["volume"] = json!(40);
    assert_eq!(kinds(&s.on_state(&v, t0 + ms(240))), ["player_state"]);
    assert_eq!(s.t.position(t0 + ms(240)) as i64, 7840);
    // Pausing says it once more; the song stands where our clock had it.
    let out = s.on_state(&st("a", 0, 7.6, false), t0 + ms(250));
    assert_eq!(out.last().unwrap()["is_playing"], false);
    assert_eq!(s.t.position(t0 + ms(5000)) as i64, 7850);
}

#[test]
fn a_seek_is_followed_at_once_and_steady_playing_is_quiet() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_state(&st("a", 1, 10.0, false), t0);
    assert!(s.on_state(&st("a", 1, 10.27, false), t0 + ms(266)).is_empty());
    assert!(s.on_state(&st("a", 1, 10.53, false), t0 + ms(532)).is_empty());
    let out = s.on_state(&st("a", 1, 80.186, false), t0 + ms(800));
    assert_eq!(kinds(&out), ["position"]);
    assert_eq!(out[0]["position_ms"], 80186);
    assert_eq!(kinds(&s.on_state(&st("a", 1, 81.2, false), t0 + ms(1810))), ["position"], "about once a second");
}

#[test]
fn our_own_seek_shows_at_once_and_late_reports_do_not_undo_it() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_state(&st("a", 1, 10.0, false), t0);
    assert_eq!(s.seek(15.0, t0 + ms(100))[0]["position_ms"], 15000);
    assert_eq!(s.seek(20.0, t0 + ms(200))[0]["position_ms"], 20000);
    assert!(s.on_state(&st("a", 1, 10.3, false), t0 + ms(300)).is_empty(), "not there yet");
    s.on_state(&st("a", 1, 20.05, false), t0 + ms(700));
    assert_eq!(s.t.position(t0 + ms(700)) as i64, 20050);
    // A seek that never happened is given up.
    s.seek(90.0, t0 + ms(1000));
    s.on_state(&st("a", 1, 22.35, false), t0 + ms(3000));
    assert_eq!(s.t.position(t0 + ms(3000)) as i64, 22350);
}

#[test]
fn an_ad_pauses_the_song_and_its_time_is_not_the_songs() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_state(&st("a", 1, 100.0, false), t0);
    let out = s.on_state(&st("a", -1, 0.5, true), t0 + ms(300));
    assert_eq!(out[0]["is_playing"], false);
    assert!(s.on_state(&st("a", -1, 0.8, true), t0 + ms(600)).is_empty());
    assert_eq!(s.t.position(t0 + ms(9000)) as i64, 100300);
}

#[test]
fn a_song_found_paused_is_shown_paused() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    let out = s.on_state(&st("a", 0, 42.5, false), t0);
    assert!(kinds(&out).contains(&"track_change"));
    let p = out.iter().rfind(|m| m["type"] == "position").unwrap();
    assert_eq!((&p["position_ms"], &p["is_playing"]), (&json!(42500), &json!(false)));
}

#[test]
fn socket_io_frames() {
    assert_eq!(frame("2"), Frame::Ping);
    assert_eq!(frame("0{\"sid\":\"x\"}"), Frame::Open);
    assert_eq!(frame("40/api/v1/realtime,{\"sid\":\"x\"}"), Frame::Joined);
    assert_eq!(frame("44/api/v1/realtime,{\"message\":\"UNAUTHENTICATED\"}"), Frame::Rejected);
    assert_eq!(frame("42/api/v1/realtime,[\"state-update\",{\"a\":1}]"), Frame::State(json!({"a": 1})));
    assert_eq!(frame("42/api/v1/realtime,[\"playlist-created\",{}]"), Frame::Other);
    assert_eq!(frame("42/api/v1/realtime,[broken"), Frame::Other);
}

#[test]
fn only_the_last_value_of_a_slider_is_sent() {
    let mut q = Queue::default();
    q.push(json!({"command": "next"}));
    for v in [10, 20, 30] {
        q.push(json!({"command": "setVolume", "data": v}));
    }
    q.push(json!({"command": "next"}));
    assert_eq!(q.0, [json!({"command": "next"}), json!({"command": "setVolume", "data": 30}), json!({"command": "next"})]);
}

#[tokio::test]
async fn settings_see_the_app_that_got_furthest() {
    let e = Engine::new(None, |_| {});
    let b = Board::new(e.clone());
    let seen = || e.snapshot().extras["ytmusic"].clone();
    b.set(App::Pear, "searching", "");
    b.set(App::Ytmd, "locked", "");
    assert_eq!(seen(), json!({"status": "locked", "app": "ytmdesktop", "code": ""}));
    b.set(App::Ytmd, "waiting", "8135");
    assert_eq!(seen(), json!({"status": "waiting", "app": "ytmdesktop", "code": "8135"}));
    b.set(App::Pear, "connected", "");
    assert_eq!(seen()["app"], "pear");
    b.set(App::Pear, "off", "");
    b.set(App::Ytmd, "off", "");
    assert_eq!(seen(), json!({"status": "off", "app": "", "code": ""}));
}
