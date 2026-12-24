//! "Hide swear words": stars over swear words in the text sent to Discord.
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
const PREFIXES: &[&str] = &["nigga", "nigger", "faggot", "cunt", "bitch", "whore", "dickhead", "shithead", "shitface", "wank", "bastard"];
/// Hidden as whole words only.
const WORDS: &[&str] = &[
    "shit", "shits", "shitty", "shittin", "shitting", "shitted", "shithole", "shitless", "shitshow", "horseshit", "dipshit", "batshit",
    "ass", "asses", "badass", "badasses", "dumbass", "dumbasses", "jackass", "jackasses", "fatass", "bitchass", "arse", "arses", "arsehole",
    "dick", "dicks", "cock", "cocks", "pussy", "pussies", "tits", "titty", "titties", "twat", "twats", "prick", "pricks",
    "cum", "cums", "cumming", "cumshot", "jizz", "slut", "sluts", "slutty", "piss", "pissed", "pissing", "mofo", "mofos",
    "nigs", "fag", "fags", "tranny", "trannies", "kike", "kikes", "chink", "chinks", "spic", "spics", "gook", "gooks", "paki", "pakis",
    "dyke", "dykes", "retarded",
];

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

fn is_swear(word: &str) -> bool {
    let w = word.to_lowercase();
    let known = |w: &str| WORDS.contains(&w) || PREFIXES.iter().any(|p| w.starts_with(p)) || ANYWHERE.iter().any(|p| w.contains(p));
    known(&w) || known(&shorten(&w, 1)) || known(&shorten(&w, 2))
}

/// `text` with its swear words starred out: "what the fuck" → "what the f***".
pub fn censor(text: &str) -> Cow<'_, str> {
    let mut out = String::new();
    let mut done = 0;
    let mut start = None;
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (start, c.is_alphabetic()) {
            (None, true) => start = Some(i),
            (Some(from), false) => {
                let word = &text[from..i];
                if is_swear(word) {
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
    use super::censor;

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
