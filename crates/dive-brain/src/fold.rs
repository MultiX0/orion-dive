//! The same word in every spelling. Arabic is written with and without vowel signs, and with several forms of alif, ya and ta marbuta.

/// The words of a text, with one space between them.
pub fn fold(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for c in text.chars() {
        let c = match c {
            // Vowel signs, the line that makes a word longer, marks for the direction, and what stands inside of words like "don't".
            '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}' | '\u{640}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\'' | '\u{2019}' => continue,
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' | 'ی' | 'ئ' => 'ي',
            'ؤ' => 'و',
            'ة' => 'ه',
            'ک' => 'ك',
            '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
            '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
            c if c.is_alphanumeric() => { all.extend(c.to_lowercase()); continue; }
            _ => { if !all.is_empty() && !all.ends_with(' ') { all.push(' '); } continue; }
        };
        all.push(c);
    }
    all.truncate(all.trim_end().len());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_word_in_every_spelling() {
        assert_eq!(fold("  Don't open C:\\Users\\Sam\\Note 7.txt!"), "dont open c users sam note 7 txt");
        for (a, b) in [("أُغْنِيَة", "اغنيه"), ("مـــلاحظة إلى أخي", "ملاحظه الى اخي"), ("مستشفى", "مستشفي"), ("آخر", "اخر"), ("مسؤول", "مسوول"), ("ملفّ ٢٠٢٦", "ملف 2026"), ("۱۲", "12")] { assert_eq!(fold(a), fold(b), "{a}"); }
        assert_ne!(fold("كتاب"), fold("كاتب"));
        assert_eq!(fold(" ... \u{200f}"), "");
    }
}
