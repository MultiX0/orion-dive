//! The few sentences that are understood without the model, because they have to work at once and always.

use dive_proto::{Effect, Mode};
use dive_voice::plain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Stop,
    Yes,
    /// Yes, and the same for every step of this kind until the connection ends.
    Always,
    No,
    GoOn,
    Mode(Mode),
    Other,
}

const STOP: &[&str] = &["stop", "stop it", "stop that", "cancel", "cancel it", "cancel that", "abort", "halt", "never mind", "nevermind", "forget it", "enough", "thats enough", "be quiet", "quiet",
    "wait", "wait a second", "wait a minute", "wait a moment", "hold on", "hold it", "hang on", "stop talking", "stop everything", "stop what youre doing", "stop doing that", "shut up",
    "توقف", "توقفي", "وقف", "وقفي", "وقفه", "اوقف", "قف", "بس", "خلص", "كفايه", "يكفي", "الغ", "الغي", "الغيه", "الغيها", "الغاء", "اسكت", "اسكتي", "انس الموضوع", "انسي الموضوع",
    "استني", "استنا", "استني شوي", "انتظر", "انتظري", "لحظه", "لحظه وحده", "اصبر", "اصبري", "وقف كل شي", "اوقف كل شي", "خلاص"];
const YES: &[&str] = &["yes", "yeah", "yep", "yup", "sure", "ok", "okay", "yes please", "yes do it", "do it", "go ahead", "please do", "confirm", "confirmed", "of course", "absolutely",
    "نعم", "ايوه", "ايوا", "ايه", "اه", "اها", "اكيد", "تمام", "ماشي", "موافق", "طبعا", "اوكي", "اوك", "نعم اكيد", "ايوه اكيد", "اه اكيد", "اعملها", "سويها", "نفذ", "طيب", "حسنا", "تفضل", "يلا"];
const NO: &[&str] = &["no", "nope", "no thanks", "no thank you", "dont", "do not", "dont do it", "do not do it", "no dont", "not now", "no way",
    "لا", "لا لا", "لا شكرا", "بلاش", "لا تعملها", "لا تسويها", "لا تعمل", "مش الان", "مو الان", "مش هلا"];
const GO_ON: &[&str] = &["dont stop", "do not stop", "continue", "go on", "resume", "carry on", "keep going", "كمل", "كملي", "تابع", "تابعي", "استمر", "استمري", "اكمل"];
const ALWAYS: &[&str] = &["yes always", "always", "always allow", "always yes", "yes for this session", "allow it always", "dont ask again", "yes dont ask again",
    "دايما", "دائما", "نعم دايما", "نعم دائما", "ايوه دايما", "اه دايما", "اسمح دايما", "اسمح دائما", "لا تسالني مره ثانيه", "لا تسال مره ثانيه"];
const MODES: &[(Mode, &[&str])] = &[
    (Mode::Look, &["look only", "only look", "just look", "look but dont touch", "dont touch anything", "do not touch anything", "dont change anything", "do not change anything", "hands off", "read only", "look only mode",
        "شوف بس", "بس شوف", "شوفي بس", "مشاهده فقط", "وضع المشاهده", "لا تلمس شي", "لا تلمس اي شي", "لا تغير شي", "لا تغير اي شي"]),
    (Mode::Careful, &["ask me first", "always ask me first", "ask me every time", "ask every time", "ask before every step", "ask me before every step", "ask me before you do anything", "careful mode", "be careful",
        "اسالني اول", "اسالني بالاول", "اسالني كل مره", "اسالني قبل كل خطوه", "اسالني قبل كل شي", "اسال قبل كل خطوه", "وضع الحذر", "كن حذرا", "دير بالك"]),
    (Mode::Ask, &["ask mode", "normal mode", "ask me when it matters", "ask only when it matters", "الوضع العادي", "اسالني عند الخطر", "اسالني بس عند الخطر"]),
    (Mode::Auto, &["auto mode", "automatic mode", "auto", "switch to auto", "go auto", "الوضع التلقائي", "وضع تلقائي", "تلقائي"]),
    (Mode::Full, &["full access", "full access mode", "full control", "صلاحيات كامله", "تحكم كامل", "وصول كامل"]),
];
/// Said around a command without changing it.
const AROUND: &[&str] = &["orion", "please", "now", "hey", "اوريون", "اورايون", "رجاء", "الان", "هلا", "يا"];

/// Somebody in a hurry says these with a stop.
const HURRY: &[&str] = &["ok", "okay", "alright", "no", "oh", "well", "just", "right", "there", "here", "it", "that", "this", "all", "immediately", "لا", "طيب", "اوكي", "شوي", "هون", "هنا", "فورا", "كله"];
/// Longer sentences than this are never only a command.
const SHORT: usize = 12;

/// What a whole sentence means, when it consists of nothing but known ones: "stop", "stop, stop please", "no no, stop it".
/// "Stop the music" is a request, not a stop.
pub fn meaning(sentence: &str) -> Said {
    let all = plain(sentence);
    let words: Vec<&str> = all.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() > SHORT { return Said::Other; }
    let core: Vec<&str> = words.iter().copied().filter(|w| !AROUND.contains(w)).collect();
    if is_a_stop(&core, false) { return Said::Stop; }
    let mut parts = Vec::new();
    if !consists(&core, &mut parts) && !consists(&words, &mut parts) { return Said::Other; }
    let only = |allowed: &[Said]| parts.iter().all(|p| allowed.contains(p));
    let has = |s: Said| parts.contains(&s);
    match parts.first() {
        None => Said::Other,
        Some(first) if only(&[*first]) => *first,
        _ if has(Said::Always) && only(&[Said::Always, Said::Yes]) => Said::Always,
        _ if has(Said::GoOn) && only(&[Said::GoOn, Said::Yes]) => Said::GoOn,
        _ if has(Said::Mode(Mode::Look)) && only(&[Said::Mode(Mode::Look), Said::No]) => Said::Mode(Mode::Look),
        _ => Said::Other,
    }
}

fn is_a_stop(words: &[&str], found: bool) -> bool {
    if words.is_empty() { return found; }
    (1..=words.len()).rev().any(|n| STOP.contains(&words[..n].join(" ").as_str()) && is_a_stop(&words[n..], true)) || HURRY.contains(&words[0]) && is_a_stop(&words[1..], found)
}

/// Splits the words into known sentences, the longest first.
fn consists(words: &[&str], parts: &mut Vec<Said>) -> bool {
    if words.is_empty() { return true; }
    for n in (1..=words.len()).rev() {
        let Some(said) = known(&words[..n].join(" ")) else { continue };
        parts.push(said);
        if consists(&words[n..], parts) { return true; }
        parts.pop();
    }
    false
}

fn known(phrase: &str) -> Option<Said> {
    let simple = [(STOP, Said::Stop), (NO, Said::No), (ALWAYS, Said::Always), (YES, Said::Yes), (GO_ON, Said::GoOn)];
    simple.into_iter().find(|(list, _)| list.contains(&phrase)).map(|(_, s)| s).or_else(|| MODES.iter().find(|(_, list)| list.contains(&phrase)).map(|(m, _)| Said::Mode(*m)))
}

/// What an answer may name after its yes: the step that the question was about.
const STEPS: &[(Effect, &[&str])] = &[
    (Effect::Delete, &["delete", "remove", "erase", "trash", "clear", "empty", "احذف", "امسح", "شيل", "ازل", "افرغ", "فضي"]),
    (Effect::Send, &["send", "post", "publish", "share", "reply", "ارسل", "ابعت", "ابعث", "انشر", "شارك"]),
    (Effect::Pay, &["pay", "buy", "order", "book", "ادفع", "اشتر", "اطلب", "احجز"]),
    (Effect::Install, &["install", "uninstall", "update", "remove", "ثبت", "نزل", "حدث", "احذف", "شيل"]),
    (Effect::Power, &["restart", "reboot", "shut", "shutdown", "down", "turn", "off", "sleep", "lock", "log", "out", "اطف", "طف", "سكر", "اغلق", "اقفل", "اعد", "التشغيل"]),
    (Effect::Guard, &["allow", "change", "turn", "off", "disable", "اسمح", "غير", "عطل", "اطف", "طف"]),
    (Effect::Change, &["change", "save", "replace", "overwrite", "rename", "move", "copy", "غير", "عدل", "بدل", "استبدل", "احفظ", "انقل", "انسخ"]),
];
/// And what it may say besides, whatever the step was.
const BESIDES: &[&str] = &["do", "run", "go", "ahead", "and", "continue", "proceed", "allow", "it", "its", "that", "thats", "this", "them", "these", "those", "all", "both", "of", "the", "file", "files", "folder", "folders", "command", "mail", "email",
    "message", "i", "im", "am", "sure", "certain", "right", "correct", "fine", "good", "thanks", "thank", "you",
    "اعمل", "سوي", "نفذ", "شغل", "كمل", "تفضل", "يلا", "متاكد", "متاكده", "انا", "شكرا", "لو", "سمحت", "سمحتي", "من", "فضلك", "هذا", "هاد", "هذه", "هاي", "الملف", "الملفات", "المجلد", "الرساله", "الامر", "كله", "كلها", "كلهم"];
/// Only when the step is for good. Otherwise the user wants more than the question says.
const FOR_GOOD: &[&str] = &["for", "forever", "permanently", "completely", "نهائيا", "للابد", "تماما"];
/// What Arabic adds to a verb for "it" and "them", and for a woman who is spoken to.
const ENDINGS: &[&str] = &["", "ي", "ه", "ها", "هم", "هن", "هما", "يه", "يها", "يهم", "يهن", "يهما"];

/// The answer to a question about a step. "Yes, delete it" is a yes when it is about deleting, and "yes, but only the old ones" is something else.
pub fn reply(sentence: &str, step: Option<Effect>, for_good: bool) -> Said {
    match meaning(sentence) { Said::Other => {} Said::GoOn => return Said::Yes, known => return known }
    let all = plain(sentence);
    let words: Vec<&str> = all.split(' ').filter(|w| !AROUND.contains(w)).map(|w| w.strip_prefix('و').filter(|w| names(w, step)).unwrap_or(w)).collect();
    let agrees = (1..=words.len().min(3)).any(|n| YES.contains(&words[..n].join(" ").as_str())) || words.first().is_some_and(|w| names(w, step));
    let fits = |w: &str| names(w, step) || YES.contains(&w) || is_one_of(w, BESIDES) || for_good && FOR_GOOD.contains(&w);
    if agrees && words.iter().all(|w| fits(w)) { Said::Yes } else { Said::Other }
}

fn names(word: &str, step: Option<Effect>) -> bool { STEPS.iter().any(|(e, list)| Some(*e) == step && is_one_of(word, list)) }

fn is_one_of(word: &str, list: &[&str]) -> bool { list.iter().any(|w| word.strip_prefix(w).is_some_and(|end| end.is_empty() || !w.is_ascii() && ENDINGS.contains(&end))) }

/// Whether two versions of a sentence ask for the same thing.
pub fn same(a: &str, b: &str) -> bool { plain(a) == plain(b) }

/// Sentences that the controlled computer shows by itself, in its own language.
pub fn connected(name: &str) -> String { if arabic() { format!("{name} متصل بهذا الجهاز الآن") } else { format!("{name} is connected to this computer") } }

pub fn added(name: &str) -> String { if arabic() { format!("صار بإمكان {name} التحكم بهذا الجهاز") } else { format!("{name} can now control this computer") } }

fn arabic() -> bool { sys_locale::get_locale().is_some_and(|l| l.starts_with("ar")) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_sentences_count() {
        for s in ["Stop!", "stop, please", "Orion, stop.", "Never mind", "توقَّف", "أوقف", "خلص.", "كفاية", "Stop. Stop, please.", "No, no, no, stop!", "Okay, stop it.", "Oh no, wait, stop that right now", "Wait!", "Hold on, stop.", "وقف وقف", "لا لا وقف", "طيب خلص", "استنى شوي"] { assert_eq!(meaning(s), Said::Stop, "{s}"); }
        for s in ["Yes.", "نعم", "أيوه", "ok", "Yes, please.", "Go ahead", "Yes, yes, go ahead.", "Okay, do it, please", "نعم نعم"] { assert_eq!(meaning(s), Said::Yes, "{s}"); }
        for s in ["No.", "لأ", "لا", "Don't!", "no, don't", "لا شكراً", "No, no, no.", "لا لا لا"] { assert_eq!(meaning(s), Said::No, "{s}"); }
        for s in ["كمّل", "Yes, go on.", "Okay, continue", "Don't stop!"] { assert_eq!(meaning(s), Said::GoOn, "{s}"); }
        for s in ["Yes, always.", "نعم، دائماً", "Don't ask again"] { assert_eq!(meaning(s), Said::Always, "{s}"); }
        for (s, m) in [("Look only, please.", Mode::Look), ("Don't touch anything!", Mode::Look), ("شوف بس", Mode::Look), ("اسألني قبل كل خطوة", Mode::Careful), ("Orion, ask me first", Mode::Careful), ("Auto mode", Mode::Auto), ("Full access", Mode::Full), ("No, don't touch anything.", Mode::Look)] { assert_eq!(meaning(s), Said::Mode(m), "{s}"); }
        for s in ["Stop the music", "Look only in the downloads folder", "Don't touch anything in Documents", "Ask me first about the budget", "Turn on auto save", "Yes, but only the old ones", "وقف الفيديو", "No, the other folder", "", "well", "Yes, stop it", "Yes, no", "Wait for the download", "Stop it when the song is over", "Stop here and there and everywhere", "Yes, auto mode", "استنى التحميل"] { assert_eq!(meaning(s), Said::Other, "{s}"); }
    }

    #[test]
    fn an_answer_may_name_the_step_that_it_is_about() {
        use Effect::*;
        for (s, step) in [("Yes, delete it.", Delete), ("Yes, please delete them.", Delete), ("Sure, go ahead and delete it", Delete), ("Yeah, remove both files.", Delete), ("Delete it.", Delete), ("yes that's right", Delete), ("Yes, I'm sure.", Delete),
            ("نعم، احذفه.", Delete), ("أيوه احذفها كلها", Delete), ("اه امسحهم", Delete), ("احذفيه", Delete), ("نعم وامسحها", Delete), ("نعم متأكد", Delete), ("Yes, send it", Send), ("تمام ابعتها", Send), ("Ok, shut it down.", Power), ("نعم أعد التشغيل", Power), ("yes, run it", Change), ("Continue.", Delete), ("Yes yes, delete it", Delete), ("Yes, install it, thank you", Install)] {
            assert_eq!(reply(s, Some(step), false), Said::Yes, "{s}");
        }
        for (s, step) in [("Yes, but only the old ones", Delete), ("Yes, delete it and send it to Ali", Delete), ("Yes, send it", Delete), ("Yes, delete the other one", Delete), ("yes no", Delete), ("Yes, don't delete it", Delete), ("Yes, delete it for good", Delete), ("نعم بس القديمة", Delete), ("نعم ارسله", Delete),
            ("Send it to Omar", Send), ("Delete the photos too", Delete), ("it", Delete), ("and", Delete), ("", Delete), ("No, delete it", Delete), ("Yes, delete it", Look)] {
            assert_ne!(reply(s, Some(step), false), Said::Yes, "{s}");
        }
        assert_eq!(reply("Yes, delete it for good.", Some(Delete), true), Said::Yes);
        // Nothing is known about a question that the model has thought of itself.
        assert_eq!((reply("Yes, do it.", None, false), reply("Yes, delete it.", None, false), reply("The blue one", None, false)), (Said::Yes, Said::Other, Said::Other));
        assert_eq!((reply("Stop!", Some(Delete), false), reply("No.", Some(Delete), false), reply("Yes, always.", Some(Delete), false)), (Said::Stop, Said::No, Said::Always));
    }

    #[test]
    fn punctuation_does_not_make_another_sentence() {
        assert!(same("open the browser", "Open the browser."));
        assert!(same("افتح المتصفّح", "افتح المتصفح؟"));
        assert!(!same("open the browser", "open the browser again"));
    }
}
