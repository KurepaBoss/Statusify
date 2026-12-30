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

#[test]
fn a_line_too_long_for_the_font_still_goes_out() {
    let long = "abcdefghi ".repeat(9);
    let units = build_units(&sheet(&[(0, long.trim()), (5000, "b")]), 10000, &[]);
    let lim = Limits { font: crate::font::Font::Serif, card: Some(30), ..Default::default() };
    let p = plan(&units, 0.0, &[], &[], 0.0, lim);
    assert_eq!(p[0].lines, vec![long.trim().to_string()]);
}

#[test]
fn a_double_font_is_measured_letter_by_letter() {
    // 71 characters, but 125 units in the font: the spaces count once.
    let (a, b) = ("aaa bbb ccc ddd eee fff ggg hhh iii", "jjj kkk lll mmm nnn ooo ppp qq rr s");
    let units = build_units(&sheet(&[(0, a), (1000, b), (2000, "")]), 40000, &[]);
    let hist = [-19500.0, -100.0, -90.0, -80.0, -70.0];
    let lim = Limits { font: crate::font::Font::Serif, ..Default::default() };
    assert_eq!(plan(&units, 0.0, &hist, &[], 0.0, lim)[0].lines.len(), 2);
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
    println!("{:<14}{:>8}{:>8}{:>8}{:>8}{:>8}{:>9}{:>7}{:>7}{:>7}{:>7}", "", "read%", "unread%", "wrong%", "missed%", "cut%", "curcut%", "1L%", "2L%", "3L%", "4L+%");
    let run = |name: &str, lim: Limits| {
        let (mut total, mut wrong, mut cut, mut curcut, mut read) = (0f64, 0f64, 0f64, 0f64, 0f64);
        let mut unread = 0usize;
        let (mut lines, mut missed, mut sizes) = (0usize, 0usize, [0usize; 4]);
        for s in &songs {
            let l = Lyrics { mode: "synced".into(), synced: s.clone(), plain: vec![], source: String::new() };
            let dur = s.last().map_or(0, |x| x.start_ms + 5000);
            let units = build_units(&l, dur, &crate::lyrics::instrumental_gaps(&l.synced, dur));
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
                let (mut ok, mut seen) = (0f64, 0f64);
                for (i, e) in sent.iter().enumerate() {
                    let (a, b) = (e.t.max(u.start as f64), sent.get(i + 1).map_or(1e18, |n| n.t).min(u.end as f64));
                    if b <= a || !e.lines.contains(&u.text) {
                        continue;
                    }
                    ok += b - a;
                    let line = if lim.font.is_double() || lim.max_state == 64 { 30 } else { 34 };
                    let at = e.lines.iter().position(|x| *x == u.text).unwrap();
                    let before: Vec<&str> = e.lines[..at].iter().map(String::as_str).collect();
                    let from = if at == 0 { 0 } else { crate::lyrics::join_lines(&before).chars().count() as i64 + 2 };
                    if line - from >= (u.text.chars().count() as i64).min(READABLE) {
                        seen += b - a;
                    }
                    let ls: Vec<&str> = e.lines.iter().map(String::as_str).collect();
                    let (x, y) = crate::presence::wrap_lyric(&ls, crate::presence::CARD_LINE).unwrap_or((crate::lyrics::join_lines(&ls), String::new()));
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
                read += seen;
                unread += (seen <= 0.0) as usize;
            }
        }
        let n: usize = sizes.iter().sum();
        let p = |x: f64| 100.0 * x / total;
        let g = |i: usize| 100.0 * sizes[i] as f64 / n as f64;
        println!("{name:<14}{:>8.2}{:>8.2}{:>8.2}{:>8.2}{:>8.2}{:>9.2}{:>7.1}{:>7.1}{:>7.1}{:>7.1}", p(read), 100.0 * unread as f64 / lines as f64, p(wrong), 100.0 * missed as f64 / lines as f64, p(cut), p(curcut), g(0), g(1), g(2), g(3));
    };
    std::thread::scope(|sc| {
        let run = &run;
        let two = Limits { even: true, ..Default::default() };
        let serif = crate::font::Font::Serif;
        for (name, lim) in [
            ("two lines", two),
            ("two lines 4", Limits { calls: 4, ..two }),
            ("1L now", Limits { card: Some(34), ..two }),
            ("1L now 4", Limits { calls: 4, card: Some(34), ..two }),
            ("serif now", Limits { max_state: 128, font: serif, card: Some(30), ..two }),
            ("serif now 4", Limits { calls: 4, max_state: 128, font: serif, card: Some(30), ..two }),
        ] {
            sc.spawn(move || run(name, lim));
        }
    });
}

/// What can be read on the card over saved songs, alone and with a change that
/// is not ours every 60 s / 20 s (through a copy of Discord's limiter). STEP=4
/// takes every fourth song.
#[test]
#[ignore]
fn replay_with_other_changes() {
    let db = rusqlite::Connection::open(std::env::var("STATUSIFY_REPLAY_DB").unwrap()).unwrap();
    let mut q = db.prepare("SELECT synced FROM lyrics WHERE mode='synced'").unwrap();
    let songs: Vec<Vec<Line>> = q.query_map([], |r| r.get::<_, String>(0)).unwrap().filter_map(|s| serde_json::from_str(&s.unwrap()).ok()).collect();
    let step: usize = std::env::var("STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let songs: Vec<_> = songs.into_iter().step_by(step).collect();
    let run = |name: String, two: bool, lim: Limits| {
        let mut other = [0f64; 2];
        let (mut total, mut read, mut full, mut wall, mut frames) = (0f64, 0f64, 0f64, 0f64, 0usize);
        let (mut lines, mut unread, mut missed) = (0usize, 0usize, 0usize);
        let mut slowest = 0f64;
        for s in &songs {
            let l = Lyrics { mode: "synced".into(), synced: s.clone(), plain: vec![], source: String::new() };
            let dur = s.last().map_or(0, |x| x.start_ms + 5000);
            let units = build_units(&l, dur, &crate::lyrics::instrumental_gaps(&l.synced, dur));
            let mut sent: Vec<Publish> = vec![];
            let mut timed = |pos: f64, h: &[f64], sh: &[String], lim: Limits| {
                let t = std::time::Instant::now();
                let r = plan(&units, pos, h, sh, pos, lim);
                slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
                r
            };
            {
                let (mut pos, mut hist, mut shown) = (0f64, Vec::<f64>::new(), Vec::<String>::new());
                while pos < dur as f64 {
                    match timed(pos, &hist, &shown, lim).into_iter().next() {
                        Some(e) if e.t <= pos + PLAN_HORIZON_MS / 2.0 => { pos = e.t; hist.push(e.t); shown = shown_for(&e); sent.push(e); }
                        _ => pos += PLAN_HORIZON_MS / 2.0,
                    }
                }
            }
            frames += sent.len();
            wall += dur as f64;
            // time with all five of Discord's slots in use
            for i in 4..sent.len() { full += (sent[i - 4].t + 20000.0 - sent[i].t).max(0.0); }
            // The same updates through Discord's limiter, with a change that is not ours every 60 s / 20 s.
            let deliver = |every: f64| -> Vec<Publish> {
                let mut ev: Vec<(f64, Option<usize>)> = sent.iter().enumerate().map(|(i, e)| (e.t, Some(i))).collect();
                let mut x = 7000.0;
                while x < dur as f64 { ev.push((x, None)); x += every; }
                ev.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                let (mut slots, mut newest, mut wait, mut out) = (Vec::<f64>::new(), None::<usize>, None::<f64>, Vec::<Publish>::new());
                for (t, i) in ev.into_iter().chain([(1e17, None)]) {
                    if let Some(d) = wait.filter(|d| *d <= t) {
                        slots.retain(|s| *s > d); slots.push(d + 20000.0); wait = None;
                        if let Some(n) = newest { out.push(Publish { t: d, ..sent[n].clone() }); }
                    }
                    if t > 1e16 { break; }
                    newest = i.or(newest);
                    slots.retain(|s| *s > t);
                    if slots.len() < 5 { slots.push(t + 20000.0); wait = None; if let Some(n) = newest { out.push(Publish { t, ..sent[n].clone() }); } }
                    else { wait = Some(slots[0]); }
                }
                out
            };
            let visible = |sent: &[Publish], u: &Unit| -> f64 {
                let card = if lim.font.is_double() { 30 } else { 34 };
                let head: String = u.text.chars().take(READABLE as usize).collect();
                let vis = |s: &str| s.chars().take(card).collect::<String>();
                sent.iter().enumerate().map(|(i, e)| {
                    let (a, b) = (e.t.max(u.start as f64), sent.get(i + 1).map_or(1e18, |n| n.t).min(u.end as f64));
                    if b <= a || !e.lines.contains(&u.text) { return 0.0; }
                    let ls: Vec<&str> = e.lines.iter().map(String::as_str).collect();
                    let all = crate::lyrics::join_lines(&ls);
                    let (x, y) = if two { crate::presence::wrap_lyric(&ls, card).unwrap_or((all, String::new())) } else { (all, String::new()) };
                    if vis(&x).contains(&head) || vis(&y).contains(&head) { b - a } else { 0.0 }
                }).sum()
            };
            let late = [deliver(60000.0), deliver(20000.0)];
            for u in units.iter().filter(|u| u.kind == Kind::Line) {
                for k in 0..2 { other[k] += visible(&late[k], u); }
                lines += 1;
                total += (u.end - u.start) as f64;
                let (mut ok, mut seen) = (0f64, 0f64);
                for (i, e) in sent.iter().enumerate() {
                    let (a, b) = (e.t.max(u.start as f64), sent.get(i + 1).map_or(1e18, |n| n.t).min(u.end as f64));
                    if b <= a || !e.lines.contains(&u.text) { continue; }
                    ok += b - a;
                    let card = if lim.font.is_double() { 30 } else { 34 };
                    let need = (u.text.chars().count()).min(READABLE as usize);
                    let head: String = u.text.chars().take(need).collect();
                    let ls: Vec<&str> = e.lines.iter().map(String::as_str).collect();
                    let vis = |s: &str| s.chars().take(card).collect::<String>();
                    let all = crate::lyrics::join_lines(&ls);
                    let (x, y) = if two { crate::presence::wrap_lyric(&ls, card).unwrap_or((all, String::new())) } else { (all, String::new()) };
                    if vis(&x).contains(&head) || vis(&y).contains(&head) { seen += b - a; }
                }
                read += seen;
                missed += (ok <= 0.0) as usize; unread += (seen <= 0.0) as usize;
            }
        }
        println!("{name:<28} readable {:>5.1}% | other/60s {:>5.1}% | other/20s {:>5.1}% | never readable {:>5.1}%  never sent {:>5.1}%  updates/min {:>5.2}  limit full {:>5.1}%  slowest plan {:>7.1} ms", 100.0*read/total, 100.0*other[0]/total, 100.0*other[1]/total, 100.0*unread as f64/lines as f64, 100.0*missed as f64/lines as f64, frames as f64/wall*60000.0, 100.0*full/wall, slowest);
    };
    let base = Limits { even: true, card: Some(34), ..Default::default() };
    let serif = crate::font::Font::Serif;
    std::thread::scope(|sc| {
        let run = &run;
        for (tag, l) in [("2 lines", Limits { two_lines: true, ..base }), ("1 line", base), ("1 line serif", Limits { font: serif, card: Some(30), ..base })] {
            // v3.6.0 did not know what a card with two lines shows.
            let old = Limits { card: l.card.filter(|_| !l.two_lines), two_lines: false, ..l };
            sc.spawn(move || run(format!("{tag}, v3.6.0"), l.two_lines, old));
            sc.spawn(move || run(tag.to_string(), l.two_lines, Limits { full: FULL_WEIGHT, miss: DROPPED_COST, unseen: UNSEEN_COST, ..l }));
        }
    });
}
