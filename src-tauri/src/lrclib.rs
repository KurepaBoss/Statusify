//! lrclib.net search — the lyric source after Spotify's own.

use crate::lyrics::{bare_title, clean_title, first_artist, pick_lrclib, same_artists, Lyrics};
use std::time::Duration;

pub const URL: &str = "https://lrclib.net/api/search";

#[derive(Debug)]
pub enum Error {
    /// The lookup failed (network, HTTP error, unreadable answer): the track
    /// is forgotten so a later trigger may try again (main.py _lrclib_task).
    Failed(String),
    /// Answered, but nothing usable.
    NoMatch,
}

/// One search. Err((retry, message)): network trouble, a 5xx or an
/// unreadable body are worth another attempt, and so is 429 (too many requests);
/// any other 4xx is not.
async fn search_once(client: &reqwest::Client, base: &str, artist: &str, title: &str) -> Result<serde_json::Value, (bool, String)> {
    let r = client
        .get(base)
        .query(&[("track_name", title), ("artist_name", artist)])
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| (true, e.to_string()))?;
    let code = r.status();
    if !code.is_success() {
        return Err((code.is_server_error() || code == reqwest::StatusCode::TOO_MANY_REQUESTS, format!("HTTP {code}")));
    }
    r.json().await.map_err(|e| (true, format!("bad JSON: {e}")))
}

/// Search with up to three attempts; LRCLIB answers 503 under load,
/// sometimes several times in a row.
#[allow(dead_code)] // the engine passes its own backoff
pub async fn fetch(client: &reqwest::Client, base: &str, artist: &str, title: &str, duration_ms: i64) -> Result<Lyrics, Error> {
    fetch_with_backoff(client, base, artist, title, duration_ms, Duration::from_secs(3)).await
}

/// The song as it is named, then, unless that gave timed lyrics, its bare title
/// by its first artist.
pub async fn fetch_with_backoff(client: &reqwest::Client, base: &str, artist: &str, title: &str, duration_ms: i64, step: Duration) -> Result<Lyrics, Error> {
    let named = clean_title(title);
    let first = pick_lrclib(&search(client, base, artist, &named, step).await?, duration_ms);
    if first.as_ref().is_some_and(|l| l.mode == "synced") {
        return first.ok_or(Error::NoMatch);
    }
    let (lead, bare) = (first_artist(artist), bare_title(title));
    if lead.is_empty() || (lead == artist.trim() && bare == named) {
        return first.ok_or(Error::NoMatch);
    }
    let second = match search(client, base, &lead, &bare, step).await {
        Ok(mut results) => {
            if let Some(a) = results.as_array_mut() {
                a.retain(|r| same_artists(r["artistName"].as_str().unwrap_or(""), artist));
            }
            pick_lrclib(&results, duration_ms)
        }
        Err(e) if first.is_none() => return Err(e),
        Err(_) => None,
    };
    match (first, second) {
        (Some(f), Some(s)) => Ok(if s.mode == "synced" { s } else { f }),
        (f, s) => f.or(s).ok_or(Error::NoMatch),
    }
}

async fn search(client: &reqwest::Client, base: &str, artist: &str, title: &str, step: Duration) -> Result<serde_json::Value, Error> {
    for attempt in 1..=3u32 {
        match search_once(client, base, artist, title).await {
            Ok(results) => return Ok(results),
            Err((retry, msg)) => {
                if !retry || attempt == 3 {
                    return Err(Error::Failed(msg));
                }
                tokio::time::sleep(step * attempt).await;
            }
        }
    }
    unreachable!()
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        // LRCLIB asks clients to identify themselves.
        .user_agent(format!("Statusify/{} (https://github.com/KurepaBoss/Statusify)", crate::engine::maint::APP_VERSION))
        .build()
        .expect("http client")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Knows songs only under their first artist, like LRCLIB for a name joined
    /// in a language nobody uploaded it in. Returns the query strings it got.
    async fn server(artist: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut buf = vec![0; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let line = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
                let body = if line.contains("+ja+") || line.contains("+of+") { "[]".to_string() } else {
                    format!(r#"[{{"artistName":"{artist}","duration":252,"syncedLyrics":"[00:01.00]la"}}]"#)
                };
                log.lock().unwrap().push(line);
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        (url, seen)
    }

    async fn get(url: &str, artist: &str, title: &str) -> Result<Lyrics, Error> {
        fetch_with_backoff(&client(), url, artist, title, 252_000, Duration::from_millis(5)).await
    }

    #[tokio::test]
    async fn artists_joined_in_another_language_are_found_by_the_first() {
        let (url, seen) = server("Lady Gaga, Bruno Mars").await;
        assert_eq!(get(&url, "Lady Gaga ja Bruno Mars", "Die With A Smile").await.unwrap().mode, "synced");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[1].contains("artist_name=Lady+Gaga "), "{}", seen[1]);
    }

    #[tokio::test]
    async fn a_found_song_is_searched_once() {
        let (url, seen) = server("Lady Gaga").await;
        assert!(get(&url, "Lady Gaga & Bruno Mars", "Die With A Smile").await.is_ok());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_shortened_name_does_not_bring_in_another_band() {
        let (url, _) = server("Kings of Convenience").await;
        assert!(matches!(get(&url, "Kings of Leon", "Closer").await, Err(Error::NoMatch)));
    }

    #[tokio::test]
    async fn too_many_requests_is_tried_again() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        tokio::spawn(async move {
            for n in 0.. {
                let (mut s, _) = l.accept().await.unwrap();
                let _ = s.read(&mut [0; 4096]).await;
                let (code, body) = if n == 0 { ("429 Too Many Requests", "") } else { ("200 OK", r#"[{"artistName":"Queen","duration":252,"syncedLyrics":"[00:01.00]la"}]"#) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        assert!(get(&url, "Queen", "Song").await.is_ok());
    }

    /// Asks the real LRCLIB: `cargo test --lib live_songs -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_songs_with_joined_artists() {
        for (artist, title, secs) in [
            ("Lady Gaga ja Bruno Mars", "Die With A Smile", 252), ("ROSÉ и Bruno Mars", "APT.", 170), ("Luis Fonsi ja Daddy Yankee", "Despacito", 229),
            ("Kendrick Lamar und SZA", "luther", 178), ("Post Malone ja Swae Lee", "Sunflower (Spider-Man: Into the Spider-Verse)", 159), ("Queen", "Bohemian Rhapsody", 355),
        ] {
            let l = fetch(&client(), URL, artist, title, secs * 1000).await.unwrap_or_else(|e| panic!("{artist}: {e:?}"));
            assert_eq!(l.mode, "synced", "{artist}");
        }
    }

    /// Songs as YouTube Music names them, from a file: what the first search alone
    /// finds, and what `fetch` finds. STATUSIFY_SONGS=songs.json cargo test --lib live_list -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_list() {
        let songs: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("STATUSIFY_SONGS").unwrap()).unwrap()).unwrap();
        let songs = Arc::new(songs);
        let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut jobs = vec![];
        for _ in 0..2 {
            let (songs, next) = (songs.clone(), next.clone());
            jobs.push(tokio::spawn(async move {
                let c = client();
                while let Some(s) = songs.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
                    let (artist, title, ms) = (s["artist"].as_str().unwrap(), s["title"].as_str().unwrap(), s["secs"].as_i64().unwrap() * 1000);
                    let step = Duration::from_secs(4);
                    tokio::time::sleep(Duration::from_millis(500)).await; // gently: LRCLIB is a free service
                    let old = match search(&c, URL, artist, &clean_title(title), step).await {
                        Ok(r) => pick_lrclib(&r, ms).map_or("none".into(), |l| l.mode),
                        Err(_) => "failed".to_string(),
                    };
                    let new = if old == "synced" { old.clone() } else { match fetch_with_backoff(&c, URL, artist, title, ms, step).await {
                        Ok(l) => l.mode,
                        Err(Error::NoMatch) => "none".into(),
                        Err(_) => "failed".to_string(),
                    } };
                    println!("SONG\t{old}\t{new}\t{}\t{}\t{artist}\t{title}\t{}", s["hl"].as_str().unwrap(), s["kind"].as_str().unwrap(), ms / 1000);
                }
            }));
        }
        for j in jobs {
            j.await.unwrap();
        }
    }

    #[test]
    fn names() {
        for (all, first) in [
            ("Lady Gaga ja Bruno Mars", "Lady Gaga"), ("Lady Gaga и Bruno Mars", "Lady Gaga"), ("Kendrick Lamar und SZA", "Kendrick Lamar"),
            ("ROSÉ & Bruno Mars", "ROSÉ"), ("Lil Nas X oraz Jack Harlow", "Lil Nas X"), ("정국 (Jung Kook) 및 Jack Harlow", "정국"), ("DECO*27、初音ミク", "DECO*27"), ("Tyler, The Creator", "Tyler"), ("Queen", "Queen"), ("a-ha", "a-ha"), ("the pillows", "the pillows"), ("", ""),
        ] {
            assert_eq!(first_artist(all), first);
        }
        assert_eq!(bare_title("SICKO MODE (Official Video)"), "SICKO MODE");
        assert_eq!(bare_title("Video Killed the Radio Star"), "Video Killed the Radio Star");
        assert_eq!(bare_title("Apologize (osaleb OneRepublic)"), "Apologize");
        assert_eq!(bare_title("Havana (Remix)"), "Havana (Remix)");
        assert_eq!(bare_title("(Untitled)"), "(Untitled)");
        assert!(same_artists("Lady Gaga feat. Bruno Mars", "Lady Gaga ja Bruno Mars"));
        assert!(!same_artists("", "Queen"));
    }
}
