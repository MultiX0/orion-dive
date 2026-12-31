//! From the model's text to sentences that a voice can read, with the way back to the characters of the answer.

/// From here on the first sentence may be cut at a comma, so that the voice does not wait for its end.
const FIRST: usize = 60;
const LONG: usize = 200;
const LONGEST: usize = 400;

/// Never the end of a sentence.
const TITLES: [&str; 14] = ["mr", "mrs", "ms", "dr", "prof", "st", "vs", "approx", "cf", "e.g", "i.e", "eng", "gen", "sgt"];
/// Short for something only when a number follows.
const NUMBERED: [&str; 18] = ["no", "nr", "fig", "vol", "ch", "p", "pp", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sept", "oct", "nov", "dec"];
/// Can stand at the end of a sentence too. The next letter decides.
const EITHER: [&str; 11] = ["etc", "inc", "ltd", "co", "corp", "jr", "sr", "min", "max", "sec", "dept"];

/// A piece for the voice.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub text: String,
    /// For each character of `text`, how many characters of the answer are reached with it.
    pub map: Vec<usize>,
}

/// Collects the pieces of one answer and hands out its sentences.
#[derive(Default)]
pub struct Splitter {
    rest: Vec<char>,
    /// Characters of the answer before `rest`.
    before: usize,
    /// Inside a block of code, which is not read out.
    code: bool,
    mid_line: bool,
    begun: bool,
}

impl Splitter {
    /// Starts at a later place of the same answer.
    pub fn after(characters: usize) -> Self { Self { before: characters, ..Self::default() } }

    pub fn push(&mut self, piece: &str, end: bool) -> Vec<Sentence> {
        self.rest.extend(piece.chars());
        let mut found = Vec::new();
        loop {
            let fence = self.rest.windows(3).position(|w| w == ['`'; 3]);
            if self.code {
                // The last two characters can be the beginning of the closing mark.
                let keep = if end { 0 } else { 2 };
                match fence {
                    Some(at) => { self.skip(at + 3); self.code = false; }
                    None => { self.skip(self.rest.len().saturating_sub(keep)); return found; }
                }
                continue;
            }
            let cut = cut(&self.rest, !self.begun);
            let take = match (cut, fence) {
                (Some(cut), Some(at)) if cut > at => at,
                (Some(cut), _) => cut,
                (None, Some(at)) => at,
                (None, None) if end => self.rest.len(),
                (None, None) => return found,
            };
            found.extend(clean(&self.rest[..take], self.before, !self.mid_line));
            self.begun |= !found.is_empty();
            let fenced = fence == Some(take);
            if take > 0 { self.mid_line = self.rest[take - 1] != '\n'; }
            self.skip(take);
            if fenced { self.skip(3); self.code = true; } else if self.rest.is_empty() { return found; }
        }
    }

    /// The text looks complete and nothing has followed for a while.
    pub fn settle(&mut self) -> Vec<Sentence> {
        let t = &self.rest;
        // "63." may become 63.5, and after "Dr." comes a name.
        let done = t.iter().rposition(|c| !c.is_whitespace() && !closes(*c)).is_some_and(|i| stops(t[i]) && (t[i] != '.' || ends(t, i, t.len()) == Some(true) && !t[..i].last().is_some_and(|c| c.is_numeric())));
        if done && !self.code { self.push("", true) } else { Vec::new() }
    }

    fn skip(&mut self, count: usize) {
        self.before += count;
        self.rest.drain(..count);
    }
}

fn stops(c: char) -> bool { matches!(c, '.' | '!' | '?' | '؟' | '…' | '۔' | '。' | '！' | '？') }
fn closes(c: char) -> bool { matches!(c, '"' | '\'' | '”' | '’' | '»' | ')' | ']' | '*' | '_' | '`') }
fn pauses(c: char) -> bool { matches!(c, ',' | '،' | ';' | '؛' | ':' | '\u{2014}' | '\u{2013}') }

/// Where the first sentence ends, if that is known already.
fn cut(t: &[char], first: bool) -> Option<usize> {
    let mut clause = None;
    let mut i = 0;
    while i < t.len().min(LONGEST) {
        if t[i] == '\n' { return Some(i + 1); }
        let mut after = i + 1;
        if stops(t[i]) {
            while after < t.len() && (stops(t[after]) || closes(t[after])) { after += 1; }
            if after == t.len() { break; }
            if t[after].is_whitespace() {
                match ends(t, i, after) { Some(true) => return Some(after + 1), Some(false) => {} None => break }
            }
        } else if pauses(t[i]) && t.get(after).is_some_and(|c| c.is_whitespace()) {
            clause = Some(after + 1);
            if after >= if first { FIRST } else { LONG } { return clause; }
        }
        i = after;
    }
    (t.len() > LONGEST).then(|| clause.or_else(|| t[..LONGEST].iter().rposition(|c| c.is_whitespace()).map(|p| p + 1)).unwrap_or(LONGEST))
}

/// Whether the mark at `i` ends the sentence. `None` while only the next word can tell.
fn ends(t: &[char], i: usize, after: usize) -> Option<bool> {
    if t[i] != '.' { return Some(true); }
    let start = t[..i].iter().rposition(|c| c.is_whitespace() || matches!(c, '(' | '"' | '«' | '“' | '*')).map_or(0, |p| p + 1);
    let word: String = t[start..i].iter().flat_map(|c| c.to_lowercase()).collect();
    let next = t[after..].iter().find(|c| !c.is_whitespace());
    let listed = word.len() <= 3 && !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) && t[..start].iter().all(|c| c.is_whitespace());
    let initials = word.split('.').all(|p| p.chars().count() == 1 && p.chars().all(char::is_alphabetic));
    if listed || TITLES.contains(&word.as_str()) { return Some(false); }
    if NUMBERED.contains(&word.as_str()) { return next.map(|c| !c.is_numeric()); }
    // "at 5 p.m. The fan" ends, "the U.S. Army" and Arabic initials do not.
    if initials { return if t[start].is_lowercase() { next.map(|c| c.is_uppercase()) } else { Some(false) }; }
    if EITHER.contains(&word.as_str()) || t.get(i + 1) == Some(&'.') { return next.map(|c| !c.is_lowercase()); }
    Some(true)
}

/// Characters without a sound: pictures, marks for the writing direction, joiners.
fn silent(c: char) -> bool {
    matches!(c as u32, 0x1f000..=0x1faff | 0x2600..=0x27bf | 0x2b00..=0x2bff | 0x2300..=0x23ff | 0x2500..=0x25ff | 0xfe00..=0xfe0f | 0xe0000..=0xe007f
        | 0x200b | 0x200d..=0x200f | 0x202a..=0x202e | 0x2060..=0x2069 | 0x20e3 | 0xfeff | 0xfffd | 0x640 | 0x61c)
}

/// Takes everything out that is written but not said. `None` when nothing is left.
fn clean(raw: &[char], before: usize, line_start: bool) -> Option<Sentence> {
    let mut out: Vec<(char, usize)> = Vec::with_capacity(raw.len() + 1);
    let mut i = 0;
    let at = |i: usize| raw.get(i).copied().unwrap_or('\n');
    if line_start {
        while at(i) == ' ' || at(i) == '>' { i += 1; }
        let mark = i;
        while at(i) == '#' { i += 1; }
        if i == mark && matches!(at(i), '-' | '*' | '+' | '•') { i += 1; }
        if i > mark && at(i) != ' ' { i = mark; }
        if at(i + 1) == '[' && matches!(at(i + 2), ' ' | 'x' | 'X') && at(i + 3) == ']' { i += 4; }
    }
    // Where to go on after the visible part of a link.
    let mut jump = None;
    while i < raw.len() {
        if let Some((from, to)) = jump && i >= from { jump = None; i = to; continue; }
        let (c, reached) = (raw[i], before + i + 1);
        let previous = out.last().map_or(' ', |l| l.0);
        if let Some((host, end)) = address(&raw[i..]) && !previous.is_alphanumeric() {
            out.extend(raw[i + host.0..i + host.1].iter().enumerate().map(|(n, c)| (*c, reached + host.0 + n)));
            i += end;
            continue;
        }
        let spoken = match c {
            '[' => {
                let close = raw[i..].iter().position(|c| *c == ']').map(|p| i + p);
                if let Some(close) = close && at(close + 1) == '(' && let Some(end) = raw[close..].iter().position(|c| *c == ')') { jump = Some((close, close + end + 1)); }
                None
            }
            '!' if at(i + 1) == '[' => None,
            '<' if at(i + 1).is_alphabetic() || matches!(at(i + 1), '/' | '|') => {
                if let Some(end) = raw[i..].iter().take(60).position(|c| *c == '>') { i += end; }
                None
            }
            '*' if (at(i + 1) == ' ' && previous == ' ') || (at(i + 1).is_numeric() && previous.is_numeric()) => Some('×'),
            '_' if previous.is_alphanumeric() && at(i + 1).is_alphanumeric() => Some(' '),
            '#' if at(i + 1).is_numeric() => Some(c),
            ']' | '*' | '_' | '#' | '`' | '~' => None,
            '\\' | '^' | '{' | '}' => Some(' '),
            '|' | '\u{2190}'..='\u{21ff}' => Some(','),
            // A dash between words is a pause. The voice reads some of them as a word.
            '\u{2013}' | '\u{2014}' if !previous.is_numeric() => Some(','),
            _ if silent(c) => None,
            _ if c.is_whitespace() || c.is_control() => Some(' '),
            _ => Some(c),
        };
        i += 1;
        match spoken {
            Some(' ') if previous == ' ' => {}
            Some(',') if c != ',' => {
                while out.last().is_some_and(|l| l.0 == ' ') { out.pop(); }
                if out.last().is_some_and(|l| l.0.is_alphanumeric()) {
                    out.push((',', reached));
                    if !at(i).is_whitespace() { out.push((' ', reached)); }
                }
            }
            Some(s) => out.push((s, reached)),
            None => {}
        }
    }
    while out.last().is_some_and(|l| l.0 == ' ' || (l.0 == ',' && at(raw.len() - 1) != ' ')) { out.pop(); }
    if !out.iter().any(|(c, _)| c.is_alphanumeric()) { return None; }
    // A line without a full stop still ends for the ear.
    if out.last().is_some_and(|l| l.0.is_alphanumeric()) { out.push(('.', 0)); }
    if let Some(last) = out.last_mut() { last.1 = before + raw.len(); }
    let (text, map) = out.into_iter().unzip();
    Some(Sentence { text, map })
}

/// A web address at the start of `t`: the part worth saying, and its whole length.
fn address(t: &[char]) -> Option<((usize, usize), usize)> {
    let starts = |s: &str| t.len() > s.len() && s.chars().zip(t).all(|(a, b)| a == b.to_ascii_lowercase());
    let mut from = ["https://", "http://", "www."].iter().find(|s| starts(s))?.len();
    if from > 4 && t[from..].iter().take(4).collect::<String>().eq_ignore_ascii_case("www.") { from += 4; }
    let mut end = t.iter().position(|c| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"' | '،' | '؛' | '؟' | '|' | '*' | '`')).unwrap_or(t.len());
    while end > from && matches!(t[end - 1], '.' | ',' | ';' | ':' | '!' | '?') { end -= 1; }
    let host = t[from..end].iter().position(|c| matches!(c, '/' | '?' | '#' | ':')).map_or(end, |p| from + p);
    (host > from).then_some(((from, host), end))
}

/// Lower case, without marks above letters and punctuation, with the letters that Arabic writers use for one another made equal.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            '\u{064b}'..='\u{0652}' | '\u{0670}' | '\u{0640}' | '\'' | '\u{2019}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ى' => out.push('ي'),
            'ة' => out.push('ه'),
            c if c.is_alphanumeric() => out.push(c),
            _ => if !out.ends_with(' ') { out.push(' '); }
        }
    }
    out.trim().into()
}

/// How far the voice goes back for the beginning of the words that belong together.
const NEAR: usize = 40;

/// Where the voice goes on after it was interrupted at this character: with the part of the sentence that was cut off, or with the word when that part is long.
pub fn back(text: &[char], at: usize) -> usize {
    if !text[at..].iter().any(|c| c.is_alphanumeric()) { return at; }
    let mut words = (at.saturating_sub(NEAR)..=at).rev().filter(|i| *i == 0 || text[i - 1].is_whitespace());
    let begins = |i: &usize| text[..*i].iter().rev().find(|c| !c.is_whitespace() && !closes(**c)).is_none_or(|c| stops(*c) || pauses(*c));
    words.clone().find(begins).or_else(|| words.next()).unwrap_or(at)
}

/// How far the end of the heard words may lie from the place where the voice fell silent. That place is only an estimate.
const BEHIND: usize = 14;
/// Characters of the answer after that place that are worth a look.
pub const AHEAD: usize = 24;

/// Whether these words are the last ones of the computer's own voice, as a microphone hears them: here and there a letter is wrong,
/// and they end where the voice did. `next` is how the answer would have gone on.
pub fn echo(heard: &str, said: &str, next: &str) -> bool {
    let (heard, said) = (plain(heard), plain(said));
    let (length, end) = (heard.chars().count(), said.chars().count());
    if length == 0 || end == 0 { return false; }
    // Words count as a whole, so the spaces around them belong to the comparison.
    let pattern: Vec<char> = format!(" {heard} ").chars().collect();
    let gap = if next.starts_with(char::is_alphanumeric) { "" } else { " " };
    let from = end.saturating_sub(length + length / 3 + BEHIND);
    let text: Vec<char> = format!(" {said}{gap}{} ", plain(next)).chars().skip(from).collect();
    let wrong = length / 5;
    // The usual table of changes between two texts, where the shorter one may begin and end anywhere in the longer one.
    let mut row: Vec<usize> = (0..=pattern.len()).collect();
    for (at, c) in text.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], 0);
        for (i, p) in pattern.iter().enumerate() {
            let best = (corner + (p != c) as usize).min(row[i] + 1).min(row[i + 1] + 1);
            corner = std::mem::replace(&mut row[i + 1], best);
        }
        // One for the space in front, one for that behind.
        if row[pattern.len()] <= wrong && from + at + BEHIND >= end { return true; }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_goes_on_with_words_that_belong_together() {
        for (text, rest) in [
            ("The folder is open. There are thr|ee pictures in it.", "There are three pictures in it."),
            ("The folder is open, |and there are three pictures in it.", "and there are three pictures in it."),
            ("Al|l done.", "All done."),
            ("There are three pictures in the folder that you have o|pened this morning.", "opened this morning."),
            ("All done.|", ""), ("All done|.", "."), ("All done. |", ""),
            ("المجلد مفتوح، وفيه ثلاث ص|ور.", "وفيه ثلاث صور."),
        ] {
            let at = text.chars().position(|c| c == '|').unwrap();
            let whole: Vec<char> = text.chars().filter(|c| *c != '|').collect();
            assert_eq!(whole[back(&whole, at)..].iter().collect::<String>(), rest, "{text}");
        }
    }

    #[test]
    fn the_own_voice_is_known_by_its_last_words() {
        let said = "I found Firefox and Chrome on it. Okay, I've stopped,";
        let next = " and nothing is running.";
        for heard in ["Okay, I've stopped.", "okay ive stopped", "Okay, I have stopped.", "I've stopped, and", "stopped", "I stopped and nothing.", "on it. Okay, I've stopped"] { assert!(echo(heard, said, next), "{heard}"); }
        for heard in ["", "Stop.", "Chrome.", "Firefox", "Open the browser", "Okay, I've stopped. Now open the browser and the mail.", "on", "running it", "top"] { assert!(!echo(heard, said, next), "{heard}"); }
        // The place is an estimate, and it can be in the middle of a word.
        assert!(echo("I'll delete it now", "Good. I'll delete i", "t now, one moment."));
        assert!(echo("سأحذف الملف الآن.", "حسنا، سأحذف الملف", " الآن. لحظة من فضلك."));
        assert!(!echo("نعم", "هل أحذف الملف", " الآن؟"));
        assert!(!echo("Yes", "It was yesterday", " at noon."));
        assert!(!echo("anything", "", ""));
    }

    fn all(text: &str) -> Vec<String> { Splitter::default().push(text, true).into_iter().map(|s| s.text.trim().to_owned()).collect() }

    /// The answer arrives in pieces of `size` characters.
    fn pieces(text: &str, size: usize) -> Vec<Sentence> {
        let (chars, mut splitter) = (text.chars().collect::<Vec<_>>(), Splitter::default());
        let mut found: Vec<Sentence> = chars.chunks(size).flat_map(|c| splitter.push(&c.iter().collect::<String>(), false)).collect();
        found.extend(splitter.push("", true));
        found
    }

    #[test]
    fn numbers_addresses_and_abbreviations_do_not_end_a_sentence() {
        assert_eq!(all("The processor is at 63.5 degrees. Dr. Patel wrote report.txt at 5 p.m. The fan runs."),
            ["The processor is at 63.5 degrees.", "Dr. Patel wrote report.txt at 5 p.m.", "The fan runs."]);
        assert_eq!(all("Your address is 192.168.1.20 now. See docs.example.org for more, e.g. the first page. It is No. 5 of 7."),
            ["Your address is 192.168.1.20 now.", "See docs.example.org for more, e.g. the first page.", "It is No. 5 of 7."]);
        assert_eq!(all("No. I did not do it. Wait... what? Yes!"), ["No.", "I did not do it.", "Wait... what?", "Yes!"]);
        assert_eq!(all("Files, folders, etc. are gone. The U.S. Army etc. The end."), ["Files, folders, etc. are gone.", "The U.S. Army etc.", "The end."]);
    }

    #[test]
    fn arabic_sentences_are_split_at_their_own_marks() {
        assert_eq!(all("درجة حرارة المعالج 63.5 درجة. هل أغلق المتصفح؟ نعم، أغلقته!"), ["درجة حرارة المعالج 63.5 درجة.", "هل أغلق المتصفح؟", "نعم، أغلقته!"]);
        assert_eq!(all("كتبه د. سامي و أ.د. ليلى. انتهى"), ["كتبه د. سامي و أ.د. ليلى.", "انتهى."]);
        assert_eq!(all("افتح ويكيبيديا https://ar.wikipedia.org/wiki/x، ثم اقرأ."), ["افتح ويكيبيديا ar.wikipedia.org، ثم اقرأ."]);
    }

    #[test]
    fn what_cannot_be_said_is_left_out() {
        assert_eq!(all("## Result\n- **Disk**: 120 GB free ✅\n- `my_file.txt` [here](https://a.b/c?d=1) 🎉\n1. Open it"),
            ["Result.", "Disk: 120 GB free.", "my file.txt here.", "1. Open it."]);
        assert_eq!(all("Run this:\n```sh\nrm -rf /tmp/x. Then y.\n```\nDone."), ["Run this:", "Done."]);
        assert_eq!(all("| Name | Size |\n|---|---|\n| a | 5 MB |"), ["Name, Size.", "a, 5 MB."]);
        assert_eq!(all("[excited] <whisper>hello</whisper> <|speaker:1|> there\u{200f} \u{1f600}"), ["excited hello there."]);
        assert_eq!(all("Go to https://www.example.org/a/b?c=d. It\u{2014}well\u{2014}works."), ["Go to example.org.", "It, well, works."]);
        assert_eq!(all("So 2*3 = 6, 4 * 5 = 20, and *all* **7** fit."), ["So 2×3 = 6, 4 × 5 = 20, and all 7 fit."]);
        assert!(all("--- \n *** \n 🎉 \n").is_empty());
    }

    #[test]
    fn the_same_sentences_come_out_however_the_text_arrives() {
        let text = "I closed it, e.g. the browser at https://example.org/x. Dr. Lee said: \"It is 63.5 degrees.\" ثم أغلقت المتصفح. هل تريد المزيد؟\n```\ncode. here\n```\n- one\n- two";
        let whole = pieces(text, text.chars().count());
        for size in [1, 2, 3, 7, 20] { assert_eq!(pieces(text, size), whole, "in pieces of {size}"); }
        assert_eq!(whole.len(), 6);
    }

    #[test]
    fn the_first_sentence_is_there_before_the_second_is_written() {
        let mut s = Splitter::default();
        assert!(s.push("It is 63", false).is_empty());
        assert!(s.push(".5 degrees.", false).is_empty());
        assert_eq!(s.push(" The", false).len(), 1);
        let mut s = Splitter::default();
        let long = "I looked at all the programs that are running on this computer right now, and";
        assert_eq!(s.push(long, false)[0].text, "I looked at all the programs that are running on this computer right now,");
        let mut s = Splitter::default();
        assert!(s.push("Let me look.", false).is_empty());
        assert_eq!(s.settle()[0].text, "Let me look.");
        assert!(s.push(" It is", false).is_empty() && s.settle().is_empty());
        assert_eq!(s.push(" warm", true)[0].map.last(), Some(&23));
    }

    #[test]
    fn every_spoken_character_knows_its_place_in_the_answer() {
        let answer = "**Hi** there 🎉. See [the page](https://a.b/c) now! نعم.";
        let found = Splitter::default().push(answer, true);
        let original: Vec<char> = answer.chars().collect();
        for s in &found {
            assert_eq!(s.text.chars().count(), s.map.len());
            assert!(s.map.is_sorted(), "{:?}", s.map);
            for (c, reached) in s.text.chars().zip(&s.map) { if c.is_alphanumeric() { assert_eq!(c, original[reached - 1]); } }
        }
        assert_eq!(found.last().unwrap().map.last(), Some(&original.len()));
        assert_eq!(found[1].map[4], 22);
    }

    #[test]
    fn a_text_without_any_mark_is_still_read() {
        let found = pieces(&"word ".repeat(300), 9);
        assert!(found.len() >= 3 && found.iter().all(|s| s.text.chars().count() <= LONGEST + 10));
        assert!(pieces(&"x".repeat(1000), 50).len() >= 2);
        for text in ["word ".repeat(2000), "word ".repeat(2000) + ". Done.", "x".repeat(5000)] {
            let whole = pieces(&text, text.len());
            assert!(whole.iter().all(|s| s.text.chars().count() <= LONGEST + 1));
            assert_eq!(whole, pieces(&text, 7));
        }
    }

    #[test]
    fn a_pause_of_the_model_inside_a_number_or_after_a_title_is_not_an_end() {
        for (begin, rest, whole) in [("The disk has 63.", "5 GB left.", "The disk has 63.5 GB left."), ("I wrote to Dr.", " Patel.", "I wrote to Dr. Patel."), ("It is No.", " 5.", "It is No. 5.")] {
            let mut s = Splitter::default();
            assert!(s.push(begin, false).is_empty() && s.settle().is_empty(), "{begin}");
            assert_eq!(s.push(rest, true)[0].text, whole);
        }
    }
}
