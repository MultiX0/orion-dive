//! Which character of an answer is heard at which moment of its sound.

use crate::text::Sentence;

/// Weight that a usual voice speaks in a second. A Latin letter weighs one.
pub const USUAL: f64 = 16.0;

struct Word {
    /// Weight of everything before it.
    begin: f64,
    /// Characters of the answer that are reached with it.
    reached: usize,
    plain: String,
}

/// Known moments come from the provider, everything between them from the length of the text.
pub struct Pace {
    words: Vec<Word>,
    weight: f64,
    /// Weight at the end of each sentence whose sound is not complete yet.
    open: std::collections::VecDeque<f64>,
    /// Seconds and weight, both growing.
    known: Vec<(f64, f64)>,
    /// First word that the provider has not timed.
    next: usize,
    speed: f64,
}

impl Pace {
    pub fn new(speed: f64) -> Self { Self { words: Vec::new(), weight: 0.0, open: Default::default(), known: vec![(0.0, 0.0)], next: 0, speed } }

    pub fn add(&mut self, sentence: &Sentence) {
        let (mut word, mut begin, mut last) = (String::new(), self.weight, 0);
        let chars: Vec<char> = sentence.text.chars().collect();
        for (i, (c, reached)) in chars.iter().zip(&sentence.map).enumerate() {
            let inside = i > 0 && i + 1 < chars.len() && chars[i - 1].is_numeric() && chars[i + 1].is_numeric();
            self.weight += weight(*c, inside);
            if c.is_whitespace() {
                if !word.is_empty() { self.words.push(Word { begin, reached: last, plain: plain(&word) }); }
                word.clear();
                begin = self.weight;
            } else { word.push(*c); last = *reached; }
        }
        if !word.is_empty() { self.words.push(Word { begin, reached: last, plain: plain(&word) }); }
        self.open.push_back(self.weight);
    }

    /// The provider says when a word begins. Words that it reads differently, such as numbers, are passed over.
    pub fn word(&mut self, text: &str, second: f64) {
        let text = plain(text);
        let near = self.words[self.next.min(self.words.len())..].iter().take(12).position(|w| !text.is_empty() && w.plain == text);
        if let Some(i) = near.map(|n| self.next + n) { self.next = i + 1; self.mark(second, self.words[i].begin); }
    }

    /// The sound of the oldest open sentences is complete and ends here.
    pub fn sentences(&mut self, count: usize, second: f64) { if let Some(weight) = self.open.drain(..count.min(self.open.len())).last() { self.mark(second, weight); } }

    /// So does the sound of the whole text.
    pub fn finish(&mut self, second: f64) { self.open.clear(); self.mark(second, self.weight); }

    fn mark(&mut self, second: f64, weight: f64) { if self.known.last().is_none_or(|k| k.0 < second && k.1 < weight) { self.known.push((second, weight)); } }

    /// Characters of the answer that have been heard at this moment. The word that has just begun counts.
    pub fn reached(&self, second: f64) -> usize {
        let after = self.known.partition_point(|k| k.0 <= second).max(1);
        let from = self.known[after - 1];
        let weight = match self.known.get(after) {
            Some(to) => from.1 + (to.1 - from.1) * (second - from.0) / (to.0 - from.0),
            None => from.1 + (second - from.0).max(0.0) * self.speed,
        };
        self.words[..self.words.partition_point(|w| w.begin <= weight + 1e-6)].last().map_or(0, |w| w.reached)
    }

    /// Weight per second, once the length of the sound is known and says something.
    pub fn speed(&self) -> Option<f64> { self.known.last().filter(|k| k.0 > 1.5 && self.open.is_empty()).map(|k| k.1 / k.0) }
}

fn plain(word: &str) -> String { word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// How long a character takes. Arabic is written without its short vowels, a digit is a whole word.
fn weight(c: char, between_digits: bool) -> f64 {
    match c {
        _ if between_digits && !c.is_numeric() => 5.0,
        '\u{64b}'..='\u{65f}' | '\u{670}' => 0.0,
        '\u{600}'..='\u{6ff}' if c.is_alphabetic() => 1.35,
        '.' | '!' | '?' | '؟' | '…' | '。' => 6.0,
        ',' | '،' | ';' | '؛' | ':' => 3.0,
        '%' | '°' | '$' | '€' | '&' | '+' | '=' | '×' => 5.0,
        // One character is a syllable or a word there.
        '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' => 3.0,
        _ if c.is_numeric() => 3.5,
        _ if c.is_alphabetic() => 1.0,
        _ => 0.6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Splitter;

    fn pace(text: &str) -> Pace {
        let mut p = Pace::new(USUAL);
        for s in Splitter::default().push(text, true) { p.add(&s); }
        p
    }

    #[test]
    fn the_estimate_starts_with_the_first_word_and_ends_with_the_last() {
        let text = "It is 63.5 degrees. The fan runs, and the disk is quiet.";
        let mut p = pace(text);
        assert_eq!(p.reached(0.0), 2);
        let rough = p.reached(2.0);
        assert!((10..40).contains(&rough), "{rough}");
        p.finish(4.0);
        assert_eq!(p.reached(4.0), text.len());
        assert_eq!(p.reached(9.0), text.len());
        assert!((0..80).map(|t| p.reached(t as f64 * 0.05)).is_sorted());
        assert!((p.speed().unwrap() - p.weight / 4.0).abs() < 1e-9);
    }

    #[test]
    fn times_of_the_provider_win_and_numbers_are_filled_in() {
        let text = "It is 63.5 degrees now.";
        let mut p = pace(text);
        for (word, at) in [("It", 0.1), ("is", 0.3), ("sixty", 0.5), ("three", 0.7), ("point", 0.9), ("five", 1.1), ("degrees", 1.4), ("now", 1.9)] { p.word(word, at); }
        p.finish(2.3);
        assert_eq!([0.2, 0.35, 0.75, 1.39, 1.41, 1.95].map(|t| p.reached(t)), [2, 5, 10, 10, 18, text.len()]);
    }

    #[test]
    fn a_finished_sentence_corrects_the_estimate_for_the_next() {
        let mut p = pace("One two three four. Five six seven eight.");
        p.sentences(1, 5.0);
        // The space after the sentence belongs to it.
        assert_eq!(p.reached(4.9), 20);
        assert_eq!(p.reached(5.05), 24);
    }

    #[test]
    fn the_estimate_is_close_to_a_real_voice_in_both_languages() {
        // Measured lengths of real sentences of the default voice.
        for (text, seconds) in [("The processor is at 63.5 degrees and the fan is running. I closed the browser because it used four gigabytes of memory. Do you want me to delete the folder called Old?", 10.7),
            ("درجة حرارة المعالج ثلاث وستون درجة، والمروحة تعمل. أغلقت المتصفح لأنه كان يستخدم أربعة غيغابايت من الذاكرة. هل تريد أن أحذف المجلد القديم؟", 12.0)] {
            let p = pace(text);
            assert!((p.weight / USUAL / seconds - 1.0).abs() < 0.12, "{:.1} s instead of {seconds}", p.weight / USUAL);
        }
    }
}
