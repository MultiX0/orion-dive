//! Finds passwords, codes and card numbers in what a person says or types, before anything of it is written down. See "What is never kept" in
//! docs/MEMORY.md.
//!
//! This hides rather too much than too little. The conversation itself still has the words, only the files do not.

use std::{collections::HashMap, hash::{DefaultHasher, Hash, Hasher}, ops::Range};

use serde_json::Value;

use crate::{fold::fold, secrets};

const HIDDEN: &str = "[hidden]";

/// Words for a password, after `fold`. Arabic ones also stand in the middle of a longer word, with "the" before them or "my" behind them.
const PASSWORDS: &[&str] = &["password", "passwords", "passcode", "passphrase", "pwd", "pin", "pincode", "cvv", "cvv2", "cvc", "secret", "passwort", "kennwort", "contraseña", "parola", "şifre", "şifrem", "senha", "wachtwoord", "пароль", "密码", "パスワード"];
const ARABIC: &[&str] = &["باسورد", "باسوورد", "پاسورد", "بسورد"];
const PAIRS: &[(&str, &str)] = &[
    ("pass", "word"), ("pass", "code"), ("pin", "code"), ("pin", "number"), ("security", "code"), ("access", "code"), ("login", "code"), ("unlock", "code"), ("entry", "code"), ("door", "code"), ("backup", "code"), ("recovery", "code"),
    ("recovery", "phrase"), ("seed", "phrase"), ("secret", "key"), ("private", "key"), ("api", "key"), ("access", "key"), ("license", "key"), ("licence", "key"), ("product", "key"), ("access", "token"), ("api", "token"),
    ("كلمه", "سر"), ("كلمه", "السر"), ("كلمه", "سري"), ("كلمه", "مرور"), ("كلمه", "المرور"), ("كلمه", "مروري"), ("كلمه", "الدخول"), ("رقم", "سري"), ("الرقم", "السري"), ("رقمي", "السري"), ("رمز", "سري"), ("الرمز", "السري"), ("رمزي", "السري"),
    ("رمز", "الدخول"), ("رمز", "المرور"), ("رمز", "القفل"), ("رمز", "الامان"), ("المفتاح", "السري"), ("مفتاح", "سري"), ("بن", "كود"), ("باس", "وورد"), ("mot", "de"),
];
/// Words for a code that is good once. Only digits count beside them, because a code is many other things as well.
const CODES: &[&str] = &["code", "codes", "otp", "2fa", "verification", "tan", "رمز", "الرمز", "كود", "الكود", "التحقق"];
const NO_CODE: &[&str] = &["error", "exit", "status", "zip", "postal", "area", "country", "source", "qr", "bar", "http", "return", "response", "product", "dress", "building", "البريدي", "بريدي", "الخطا", "خطا"];

/// Between the word and its value.
const IS: &[&str] = &["is", "are", "was", "equals", "ist", "es", "est", "هو", "هي", "يكون", "بيكون", "صار", "صارت"];
const TO: &[&str] = &["to", "into", "الي", "لـ", "علي"];
const CHANGES: &[&str] = &["change", "changed", "set", "reset", "update", "updated", "make", "switch", "turn", "غير", "غيري", "غيرت", "بدل", "خلي", "خليت", "حط", "اجعل", "حول"];
/// What comes after that and is no value.
const NO_VALUE: &[&str] = &[
    "not", "wrong", "right", "correct", "incorrect", "in", "on", "at", "under", "behind", "stored", "saved", "written", "needed", "required", "asked", "empty", "too", "still", "there", "here", "ready", "invalid", "expired", "weak", "strong", "long", "gone",
    "missing", "unknown", "never", "no", "what", "where", "safe", "secure", "good", "bad", "old", "being", "used", "for", "the", "a", "an", "my", "something", "only", "also", "just", "already", "again", "called", "كل", "غلط", "صح", "خطا", "في", "علي", "مش", "مو",
    "ليس", "ليست", "ضعيف", "ضعيفه", "قوي", "قويه", "محفوظ", "محفوظه", "مكتوب", "مكتوبه", "فين", "وين",
];
/// Ordinary words right behind the word itself: "the password manager", "كلمة السر تبعت الواي فاي".
const FOLLOWS: &[&str] = &[
    "manager", "managers", "field", "fields", "box", "prompt", "dialog", "window", "screen", "file", "files", "folder", "page", "reset", "change", "generator", "protection", "protected", "settings", "option", "options", "hint", "policy", "list", "entry", "app", "code",
    "for", "of", "to", "in", "on", "at", "from", "by", "with", "and", "or", "but", "that", "which", "who", "is", "was", "are", "has", "does", "did", "again", "now", "please", "first", "then", "there", "here", "the", "this", "these", "it", "my", "a", "i", "you", "we", "he", "she",
    "they", "when", "before", "after", "so", "if", "as", "into", "santa", "tab", "tabs", "message", "not", "correctly", "twice", "once", "every", "anywhere", "ever", "yet", "too", "works", "work", "حق", "تبع", "تاع", "بتاع", "تبعت", "تاعت", "بتاعت", "تبعي", "تبعتي", "في", "علي", "من", "الي", "عن", "عشان", "مش",
    "مو", "غلط", "صح", "الخاص", "الخاصه", "مال", "او", "ثم", "بعدين", "هو", "هي", "اللي", "الي", "التي", "الذي", "لو", "اذا", "كل", "مره", "الان", "رجاء", "ابدا", "لا", "ما",
];
const BETWEEN: &[&str] = &["new", "old", "current", "first", "الجديد", "الجديده", "القديم", "القديمه", "الحالي", "الحاليه", "حقي", "تبعي", "تبعتي"];
/// "What is my password" has no value before the "is".
const ASKS: &[&str] = &["what", "whats", "which", "where", "who", "how", "this", "that", "it", "here", "there", "when", "why", "something", "one", "ما", "شو", "ايش", "وين", "فين", "كيف", "هذا", "هذه", "هاي", "هاد", "وهذا"];
/// A new sentence after a comma.
const GOES_ON: &[&str] = &["and", "then", "so", "please", "now", "but", "open", "log", "go", "use", "type", "enter", "sign", "start", "ثم", "بعدين", "وبعدين", "رجاء", "الان", "افتح", "ادخل", "سجل", "استخدم"];
const DIGITS: &[&str] = &["zero", "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "صفر", "واحد", "اثنين", "اتنين", "ثنين", "ثلاثه", "تلاته", "اربعه", "خمسه", "سته", "سبعه", "ثمانيه", "تمانيه", "تسعه"];

/// A word and where it stands, without the signs around it.
struct Word { at: Range<usize>, fold: String }

fn digit(c: char) -> Option<u32> { match c { '٠'..='٩' => Some(c as u32 - '٠' as u32), '۰'..='۹' => Some(c as u32 - '۰' as u32), c => c.to_digit(10) } }

/// The sentences with their words. A point inside of a word, as in a file name, ends nothing.
fn sentences(text: &str) -> Vec<Vec<Word>> {
    let (mut all, mut words, mut start) = (Vec::new(), Vec::new(), None);
    let close = |from: Option<usize>, to: usize, words: &mut Vec<Word>| -> bool {
        let Some(from) = from else { return false };
        let raw = &text[from..to];
        let ends = raw.ends_with(['.', '!', '?', ';', '\u{61f}', '\u{61b}']);
        let around = |c: char| matches!(c, '"' | '\'' | '(' | ')' | ',' | ';' | '.' | '?' | '«' | '»' | '“' | '”' | '‘' | '’' | '`' | '\u{60c}' | '\u{61f}' | '\u{61b}' | ':' | '=');
        let core = raw.trim_matches(around);
        // A sign at the end can belong to a password, so it goes with it.
        if !core.is_empty() { let a = from + raw.find(core).unwrap_or(0); words.push(Word { at: a..a + core.len(), fold: fold(core) }); }
        ends
    };
    for (i, c) in text.char_indices().chain([(text.len(), '\n')]) {
        if !c.is_whitespace() { start.get_or_insert(i); continue; }
        let ends = close(start.take(), i, &mut words);
        // "Password:" stands in a line of its own when somebody copies it out of a mail.
        let goes_on = i < text.len() && words.last().is_some_and(|w| text[w.at.end..].starts_with([':', '=']));
        if (ends || c == '\n' && !goes_on) && !words.is_empty() { all.push(std::mem::take(&mut words)); }
    }
    all
}

/// Looks like a password or a code, and not like a name of a file, an address, a time or a year.
fn like_a_value(raw: &str, digits: usize) -> bool {
    let count = |f: &dyn Fn(char) -> bool| raw.chars().filter(|c| f(*c)).count();
    let (numbers, letters) = (count(&|c| digit(c).is_some()), count(&|c| c.is_alphabetic()));
    let signs = count(&|c| "!@#$%^&*+=~".contains(c));
    if raw.contains(['/', '\\']) || raw.rsplit_once('.').is_some_and(|(a, e)| !a.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()) && e.chars().any(|c| c.is_ascii_alphabetic())) { return false; }
    if letters == 0 && numbers == 4 && signs == 0 && raw.chars().count() == 4 && (raw.starts_with("19") || raw.starts_with("20")) && digits > 3 { return false; }
    if letters == 0 && raw.contains(':') { return false; }
    raw.chars().count() >= 4 && letters > 0 && (numbers > 0 || signs > 0) || letters == 0 && numbers >= digits
}

/// The word at `i` stands for a password or a key, with so many words.
fn password(w: &[Word], i: usize) -> Option<usize> {
    let f = w[i].fold.as_str();
    let next = w.get(i + 1).map_or("", |n| n.fold.as_str());
    if PAIRS.contains(&(f, next)) || PAIRS.iter().any(|(a, b)| f.strip_prefix(['و', 'ب']) == Some(a) && next == *b) { return Some(if f == "mot" { 3 } else { 2 }); }
    (PASSWORDS.contains(&f) || ARABIC.iter().any(|a| f.contains(a))).then_some(1)
}

fn spoken(text: &str, w: &[Word], hide: &mut Vec<Range<usize>>) {
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.fold.as_str()));
    let raw = |i: usize| &text[w[i].at.clone()];
    // The signs around a word can belong to a password.
    let whole = |a: usize, b: usize| {
        let end = text[w[b].at.end..].find(char::is_whitespace).map_or(text.len(), |n| w[b].at.end + n);
        w[a].at.start..if b + 1 == w.len() { w[b].at.end + text[w[b].at.end..end].trim_end_matches(['.', '?', '\u{61f}', '"', '\'', ')', ',', ';']).len() } else { w[b].at.end }
    };
    // Everything up to the end of the sentence, or up to a comma after which something else begins.
    let rest = |from: usize| -> usize {
        let mut last = from;
        while last + 1 < w.len() && !(text[w[last].at.end..w[last + 1].at.start].contains([',', '\u{60c}']) && is(last + 1, GOES_ON)) { last += 1; }
        last
    };
    for i in 0..w.len() {
        let Some(long) = password(w, i) else { continue };
        let after = i + long;
        let short = matches!(w[i].fold.as_str(), "pin" | "cvv" | "cvv2" | "cvc" | "pincode") || w.get(i + 1).is_some_and(|n| n.fold == "code");
        // Everything in the sentence that looks like one.
        for n in 0..w.len() { if (n < i || n >= after) && like_a_value(raw(n), if short { 3 } else { 4 }) { hide.push(whole(n, n)); } }
        // Spoken one by one: "four seven one one", "4 7 1 1".
        let single = |n: usize| is(n, DIGITS) || w.get(n).is_some_and(|x| x.fold.chars().count() == 1 && x.fold.chars().all(|c| c.is_ascii_digit()));
        let mut n = after;
        while n < w.len() { let from = n; while single(n) { n += 1; } if n - from >= 3 { hide.push(whole(from, n - 1)); } n += 1; }
        // "The password for the router is ...", "password: ...", "change the password to ..."
        let colon = text[w[after - 1].at.end..].starts_with([':', '=']);
        let changes = (0..i).any(|n| is(n, CHANGES));
        let sign = if colon { Some(after) } else { (after..w.len()).find(|n| is(*n, IS) || changes && is(*n, TO) || text[w[*n].at.end..].starts_with([':', '='])).map(|n| n + 1) };
        if let Some(v) = sign.filter(|v| *v < w.len() && (colon || !is(*v, NO_VALUE))) { hide.push(whole(v, rest(v))); }
        // "with the password sunshine", and in Arabic no word stands between the two.
        let mut v = after;
        while is(v, BETWEEN) { v += 1; }
        let arabic = w[i].fold.starts_with(|c: char| ('\u{600}'..='\u{6ff}').contains(&c));
        let named = arabic || i > 1 && is(i - 2, &["user", "username", "account", "login"]) || i > 0 && is(i - 1, &["the", "my", "this", "with", "use", "our", "his", "her", "password", "their", "your", "new"]);
        let grammar = |x: &str| FOLLOWS.contains(&x) || NO_VALUE.contains(&x) || IS.contains(&x) || arabic && (x.starts_with("لل") || x.starts_with('و') && x.chars().count() > 3);
        if v < w.len() && sign.is_none() && named && !grammar(&w[v].fold) && !w[v].fold.is_empty() { hide.push(whole(v, if arabic { rest(v) } else { v })); }
        // "sunshine is my password", "take sunshine as the password"
        let mut b = i;
        while b > 0 && is(b - 1, &["my", "the", "our", "your", "a", "his", "her", "new"]) { b -= 1; }
        if b >= 2 && (is(b - 1, IS) || is(b - 1, &["as"])) && !is(b - 2, ASKS) && password(w, b - 2).is_none() { hide.push(whole(b - 2, b - 2)); }
    }
    for i in 0..w.len() {
        if !is(i, CODES) || password(w, i).is_some() || i > 0 && (is(i - 1, NO_CODE) || password(w, i - 1).is_some()) || is(i + 1, NO_CODE) { continue; }
        for n in i.saturating_sub(5)..(i + 9).min(w.len()) {
            let number: String = raw(n).trim_start_matches("G-").chars().filter(|c| *c != '-').collect();
            let digits = number.chars().filter(|c| digit(*c).is_some()).count();
            let pure = digits == number.chars().count();
            let pair = pure && digits == 3 && w.get(n + 1).is_some_and(|x| x.fold.len() == 3 && x.fold.chars().all(|c| c.is_ascii_digit()));
            if pair { hide.push(whole(n, n + 1)); }
            if pure && (4..=8).contains(&digits) && !(digits == 4 && (number.starts_with("19") || number.starts_with("20"))) { hide.push(whole(n, n)); }
        }
    }
}

/// "Log in to the router with hunter2": nothing says what that is, but it can hardly be anything else.
fn signing_in(text: &str, w: &[Word], hide: &mut Vec<Range<usize>>) {
    const HERE: &[&str] = &["login", "logon", "signin", "unlock", "ادخل", "الدخول", "دخول"];
    const WITH: &[&str] = &["with", "using", "mit", "ب", "باستخدام"];
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.fold.as_str()));
    let Some(from) = (0..w.len()).find(|i| is(*i, HERE) || is(*i, &["log", "logged", "logs", "sign", "signed"]) && is(i + 1, &["in", "on"])) else { return };
    let Some(with) = (from..w.len()).find(|i| is(*i, WITH)) else { return };
    hide.extend(w[with..].iter().filter(|x| like_a_value(&text[x.at.clone()], 4)).map(|x| x.at.clone()));
}

/// Numbers of payment cards, by their length and their last digit.
fn cards(text: &str, hide: &mut Vec<Range<usize>>) {
    let all: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < all.len() {
        if digit(all[i].1).is_none() || i > 0 && (all[i - 1].1.is_alphanumeric() || all[i - 1].1 == '.') { i += 1; continue; }
        let (mut digits, mut n, mut last) = (Vec::new(), i, i);
        while n < all.len() {
            if let Some(d) = digit(all[n].1) { digits.push(d); last = n; } else if !(matches!(all[n].1, ' ' | '-') && all.get(n + 1).is_some_and(|c| digit(c.1).is_some())) { break; }
            n += 1;
        }
        let sum: u32 = digits.iter().rev().enumerate().map(|(k, d)| if k % 2 == 1 { let d = d * 2; if d > 9 { d - 9 } else { d } } else { *d }).sum();
        if (13..=19).contains(&digits.len()) && (2..=6).contains(&digits[0]) && sum.is_multiple_of(10) && !all.get(n).is_some_and(|c| c.1.is_alphanumeric()) { hide.push(all[i].0..all[last].0 + all[last].1.len_utf8()); }
        i = n.max(i + 1);
    }
}

/// A text as it may be written. What was hidden is added to `known`, so that it is found again where nothing beside it says what it is.
pub fn unwritten(text: &str, known: &mut Vec<String>) -> String {
    let mut hide = secrets::places_in(text);
    for s in sentences(text) { spoken(text, &s, &mut hide); signing_in(text, &s, &mut hide); }
    cards(text, &mut hide);
    // This was here before.
    hide.retain(|h| !text[h.clone()].starts_with(HIDDEN));
    for h in &hide {
        let whole = text[h.clone()].trim_matches(['"', '\'', ' ']);
        let words: Vec<&str> = whole.split_whitespace().collect();
        // A short or an ordinary word would hide half of everything that follows.
        let one = |w: &&str| like_a_value(w, 4) || w.chars().count() >= 12;
        for w in words.iter().copied().filter(one).chain((words.len() > 1 || whole.chars().count() >= 6).then_some(whole)) { if !known.iter().any(|k| k == w) { known.push(w.into()); } }
    }
    let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    for k in known.iter() {
        // A short one can be a part of an ordinary word.
        let long = k.chars().count() >= 8;
        for (at, _) in text.match_indices(k.as_str()) { if long || !inside(text[..at].chars().next_back()) && !inside(text[at + k.len()..].chars().next()) { hide.push(at..at + k.len()); } }
        // A text that is too long was cut before it comes here, perhaps in the middle of one.
        for (at, _) in text.match_indices('…') { if let Some((n, _)) = k.char_indices().rev().take_while(|(n, _)| *n >= 4).find(|(n, _)| text[..at].ends_with(&k[..*n])) { hide.push(at - n..at); } }
    }
    hide.sort_by_key(|h| (h.start, std::cmp::Reverse(h.end)));
    let (mut done, mut out) = (0, String::with_capacity(text.len()));
    for h in hide {
        if h.end <= done { continue; }
        if h.start >= done { out.push_str(&text[done..h.start]); if !out.ends_with(HIDDEN) || h.start > done { out.push_str(HIDDEN); } }
        done = h.end;
    }
    out.push_str(&text[done..]);
    out
}

/// Lies over everything that is written down, and knows a secret again wherever it comes.
#[derive(Default)]
pub struct Veil {
    known: Vec<String>,
    /// What has become of the texts that were here before, by their hash. Nothing when they may stand as they are.
    seen: HashMap<u64, Option<String>>,
}

impl Veil {
    /// Something that is a secret for sure, for example because it was typed into a password field.
    pub fn knows(&mut self, secret: &str) {
        let secret = secret.trim();
        if secret.chars().count() < 3 || self.known.iter().any(|k| k == secret) { return; }
        self.known.push(secret.into());
        self.seen.clear();
    }

    pub fn over(&mut self, text: &str) -> String {
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        let mark = h.finish();
        if let Some(t) = self.seen.get(&mark) { return t.as_deref().unwrap_or(text).into(); }
        let before = self.known.len();
        let t = unwritten(text, &mut self.known);
        // What was found just now can stand in the others as well.
        if self.known.len() > before || self.seen.len() > 5000 { self.seen.clear(); }
        self.seen.insert(mark, Some(t.clone()).filter(|t| t != text));
        t
    }

    pub fn all(&mut self, texts: &[String]) -> Vec<String> { texts.iter().map(|t| self.over(t)).collect() }

    /// Something with several texts. A secret in one of them is hidden in all of them.
    pub fn whole<T>(&mut self, over: impl Fn(&mut Self) -> T) -> T {
        for _ in 0..4 { let before = self.known.len(); let t = over(self); if self.known.len() == before { return t; } }
        over(self)
    }

    /// Every text in there.
    pub fn value(&mut self, v: &Value) -> Value { self.whole(|s| s.each(v)) }

    fn each(&mut self, v: &Value) -> Value {
        match v {
            Value::String(t) => self.over(t).into(),
            Value::Array(all) => all.iter().map(|v| self.each(v)).collect(),
            Value::Object(all) => Value::Object(all.iter().map(|(k, v)| (k.clone(), self.each(v))).collect()),
            v => v.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> String { unwritten(text, &mut Vec::new()) }

    #[test]
    fn what_a_person_says_about_a_password_is_not_written() {
        for (text, secret) in [
            ("My password is hunter2, log in to the router", "hunter2"), ("my password is sunshine", "sunshine"), ("The password for the guest Wi-Fi is Blue-77!", "Blue-77"), ("password: correct horse battery staple", "horse"),
            ("Log in with the password sunshine", "sunshine"), ("use hunter2 as my password", "hunter2"), ("Blue77 is the password", "Blue77"), ("Change my password to Winter!Sun", "Winter"), ("Set the PIN to 4711", "4711"), ("my pin is four seven one one", "seven"),
            ("the pin 4 7 1 1 please", "7 1"), ("The code is 482913", "482913"), ("Type the verification code 482 913", "482"), ("My code is G-482913.", "482913"), ("cvv 123", "123"), ("The security code is 123", "123"), ("My recovery phrase is apple river stone moon", "river"),
            ("the api key is 0a1b2c3d4e5f60718293a4b5c6d7e8f9", "0a1b2c"), ("Log in to the router with hunter2", "hunter2"), ("Sign in on the page as sam using Blue-77!", "Blue-77"), ("user sam password sunshine", "sunshine"), ("سجل الدخول ب قمر٧٧", "قمر٧٧"), ("Mein Passwort ist sonnenschein", "sonnenschein"),
            ("الباسورد hunter2", "hunter2"), ("الباسورد هو قمر ١٢", "قمر"), ("كلمة السر قمر", "قمر"), ("كلمة المرور الجديدة: شمس٧٧", "شمس"), ("باسوردي ١٢٣٤", "١٢٣٤"), ("غير كلمة السر الى شمس", "شمس"), ("الرقم السري ٤٧١١", "٤٧١١"), ("رمز التحقق ٤٨٢٩١٣", "٤٨٢٩١٣"), ("الكود 482913", "482913"),
            ("User: sam\nPassword:\n\nsunshine", "sunshine"), ("Pay with 4111 1111 1111 1111 please", "1111"), ("card 5500-0000-0000-0004", "5500"), ("البطاقة ٤١١١١١١١١١١١١١١١", "١١١١"), ("DB_PASSWORD=hunter2", "hunter2"), ("open https://sam:hunter2@example.com", "hunter2"),
        ] { let t = w(text); assert!(!t.contains(secret) && t.contains(HIDDEN), "{text} -> {t}"); }
        // What follows after it is still there, and a second time changes nothing.
        for (text, left) in [("My password is hunter2, then open the mail. Print the plan.", "My password is [hidden], then open the mail. Print the plan."), ("PASSWORD=hunter2, then open it", "PASSWORD=[hidden], then open it")] {
            let mut known = Vec::new();
            assert_eq!(unwritten(text, &mut known), left);
            let before = known.clone();
            assert_eq!((unwritten(left, &mut known).as_str(), &known), (left, &before));
        }
    }

    #[test]
    fn ordinary_words_stay() {
        for t in [
            "Change my password", "Open the password manager", "What is my password?", "Where is the password?", "Reset the password of Sami", "Why is my password wrong?", "My password is not working", "The password is on the fridge", "Is my password safe?", "Open the file passwords.txt",
            "Error code 404", "The code is in src/main.rs", "My zip code is 11118", "Pin the tab", "Pin this window to the bar", "Where are my keys?", "Press the key F5", "It ended with exit code 1000", "Run the code again", "Open the secret santa list",
            "Log in to server12 as sam", "Log in with Google", "Sign in and open the report from 2024", "Call +962 79 123 4567", "Make a table with 1000 rows", "The invoice 20261229 is paid", "Open report2026.pdf", "Remind me at 18:30", "Set the volume to 40", "the password file from 2024",
            "غير كلمة السر", "شو كلمة السر تبعت الواي فاي؟", "افتح مدير كلمات السر", "كلمة السر غلط", "الرمز البريدي 11118", "وين مفاتيحي؟", "افتح كود المشروع",
        ] { assert_eq!(w(t), t); }
    }

    #[test]
    fn a_secret_is_known_again_without_the_words_around_it() {
        let mut known = Vec::new();
        assert_eq!(unwritten("My password is hunter2 and the name is sam", &mut known), "My password is [hidden]");
        assert_eq!(unwritten("run: curl -u sam:hunter2 http://router", &mut known), "run: curl -u sam:[hidden] http://router");
        assert_eq!(unwritten("write \"hunter2\" into \"Name\"", &mut known), "write \"[hidden]\" into \"Name\"");
        // An ordinary word is not hidden everywhere for that.
        let mut known = Vec::new();
        assert_eq!(unwritten("my pin is one two three four", &mut known), "my pin is [hidden]");
        assert_eq!(unwritten("open one letter", &mut known), "open one letter");
    }

    #[test]
    fn a_secret_is_hidden_wherever_it_comes() {
        let mut v = Veil::default();
        let all = serde_json::json!({ "asked": "open the router with Blue-77", "n": 7, "steps": [{ "did": "write \"Blue-77\"", "ok": true }], "added": ["Blue-77 is the password"] });
        assert_eq!(v.over("open the router with Blue-77"), "open the router with Blue-77");
        // The last one says what the first ones hold.
        assert_eq!(v.value(&all), serde_json::json!({ "asked": "open the router with [hidden]", "n": 7, "steps": [{ "did": "write \"[hidden]\"", "ok": true }], "added": ["[hidden] is the password"] }));
        assert_eq!(v.over("open the router with Blue-77"), "open the router with [hidden]");
        v.knows("moon");
        assert_eq!(v.over("moon and moonlight"), "[hidden] and moonlight");
        v.knows("a long secret sentence");
        assert_eq!(v.over("write \"it is a long secr…\""), "write \"it is [hidden]…\"");
        assert_eq!(v.over("a lonely sentence…"), "a lonely sentence…");
    }

    #[test]
    fn any_text_comes_through_whole() {
        for t in ["", "   ", "password", "password is", "pin:", "is password", "كلمة", "السر", "a\npassword\n: b", "password = ", "\u{301}password \u{301}", "4", "code", "as password", "🔒 password 🔑 is 🔑🔑"] { let _ = w(t); }
        let long = format!("{} my password is hunter2", "word ".repeat(20_000));
        let start = std::time::Instant::now();
        assert!(w(&long).ends_with("my password is [hidden]") && start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}
