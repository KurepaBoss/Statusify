//! "Hide swear words": stars over swear words in the text sent to Discord.
//!
//! Slurs, words that insult people for who they are, can be hidden by themselves.
//!
//! Only English words are known. A word is hidden as its first letter and one
//! star for each letter after it, so a text keeps its length and the planner's
//! packing stays right. Whole words are compared, not pieces of words: "shit"
//! inside "Yoshito" or "ashita" (romanised Japanese) and "cunt" inside
//! "Scunthorpe" are left alone.

use std::borrow::Cow;

/// Hidden wherever they stand in a word: no ordinary word contains them.
const ANYWHERE: &[&str] = &["fuck", "fukk", "phuck", "asshole", "cocksuck", "bullshit"];
/// Hidden when a word begins with them.
const PREFIXES: &[&str] = &["cunt", "bitch", "whore", "dickhead", "shithead", "shitface", "wank", "bastard"];
/// Hidden as whole words only.
const WORDS: &[&str] = &[
    "shit", "shits", "shitty", "shittin", "shitting", "shitted", "shithole", "shitless", "shitshow", "horseshit", "dipshit", "batshit",
    "ass", "asses", "badass", "badasses", "dumbass", "dumbasses", "jackass", "jackasses", "fatass", "bitchass", "arse", "arses", "arsehole",
    "dick", "dicks", "cock", "cocks", "pussy", "pussies", "tits", "titty", "titties", "twat", "twats", "prick", "pricks",
    "cum", "cums", "cumming", "cumshot", "jizz", "slut", "sluts", "slutty", "piss", "pissed", "pissing", "mofo", "mofos",
];
/// Slurs, hidden when a word begins with them.
const SLUR_PREFIXES: &[&str] = &["nigga", "nigger", "faggot"];
/// Slurs, hidden as whole words only. "retard" is left out: it is "late" in French.
const SLURS: &[&str] = &[
    "nigs", "fag", "fags", "tranny", "trannies", "kike", "kikes", "chink", "chinks", "spic", "spics", "gook", "gooks", "paki", "pakis",
    "dyke", "dykes", "retarded", "coon", "coons", "wetback", "wetbacks", "beaner", "beaners", "raghead", "ragheads", "towelhead", "towelheads",
];

/// The setting `censor_swears`. It was a switch first: "true" means all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hide {
    #[default]
    Nothing,
    Slurs,
    All,
}

impl Hide {
    pub fn read(c: &crate::config::Config) -> Hide {
        if c.get_or("preferences", "censor_swears", "").trim().eq_ignore_ascii_case("slurs") {
            Hide::Slurs
        } else if c.get_bool("preferences", "censor_swears", false) {
            Hide::All
        } else {
            Hide::Nothing
        }
    }
}

/// Drawn-out letters: a run of three or more becomes `keep` letters.
fn shorten(w: &str, keep: usize) -> String {
    let c: Vec<char> = w.chars().collect();
    let mut out = String::with_capacity(w.len());
    let mut i = 0;
    while i < c.len() {
        let run = c[i..].iter().take_while(|x| **x == c[i]).count();
        out.extend(std::iter::repeat_n(c[i], if run >= 3 { keep } else { run }));
        i += run;
    }
    out
}

fn is_hidden(word: &str, hide: Hide) -> bool {
    let w = word.to_lowercase();
    let slur = |w: &str| SLURS.contains(&w) || SLUR_PREFIXES.iter().any(|p| w.starts_with(p));
    let swear = |w: &str| WORDS.contains(&w) || PREFIXES.iter().any(|p| w.starts_with(p)) || ANYWHERE.iter().any(|p| w.contains(p));
    let known = |w: &str| slur(w) || (hide == Hide::All && swear(w));
    known(&w) || known(&shorten(&w, 1)) || known(&shorten(&w, 2))
}

/// `text` with the words to hide starred out: "what the fuck" → "what the f***".
pub fn censor(text: &str, hide: Hide) -> Cow<'_, str> {
    if hide == Hide::Nothing {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut done = 0;
    let mut start = None;
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (start, c.is_alphabetic()) {
            (None, true) => start = Some(i),
            (Some(from), false) => {
                let word = &text[from..i];
                if is_hidden(word, hide) {
                    let first = word.chars().next().map_or(0, char::len_utf8);
                    out.push_str(&text[done..from + first]);
                    out.extend(word.chars().skip(1).map(|_| '*'));
                    done = i;
                }
                start = None;
            }
            _ => {}
        }
    }
    if done == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[done..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn censor(text: &str) -> Cow<'_, str> {
        super::censor(text, Hide::All)
    }

    #[test]
    fn slurs_can_be_hidden_by_themselves() {
        let line = "Fuck that shit, bitch, dumbass";
        assert_eq!(super::censor(line, Hide::Slurs), line);
        for w in SLURS.iter().chain(SLUR_PREFIXES) {
            let hidden = format!("{}{}", &w[..1], "*".repeat(w.len() - 1));
            assert_eq!(super::censor(w, Hide::Slurs), hidden);
            assert_eq!(super::censor(w, Hide::All), hidden);
            assert_eq!(super::censor(w, Hide::Nothing), *w);
        }
        for line in ["raccoon cocoon tycoon", "suspicious spice", "en retard", "Niger", "beanie"] {
            assert_eq!(super::censor(line, Hide::Slurs), line);
        }
    }

    #[test]
    fn the_old_switch_still_means_all() {
        let d = std::env::temp_dir().join(format!("statusify-censor-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (text, want) in [("", Hide::Nothing), ("false", Hide::Nothing), ("true", Hide::All), ("True", Hide::All), ("slurs", Hide::Slurs)] {
            std::fs::write(d.join("statusify.cfg"), format!("[preferences]\ncensor_swears = {text}\n")).unwrap();
            assert_eq!(Hide::read(&crate::config::Config::open(&d)), want, "{text}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn swear_words_keep_their_first_letter_and_length() {
        assert_eq!(censor("What the fuck, man"), "What the f***, man");
        assert_eq!(censor("FUCKIN' Problems"), "F*****' Problems");
        assert_eq!(censor("motherfucker"), "m***********");
        assert_eq!(censor("bitch's bad-ass shit"), "b****'s bad-a** s***");
        assert_eq!(censor("Shiiiit fuuuck asss"), "S****** f***** a***");
        let line = "é shit — ça fuck 長";
        assert_eq!(censor(line).chars().count(), line.chars().count());
        assert_eq!(censor(line), "é s*** — ça f*** 長");
    }

    #[test]
    fn ordinary_words_are_left_alone() {
        for line in [
            "Scunthorpe", "ashita Yoshito watashitachi moshi", "class pass bass assassin", "Dickens and the cockpit", "peacock cocktail",
            "document accumulate", "raccoon", "niggle", "Titanic title", "spice", "en retard", "hello", "Mississippi", "", "♪ ─ ─",
        ] {
            assert_eq!(censor(line), line);
        }
    }
}
