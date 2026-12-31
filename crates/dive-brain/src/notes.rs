//! Sentences that are worth knowing next time. See docs/MEMORY.md.

use dive_proto::{By, NoNote, Note};
use serde::{Deserialize, Serialize};

use crate::{diary::when, fold::fold, job::cut, judge::one_line};

pub const MOST: usize = 80;
/// In letters.
pub const LONGEST: usize = 300;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// The highest number that a note has had. None is given twice, or whoever deletes one that is gone already would hit another one.
    last: u64,
    pub notes: Vec<Note>,
}

/// In one line, as it is kept.
pub fn sentence(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ") }

impl Notes {
    /// Writes a note, in the place of number `n` when that one is still there. The same sentence is not written twice.
    pub fn write(&mut self, n: Option<u64>, text: &str, by: By, at: u64) -> Result<Note, NoNote> {
        let text = sentence(text);
        if text.chars().count() > LONGEST { return Err(NoNote::Long); }
        let same = |o: &Note| fold(&o.text) == fold(&text) && !fold(&text).is_empty();
        if let Some(o) = self.notes.iter_mut().find(|o| Some(o.n) != n && same(o)) {
            // What the user says as well is theirs from now on.
            if by == By::User { o.by = by; }
            let there = o.clone();
            // The one that was to be changed says nothing of its own any more.
            if let Some(n) = n { self.delete(n); }
            return Ok(there);
        }
        if let Some(o) = self.notes.iter_mut().find(|o| Some(o.n) == n) { (o.text, o.by, o.at) = (text, by, at); return Ok(o.clone()); }
        if self.notes.len() >= MOST { return Err(NoNote::Full); }
        self.last = self.notes.iter().map(|o| o.n).fold(self.last, u64::max) + 1;
        let new = Note { n: self.last, at, text, by };
        self.notes.push(new.clone());
        Ok(new)
    }

    pub fn delete(&mut self, n: u64) -> bool { let count = self.notes.len(); self.notes.retain(|o| o.n != n); self.notes.len() < count }
}

/// A note as the model reads it. The file can have been changed by hand.
fn told(o: &Note, now: u64) -> String { format!("#{} ({}, by {}): {}", o.n, when(o.at, now), if o.by == By::User { "the user" } else { "you" }, cut(&one_line(&o.text), LONGEST)) }

/// All of them for the beginning of a conversation, or nothing.
pub fn all(notes: &[Note], now: u64) -> String { if notes.is_empty() { String::new() } else { format!("Notes:\n{}\n", notes.iter().rev().take(MOST).rev().map(|o| format!("- {}", told(o, now))).collect::<Vec<_>>().join("\n")) } }

/// What has changed since a conversation was told the notes. `None` when nothing has.
pub fn changes(old: &[Note], new: &[Note], now: u64) -> Option<String> {
    let mut all: Vec<String> = old.iter().filter(|o| !new.iter().any(|n| n.n == o.n)).map(|o| format!("- #{} is deleted and counts no more", o.n)).collect();
    all.extend(new.iter().filter(|n| !old.iter().any(|o| o.n == n.n && o.text == n.text)).map(|n| format!("- {}", told(n, now))));
    (!all.is_empty()).then(|| all.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_has_its_number_for_itself() {
        let mut n = Notes::default();
        let mut write = |old, text: &str, by, at| n.write(old, text, by, at).map(|o| o.n);
        assert_eq!((write(None, "Invoices are in D:\\Office", By::Orion, 5), write(None, "The big screen is\nthe projector", By::User, 6)), (Ok(1), Ok(2)));
        assert_eq!(n.notes[1].text, "The big screen is the projector");
        assert!(n.delete(2) && !n.delete(2));
        let mut write = |old, text: &str, by, at| n.write(old, text, by, at).map(|o| o.n);
        assert_eq!(write(None, "Mails to Sami in Arabic", By::Orion, 7), Ok(3));
        // One that is changed keeps its number, and one that is gone gets a new one.
        assert_eq!((write(Some(1), "Invoices are in E:\\Office", By::User, 8), write(Some(2), "The big screen is the television", By::User, 9)), (Ok(1), Ok(4)));
        assert_eq!(n.notes.iter().map(|o| (o.n, o.at, o.by)).collect::<Vec<_>>(), [(1, 8, By::User), (3, 7, By::Orion), (4, 9, By::User)]);
    }

    #[test]
    fn the_same_sentence_is_there_once() {
        let mut n = Notes::default();
        n.write(None, "اكتب لأخي بالعربية", By::Orion, 5).unwrap();
        let there = n.write(None, "اكتب لاخي بالعربيه.", By::User, 6).unwrap();
        assert_eq!((there.n, there.by, n.notes.len(), n.notes[0].by), (1, By::User, 1, By::User));
        n.write(None, "Another one", By::Orion, 7).unwrap();
        // The second one now says the same as the first.
        assert_eq!((n.write(Some(2), "اكتب لأخي بالعربية", By::Orion, 8).unwrap().n, n.notes.len()), (1, 1));
    }

    #[test]
    fn there_is_only_so_much_room() {
        let mut n = Notes::default();
        assert_eq!(n.write(None, &"x".repeat(301), By::User, 1), Err(NoNote::Long));
        assert_eq!(n.write(None, &"ي".repeat(300), By::User, 1).unwrap().n, 1);
        for i in 1..MOST { n.write(None, &format!("Note {i}"), By::User, 1).unwrap(); }
        assert_eq!((n.write(None, "One more", By::User, 1), n.write(Some(1), "Another one here", By::User, 1).unwrap().n, n.notes.len()), (Err(NoNote::Full), 1, MOST));
    }

    #[test]
    fn a_conversation_hears_only_what_is_new() {
        let note = |n, text: &str| Note { n, at: 1_798_550_711_000, text: text.into(), by: By::User };
        let old = [note(1, "a"), note(2, "b"), note(3, "c")];
        assert_eq!(changes(&old, &old, 1_798_550_711_000), None);
        let t = changes(&old, &[note(1, "a"), note(3, "d"), note(4, "e")], 1_798_550_711_000).unwrap();
        assert!(t.contains("#2 is deleted") && t.contains("by the user): d") && t.contains("#4 (today") && !t.contains(": a"), "{t}");
    }
}
