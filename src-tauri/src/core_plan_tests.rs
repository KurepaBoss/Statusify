//! The planner against vectors produced by the Python original
//! (statusify_presence_plan.py + _calc_instrumental_gaps): same units, same
//! gaps, same publishes for random sheets, positions, ledgers and screens.

use super::*;
use crate::lyrics::{instrumental_gaps, Line, Lyrics};
use serde_json::Value;

fn kind(s: &str) -> Kind {
    match s {
        "line" => Kind::Line,
        "gap" => Kind::Gap,
        "title" => Kind::Title,
        _ => Kind::Blank,
    }
}

#[test]
fn matches_python_planner() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("core_plan_vectors.json")).unwrap();
    let mut checked = 0;
    for (ci, c) in cases.iter().enumerate() {
        let synced: Vec<Line> = serde_json::from_value(c["synced"].clone()).unwrap();
        let plain: Vec<String> = serde_json::from_value(c["plain"].clone()).unwrap();
        let l = Lyrics { mode: c["mode"].as_str().unwrap().into(), synced, plain, source: String::new() };
        let dur = c["duration"].as_i64().unwrap();
        let gaps = if l.mode == "synced" { instrumental_gaps(&l.synced, dur) } else { vec![] };
        let want_gaps: Vec<Value> = c["gaps"].as_array().unwrap().clone();
        assert_eq!(serde_json::to_value(&gaps).unwrap(), Value::Array(want_gaps), "case {ci}: gaps");
        let units = build_units(&l, dur, &gaps);
        let want: Vec<Unit> = c["units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| Unit {
                kind: kind(u["kind"].as_str().unwrap()),
                start: u["start"].as_i64().unwrap(),
                end: u["end"].as_i64().unwrap(),
                text: u["text"].as_str().unwrap().into(),
                idx: u["idx"].as_u64().map(|x| x as usize),
            })
            .collect();
        assert_eq!(units, want, "case {ci}: units");
        for (pi, p) in c["plans"].as_array().unwrap().iter().enumerate() {
            let hist: Vec<f64> = p["hist"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let shown: Vec<String> = serde_json::from_value(p["shown"].clone()).unwrap();
            let got = plan(&units, p["pos"].as_f64().unwrap(), &hist, &shown, p["gate"].as_f64().unwrap(), Limits::default());
            let exp = p["out"].as_array().unwrap();
            assert_eq!(got.len(), exp.len(), "case {ci} plan {pi}: count\n{got:#?}\n{exp:#?}");
            for (g, e) in got.iter().zip(exp) {
                assert!((g.t - e["t"].as_f64().unwrap()).abs() < 1e-6, "case {ci} plan {pi}: t");
                assert_eq!(g.kind, kind(e["kind"].as_str().unwrap()));
                let lines: Vec<String> = serde_json::from_value(e["lines"].clone()).unwrap();
                assert_eq!(g.lines, lines, "case {ci} plan {pi}");
                assert_eq!((g.start, g.end), (e["start"].as_i64().unwrap(), e["end"].as_i64().unwrap()));
                assert_eq!(g.first, e["first"].as_u64().map(|x| x as usize));
                assert_eq!(g.last, e["last"].as_u64().map(|x| x as usize));
                checked += 1;
            }
        }
    }
    assert!(checked > 300, "only {checked} publishes compared");
}

fn sheet(lines: &[(i64, &str)]) -> Lyrics {
    Lyrics {
        mode: "synced".into(),
        synced: lines.iter().map(|&(s, w)| Line { start_ms: s, words: w.into() }).collect(),
        plain: vec![],
        source: String::new(),
    }
}

#[test]
fn slow_lines_go_out_one_at_a_time_on_their_start() {
    let l = sheet(&[(1000, "a"), (6000, "b"), (11000, "c")]);
    let units = build_units(&l, 20000, &[]);
    assert_eq!(units[0].kind, Kind::Title);
    let p = plan(&units, 1000.0, &[], &[], 1000.0, Limits::default());
    let firsts: Vec<(f64, Vec<String>)> = p.iter().map(|e| (e.t, e.lines.clone())).collect();
    assert_eq!(firsts[0], (1000.0, vec!["a".to_string()]));
    assert_eq!(firsts[1], (6000.0, vec!["b".to_string()]));
}

#[test]
fn a_full_ledger_packs_lines_or_waits() {
    // Five frames in the last second: nothing can go out for ~19 s, so the
    // first update carries several lines at once.
    let l = sheet(&[(0, "one"), (2000, "two"), (4000, "three"), (6000, "four"), (30000, "five")]);
    let units = build_units(&l, 40000, &[]);
    let hist = [-1000.0, -800.0, -600.0, -400.0, -200.0];
    let p = plan(&units, 0.0, &hist, &[], 0.0, Limits::default());
    assert!(p[0].t >= 19000.0 - 1e-9);
    assert!(p.iter().all(|e| e.kind != Kind::Line || e.t < e.end as f64));
}

#[test]
fn whats_on_screen_is_not_resent() {
    let l = sheet(&[(0, "same"), (5000, "same")]);
    let units = build_units(&l, 10000, &[]);
    let p = plan(&units, 0.0, &[], &["same".to_string()], 0.0, Limits::default());
    assert!(p.is_empty());
}

#[test]
fn even_updates_beat_a_wall_of_three() {
    // Seven lines, 2.5 s each, and five frames: 2+2+1+1+1, never 1+1+1+1+3.
    let l = sheet(&[(0, "a"), (2500, "b"), (5000, "c"), (7500, "d"), (10000, "e"), (12500, "f"), (15000, "g"), (17500, "")]);
    let units = build_units(&l, 20000, &[]);
    let most = |even| plan(&units, 0.0, &[], &[], 0.0, Limits { even, ..Default::default() }).iter().map(|e| e.lines.len()).max();
    assert_eq!(most(true), Some(2));
}

#[test]
fn no_lyrics_is_one_title_publish() {
    let units = build_units(&Lyrics::none(), 100000, &[]);
    assert_eq!(units.len(), 1);
    let p = plan(&units, 0.0, &[], &[], 1500.0, Limits::default());
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].kind, Kind::Title);
    assert_eq!(p[0].t, 1500.0);
    assert_eq!(shown_for(&p[0]), vec![TITLE.to_string()]);
}

/// Replays saved songs through the planner and prints how readable the status
/// was (`STATUSIFY_REPLAY_DB=history.db cargo test replay -- --ignored --nocapture`).
#[test]
#[ignore]
fn replay_saved_songs() {
    let db = rusqlite::Connection::open(std::env::var("STATUSIFY_REPLAY_DB").unwrap()).unwrap();
    let mut q = db.prepare("SELECT synced FROM lyrics WHERE mode='synced'").unwrap();
    let songs: Vec<Vec<Line>> = q.query_map([], |r| r.get::<_, String>(0)).unwrap().filter_map(|s| serde_json::from_str(&s.unwrap()).ok()).collect();
    println!("{} songs", songs.len());
    println!("{:<14}{:>8}{:>8}{:>8}{:>9}{:>7}{:>7}{:>7}{:>7}", "", "wrong%", "missed%", "cut%", "curcut%", "1L%", "2L%", "3L%", "4L+%");
    let run = |name: &str, even: bool| {
        let (mut total, mut wrong, mut cut, mut curcut) = (0f64, 0f64, 0f64, 0f64);
        let (mut lines, mut missed, mut sizes) = (0usize, 0usize, [0usize; 4]);
        for s in &songs {
            let l = Lyrics { mode: "synced".into(), synced: s.clone(), plain: vec![], source: String::new() };
            let dur = s.last().map_or(0, |x| x.start_ms + 5000);
            let units = build_units(&l, dur, &crate::lyrics::instrumental_gaps(&l.synced, dur));
            let lim = Limits { even, ..Default::default() };
            let (mut pos, mut hist, mut shown) = (0f64, Vec::<f64>::new(), Vec::<String>::new());
            let mut sent: Vec<Publish> = vec![];
            while pos < dur as f64 {
                match plan(&units, pos, &hist, &shown, pos, lim).into_iter().next() {
                    Some(e) if e.t <= pos + PLAN_HORIZON_MS / 2.0 => {
                        pos = e.t;
                        hist.push(e.t);
                        shown = shown_for(&e);
                        sent.push(e);
                    }
                    _ => pos += PLAN_HORIZON_MS / 2.0,
                }
            }
            for e in sent.iter().filter(|e| e.kind == Kind::Line) {
                sizes[e.lines.len().min(4) - 1] += 1;
            }
            for u in units.iter().filter(|u| u.kind == Kind::Line) {
                lines += 1;
                total += (u.end - u.start) as f64;
                let mut ok = 0f64;
                for (i, e) in sent.iter().enumerate() {
                    let (a, b) = (e.t.max(u.start as f64), sent.get(i + 1).map_or(1e18, |n| n.t).min(u.end as f64));
                    if b <= a || !e.lines.contains(&u.text) {
                        continue;
                    }
                    ok += b - a;
                    let ls: Vec<&str> = e.lines.iter().map(String::as_str).collect();
                    let (x, y) = crate::presence::wrap_lyric(&ls).unwrap_or((crate::lyrics::join_lines(&ls), String::new()));
                    let vis = |s: &str| s.chars().take(crate::presence::CARD_LINE).collect::<String>();
                    if vis(&x) != x || vis(&y) != y {
                        cut += b - a;
                        if !vis(&x).contains(&u.text) && !vis(&y).contains(&u.text) && u.text.chars().count() <= crate::presence::CARD_LINE {
                            curcut += b - a;
                        }
                    }
                }
                wrong += (u.end - u.start) as f64 - ok;
                missed += (ok <= 0.0) as usize;
            }
        }
        let n: usize = sizes.iter().sum();
        let p = |x: f64| 100.0 * x / total;
        let g = |i: usize| 100.0 * sizes[i] as f64 / n as f64;
        println!("{name:<14}{:>8.2}{:>8.2}{:>8.2}{:>9.2}{:>7.1}{:>7.1}{:>7.1}{:>7.1}", p(wrong), 100.0 * missed as f64 / lines as f64, p(cut), p(curcut), g(0), g(1), g(2), g(3));
    };
    std::thread::scope(|sc| {
        let run = &run;
        for (name, even) in [("linear", false), ("even", true)] {
            sc.spawn(move || run(name, even));
        }
    });
}
