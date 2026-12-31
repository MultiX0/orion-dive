//! What a step would do to files, found out before it runs. The user reads it in the question, the second model in the case.

use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime}};

use dive_host::files::{expand, expand_all, full};
use dive_proto::Files;

use crate::{action::{Action, FileStep}, harm, places, shell};

/// Looking must not be felt. What is not counted by then is called "more".
const MOST_TIME: Duration = Duration::from_millis(150);
const MOST_ENTRIES: u64 = 50_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub files: Files,
    /// For the second model, one line for each path.
    pub text: String,
    /// Nothing is lost: all of it was made during this request, is only a link, is empty anyway or is not there at all.
    pub fresh: bool,
    /// A link on the way leads somewhere else, so the name of the place says nothing about what is there.
    pub elsewhere: bool,
    /// In truth it is a whole home folder, a disk or the system.
    pub everything: bool,
    /// It would take away the folder in which Orion Dive keeps its own things.
    pub ours: bool,
    pub rest: Rest,
}

/// What a command does besides the removals whose files were looked at here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rest {
    /// Nothing, or it only reads.
    #[default]
    Nothing,
    Unknown,
    /// Something that the rules know by themselves, see `harm`.
    Sure,
}

#[derive(Debug, PartialEq)]
enum Touch {
    /// Removed. Of a link only the link goes.
    Lose(String),
    /// Emptied or overwritten. A link leads to the file that it happens to.
    Empty(String),
    /// Written to. What was there is replaced.
    Write(String),
    /// Moved or copied: the target, and whether the source goes away.
    Put { from: String, to: String },
    /// The command wants to work in this folder, and it is not there.
    Missing(String),
}

struct Seen { there: bool, folder: bool, link: bool, files: u64, folders: u64, bytes: u64, more: bool, fresh: bool }

/// `None` when the step does not touch any files that are known now.
pub fn of(action: &Action, windows: bool, since: SystemTime) -> Option<Facts> {
    let run = if let Action::Run { command } = action { harm::readable(command).into_owned() } else { String::new() };
    let (touched, open, rest) = match action {
        Action::Run { .. } => of_command(&run, windows),
        Action::Files(FileStep::Trash { from }) => (from.iter().cloned().map(Touch::Lose).collect(), false, Rest::Nothing),
        Action::Files(FileStep::Move { from, to } | FileStep::Copy { from, to }) => (from.iter().map(|f| Touch::Put { from: f.clone(), to: to.clone() }).collect(), false, Rest::Nothing),
        _ => return None,
    };
    if touched.is_empty() && !open { return None; }
    // The program's own file steps stop when a name is taken, and no shell changes the paths they are given.
    let command = matches!(action, Action::Run { .. });
    let end = Instant::now() + MOST_TIME;
    let mut f = Facts { fresh: !open, rest, ..Facts::default() };
    let mut lines: Vec<String> = Vec::new();
    let (mut files, mut bytes) = (0, 0);
    for touch in &touched {
        let (path, goal) = match touch {
            Touch::Lose(p) | Touch::Empty(p) | Touch::Write(p) => (p, None),
            Touch::Put { from, to } => (from, Some(to)),
            Touch::Missing(p) => { lines.push(format!("{p} does not exist, so what follows would work in the folder before it")); f.fresh = false; continue; }
        };
        if places::is_far(path, windows) || goal.is_some_and(|g| places::is_far(g, windows)) { lines.push(format!("{path}{}: another computer, not looked at", goal.map(|g| format!(" to {g}")).unwrap_or_default())); f.fresh = false; continue; }
        if is_open(path, windows) { lines.push(format!("{path}: only known when it runs")); f.fresh = false; continue; }
        if matches!(touch, Touch::Lose(_) | Touch::Empty(_)) {
            let places = really(path);
            if let Some((real, _)) = places.iter().find(|(_, linked)| *linked) { f.elsewhere = true; lines.push(format!("{path} leads through a link to {}", short(real))); }
            f.everything |= places.iter().any(|(real, _)| harm::is_everything(&real.to_string_lossy()));
        }
        // The shell makes other names out of these, unless they stand in quotes. That cannot be seen here any more. `full` cuts blanks off.
        let odd = command && (path.contains(['[', '{']) || path.trim() != path || (!windows && turns_back(path)));
        let (mut found, all) = expand_all(path);
        f.fresh &= all && !odd;
        if found.is_empty() { lines.push(format!("{path}: {}", if odd || !all { "only known when it runs" } else { "nothing there" })); continue; }
        if matches!(touch, Touch::Empty(_) | Touch::Write(_)) {
            for p in &mut found { if let Ok(real) = fs::canonicalize(&*p) && is_link(p) { *p = real; } }
            // Many a command writes its log into a file that is there and empty.
            found.retain(|p| !is_blank(p));
            if found.is_empty() { if odd { lines.push(format!("{path}: only known when it runs")); } continue; }
        }
        let goes = matches!(touch, Touch::Lose(_)) || (matches!(touch, Touch::Put { .. }) && !matches!(action, Action::Files(FileStep::Copy { .. })));
        f.ours |= goes && found.iter().any(|p| !is_link(p) && places::holds_us(&places::real(p)));
        let many = found.len() > 1;
        let mut sum = Seen { there: false, folder: false, link: false, files: 0, folders: 0, bytes: 0, more: false, fresh: true };
        let mut hidden = false;
        // Windows PowerShell can empty the folder behind a link when it is told to go deeper.
        let deeper = windows && { let c = run.to_lowercase(); c.contains(" -r") || c.contains("/s") };
        let mut only_links = matches!(touch, Touch::Lose(_)) && !path.ends_with(['/', '\\']) && !deeper;
        for p in &found {
            let s = look(p, since, end);
            only_links &= s.link;
            hidden |= !s.there && !s.fresh;
            sum = Seen { there: sum.there || s.there, folder: s.folder, link: s.link, files: sum.files + s.files, folders: sum.folders + s.folders, bytes: sum.bytes + s.bytes, more: sum.more || s.more, fresh: sum.fresh && s.fresh };
            if let Some(to) = goal && let Some(name) = p.file_name() {
                let to = full(to);
                let to = if to.is_dir() { to.join(name) } else { to };
                if to != *p && fs::symlink_metadata(&to).is_ok_and(|m| !m.is_dir()) {
                    if command { f.files.replaced += 1; f.fresh = false; lines.push(format!("{} exists and would be replaced", short(&to))); } else { lines.push(format!("{} exists already, so this step stops and changes nothing", short(&to))); }
                }
            }
        }
        let made_now = sum.fresh;
        sum.fresh |= only_links;
        f.fresh &= sum.fresh;
        let writes = matches!(touch, Touch::Write(_));
        if !sum.there { if hidden || odd { lines.push(format!("{path}: {}", if hidden { "cannot be looked at" } else { "only known when it runs" })); } else if !writes { lines.push(format!("{path}: does not exist")); } continue; }
        if writes && sum.fresh { continue; }
        (files, bytes) = (files + sum.files, bytes + sum.bytes);
        // A file that is written over counts once, and not among the ones that go.
        if writes { f.files.replaced += 1; } else {
            f.files.files += sum.files;
            f.files.folders += sum.folders;
            f.files.bytes += sum.bytes;
            f.files.more |= sum.more;
        }
        let what = if sum.link && !many { format!("a link{}{}", fs::read_link(&found[0]).map(|t| format!(" to {}", t.display())).unwrap_or_default(), if only_links { ", what is behind it stays" } else { ", what is behind it can go too" }) } else if sum.folder || many { format!("{}, {}{}", if many { format!("{} things", found.len()) } else { "folder".into() }, counted(sum.files, "file"), if sum.more { " and more" } else { "" }) } else { "file".into() };
        lines.push(format!("{path}: {what}, {}{}{}", size(sum.bytes), if writes { ", exists and would be replaced" } else { "" }, if made_now { ", made during this request" } else { "" }));
    }
    if open { lines.push("which files it touches is only known when it runs".into()); }
    let hidden = lines.len().saturating_sub(8);
    lines.truncate(8);
    if hidden > 0 { lines.push(format!("and {hidden} more")); }
    if touched.len() > 1 { lines.push(format!("together {}, {}", counted(files, "file"), size(bytes))); }
    // The name of a file can have a line break in it, and would write a line of its own.
    f.text = lines.iter().map(|l| l.replace(char::is_control, " ")).collect::<Vec<_>>().join("\n");
    Some(f)
}

/// A shell follows a link before it goes back from there, `full` does not.
fn turns_back(path: &str) -> bool { path.split('/').skip_while(|p| matches!(*p, "" | "." | ".." | "~")).any(|p| p == "..") }

fn is_link(p: &Path) -> bool { fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink()) }

/// A file with nothing in it. The ones that the kernel makes up always say so, and some others do as well that are only there while the system runs.
fn is_blank(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == 0) && fs::canonicalize(p).is_ok_and(|r| !["/proc", "/sys", "/dev", "/run"].iter().any(|k| r.starts_with(k)))
}

/// Whether the shell puts something else in its place that is not known before it runs.
fn is_open(path: &str, windows: bool) -> bool {
    let known = ["${HOME}", "$HOME", "$env:USERPROFILE", "%USERPROFILE%"].iter().find_map(|h| path.strip_prefix(h)).filter(|r| r.is_empty() || r.starts_with(['/', '\\']));
    let p = known.unwrap_or(path);
    p.contains(['$', '`']) || (windows && p.contains('%')) || p.strip_prefix('~').is_some_and(|r| !r.is_empty() && !r.starts_with(['/', '\\']))
}

/// Where the things behind a path really lie, and whether a link on the way there leads out of the place that it names. For `a/*` that is `a`.
fn really(path: &str) -> Vec<(PathBuf, bool)> {
    let home = std::env::home_dir().unwrap_or_default();
    let way = |p: &Path| (fs::canonicalize(p).map_or_else(|_| p.into(), |r| PathBuf::from(r.to_string_lossy().trim_start_matches(r"\\?\"))), p.ancestors().any(|a| a != home && a.starts_with(&home) && is_link(a)));
    let mut p = full(path);
    if p.file_name().is_some_and(|n| n == "*") { p.pop(); return expand(&p.to_string_lossy()).iter().map(|p| way(p)).collect(); }
    // Things in the same folder share the way to it.
    let mut last: Option<(PathBuf, (PathBuf, bool))> = None;
    expand(&p.to_string_lossy()).into_iter().map(|p| {
        let (Some(folder), Some(name)) = (p.parent(), p.file_name()) else { return way(&p) };
        if last.as_ref().is_none_or(|(f, _)| f != folder) { last = Some((folder.into(), way(folder))); }
        last.as_ref().map_or_else(|| way(&p), |(_, (real, linked))| (real.join(name), *linked))
    }).collect()
}

fn short(p: &Path) -> String {
    match std::env::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_path_buf)) { Some(rest) => format!("~/{}", rest.display()), None => p.display().to_string() }
}

fn counted(n: u64, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

fn look(path: &Path, since: SystemTime, end: Instant) -> Seen {
    let mut s = Seen { there: false, folder: false, link: false, files: 0, folders: 0, bytes: 0, more: false, fresh: true };
    let first = match fs::symlink_metadata(path) {
        Ok(m) => m,
        // Only what is certainly not there cannot be lost.
        Err(e) => { s.fresh = matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory); return s; }
    };
    s.there = true;
    s.link = first.is_symlink();
    s.folder = first.is_dir();
    let mut entries = 0;
    let mut left: Vec<(PathBuf, fs::Metadata)> = vec![(path.into(), first)];
    while let Some((p, m)) = left.pop() {
        // A system that cannot tell when a file was made counts as "before".
        s.fresh &= m.created().is_ok_and(|c| c >= since);
        if !m.is_dir() { s.files += 1; s.bytes += m.len(); continue; }
        s.folders += 1;
        let Ok(list) = fs::read_dir(&p) else { s.more = true; s.fresh = false; continue };
        for entry in list {
            entries += 1;
            if entries > MOST_ENTRIES || Instant::now() > end { s.more = true; s.fresh = false; return s; }
            match entry.and_then(|e| Ok((e.path(), e.metadata()?))) { Ok(e) => left.push(e), Err(_) => { s.more = true; s.fresh = false; } }
        }
    }
    s
}

/// See `Rest`.
pub fn rest(command: &str, windows: bool) -> Rest { of_command(command, windows).2 }

/// The paths that a command changes, whether there are others that only show when it runs, and what it does besides.
fn of_command(command: &str, windows: bool) -> (Vec<Touch>, bool, Rest) {
    let (mut found, mut open, mut rest) = (Vec::new(), false, Rest::Nothing);
    // The folder that was entered in each group.
    let mut folders: BTreeMap<u16, String> = BTreeMap::new();
    let parts = harm::split(command, windows);
    for (i, part) in parts.iter().enumerate() {
        let low: Vec<String> = part.words.iter().map(|w| w.to_lowercase()).collect();
        // Which group stands inside of which is not known here. One that comes after another one with its own folder could be in either.
        let folder = match folders.get(&part.group) { Some(f) => f.clone(), None if part.group > 0 && folders.keys().any(|g| *g > 0) => "$PWD".into(), None => folders.get(&0).cloned().unwrap_or_default() };
        let at = |p: &str| if folder.is_empty() || p.starts_with(['/', '~', '$', '%']) || p.get(1..2) == Some(":") { p.to_string() } else { format!("{folder}/{p}") };
        // Where the output goes.
        let mut plain: Vec<String> = Vec::new();
        let mut words = part.words.iter().peekable();
        while let Some(w) = words.next() {
            let after = w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&' || c == '*');
            let Some(behind) = after.strip_prefix('>') else { plain.push(w.clone()); continue };
            let add = behind.starts_with('>');
            let target = behind.trim_start_matches(['>', '|', '&']);
            let target = if target.is_empty() { words.next().cloned().unwrap_or_default() } else { target.to_string() };
            if matches!(target.to_lowercase().as_str(), "" | "/dev/null" | "$null" | "nul" | "1" | "2") { continue; }
            // What is written and where can matter a lot, also in a file that is new.
            rest = rest.max(Rest::Unknown);
            if !add { found.push(Touch::Write(at(&target))); }
        }
        let first = plain.first().map(|w| harm::program(&w.to_lowercase()).to_string()).unwrap_or_default();
        let mut paths: Vec<String> = Vec::new();
        let mut goal: Option<String> = None;
        let mut args = plain.iter().skip(1);
        while let Some(a) = args.next() {
            let l = a.to_lowercase();
            if a.starts_with('-') && a.len() > 1 {
                match l.as_str() {
                    "-destination" | "-dest" if windows => goal = args.next().cloned(),
                    "-t" | "--target-directory" if !windows && matches!(first.as_str(), "mv" | "cp") => goal = args.next().cloned(),
                    "-path" | "-literalpath" | "-filepath" if windows => {}
                    "-filter" | "-include" | "-exclude" | "-value" | "-encoding" | "-newname" | "-erroraction" | "-ea" if windows => { args.next(); if matches!(l.as_str(), "-filter" | "-include" | "-exclude") { open = true; } }
                    _ => {}
                }
                continue;
            }
            if windows && a.starts_with('/') && a.len() < 4 { continue; }
            if windows { paths.extend(a.split(',').filter(|p| !p.is_empty()).map(String::from)); } else { paths.push(a.clone()); }
        }
        let mut empties = false;
        let lose = match first.as_str() {
            "cd" | "chdir" | "set-location" | "sl" | "pushd" | "push-location" => {
                // In a row of pipes it holds for nobody else.
                if !windows && (part.piped || parts.get(i + 1).is_some_and(|n| n.piped)) { continue; }
                let to = paths.first().map_or_else(|| "~".to_string(), |p| at(p));
                if is_open(&to, windows) || places::is_far(&to, windows) || full(&to).is_dir() { folders.insert(part.group, to); } else { found.push(Touch::Missing(to)); }
                continue;
            }
            "popd" | "pop-location" => { folders.insert(part.group, "$PWD".into()); continue; }
            "rm" | "rmdir" | "del" | "erase" | "rd" => true,
            "unlink" | "srm" | "trash" | "trash-put" => !windows,
            "shred" => { empties = true; !windows }
            "gio" => { if low.get(1).is_some_and(|w| w == "trash") { paths.remove(0); true } else { false } }
            "remove-item" | "ri" => windows,
            "clear-content" | "clc" => { empties = true; windows }
            "truncate" => { empties = true; paths.retain(|p| !p.chars().all(|c| c.is_ascii_digit())); !windows }
            "mv" | "cp" | "move" | "copy" | "move-item" | "copy-item" | "mi" | "ci" | "cpi" => {
                rest = rest.max(Rest::Unknown);
                if goal.is_none() && paths.len() > 1 { goal = paths.pop(); }
                if let Some(to) = &goal { found.extend(paths.iter().map(|p| Touch::Put { from: at(p), to: at(to) })); } else { open = true; }
                continue;
            }
            "tee" => { rest = rest.max(Rest::Unknown); if !low.iter().any(|w| w == "-a" || w == "--append" || w == "-append") { found.extend(paths.iter().map(|p| Touch::Write(at(p)))); } continue; }
            "set-content" | "sc" | "out-file" => { rest = rest.max(Rest::Unknown); if windows && !low.iter().any(|w| w == "-append") && let Some(p) = paths.first() { found.push(Touch::Write(at(p))); } continue; }
            "find" | "fd" if low.iter().any(|w| w == "-delete") => { open = true; continue; }
            "dd" => { rest = rest.max(Rest::Unknown); found.extend(plain.iter().filter_map(|w| w.strip_prefix("of=")).filter(|p| *p != "/dev/null").map(|p| Touch::Write(at(p)))); continue; }
            _ => false,
        };
        if !lose {
            // What another command is told to run stands behind it in the list.
            let none = harm::runs_another(&plain) || shell::one_reads(&plain, windows);
            rest = rest.max(if none { Rest::Nothing } else if harm::one_surely(&plain, windows).is_some() { Rest::Sure } else { Rest::Unknown });
            continue;
        }
        // What a loop or another command hands over.
        if paths.is_empty() || paths.iter().any(|p| p == "{}" || p == "$input" || p == "$_") { open = true; }
        found.extend(paths.into_iter().filter(|p| p != "{}" && p != "$input" && p != "$_").map(|p| if empties { Touch::Empty(at(&p)) } else { Touch::Lose(at(&p)) }));
    }
    // Then `~` is another place than the one that was looked at.
    open |= !found.is_empty() && ["HOME=", "$env:USERPROFILE="].iter().any(|h| command.replace(' ', "").contains(h));
    (found, open, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lose(p: &str) -> Touch { Touch::Lose(p.into()) }

    #[test]
    fn paths_in_commands() {
        let t = |c: &str| { let (touched, open, _) = of_command(c, false); (touched, open) };
        assert_eq!(t("rm -rf ~/a \"b c\""), (vec![lose("~/a"), lose("b c")], false));
        assert_eq!(t("cd ~/not-there; rm *.log"), (vec![Touch::Missing("~/not-there".into()), lose("*.log")], false));
        assert_eq!(t("cd / && rm *.log"), (vec![lose("//*.log")], false));
        assert_eq!(t("echo hi > a.txt 2>/dev/null"), (vec![Touch::Write("a.txt".into())], false));
        assert_eq!(t("echo hi >> a.txt"), (vec![], false));
        assert_eq!(t("mv a b ~/c"), (vec![Touch::Put { from: "a".into(), to: "~/c".into() }, Touch::Put { from: "b".into(), to: "~/c".into() }], false));
        assert_eq!(t("find ~ -name '*.tmp' -delete"), (vec![], true));
        assert_eq!(t("find . -name x -exec rm {} +"), (vec![], true));
        assert_eq!(t("ls | xargs rm"), (vec![], true));
        assert_eq!(t("ls -l && mkdir a"), (vec![], false));
        assert_eq!(t("shred -n 3 a"), (vec![Touch::Empty("3".into()), Touch::Empty("a".into())], false));
        assert_eq!(t("cd ~; cd; rm a"), (vec![lose("~/a")], false));
        let w = |c: &str| { let (touched, open, _) = of_command(c, true); (touched, open) };
        assert_eq!(w("Remove-Item -Path C:\\a, C:\\b -Recurse -Force"), (vec![lose("C:\\a"), lose("C:\\b")], false));
        assert_eq!(w("Move-Item a.txt -Destination D:\\x"), (vec![Touch::Put { from: "a.txt".into(), to: "D:\\x".into() }], false));
        assert_eq!(w("Get-ChildItem *.tmp | Remove-Item"), (vec![], true));
        assert_eq!(w("del /q a.txt"), (vec![lose("a.txt")], false));
    }

    #[test]
    fn a_folder_that_was_entered_in_brackets_is_left_again() {
        let paths = |c: &str, windows| of_command(c, windows).0.into_iter().map(|t| match t { Touch::Lose(p) | Touch::Missing(p) => p, other => format!("{other:?}") }).collect::<Vec<_>>();
        assert_eq!(paths("(cd / && ls); rm a", false), ["a"]);
        assert_eq!(paths("(cd /; rm a); rm b", false), ["//a", "b"]);
        assert_eq!(paths("(cd /); (rm a)", false), ["$PWD/a"]);
        assert_eq!(paths("cd / | cat; rm a", false), ["a"]);
        assert_eq!(paths("cd /; bash -c 'rm a'", false), ["//a"]);
        assert_eq!(paths("bash -c 'cd / && rm a'; rm b", false), ["//a", "b"]);
        assert_eq!(paths("pushd /; popd; rm a", false), ["$PWD/a"]);
        assert_eq!(paths("(cd /usr); rm a", true), ["/usr/a"]);
    }

    #[test]
    fn what_else_a_command_does() {
        for c in ["rm a", "cd ~ && rm a", "ls; rm a", "rm a 2>/dev/null; echo done", "[ -f a ] && rm a", "bash -c 'rm a'", "for f in a; do rm b; done".trim_end_matches("; done").trim_start_matches("for f in a; do "), "sudo rm a && df -h", "rm \"it's\"; echo \"it's gone\"", "find . -name x -exec ls {} +; rm a"] { assert_eq!(rest(c, false), Rest::Nothing, "{c}"); }
        for c in ["rm a; ./x.sh", "rm a; echo $x", "rm a && make", "rm a; echo hi >> ~/.bashrc", "echo hi > b; rm a", "rm a; mv b c", "rm a; find . -exec chmod 777 {} +", "rm a; find . -fprint b -exec ls {} +", "rm a; bash -c \"bash -c \\\"bash -c 'bash -c x'\\\"\""] { assert_eq!(rest(c, false), Rest::Unknown, "{c}"); }
        for c in ["rm -f a && git reset --hard", "crontab -r; rm -f a", "rm a; sudo reboot", "rm a; git -C \"mum's\" reset --hard", "rm a; ./x.sh; docker volume rm b", "rm a; bash -c 'git push --force'"] { assert_eq!(rest(c, false), Rest::Sure, "{c}"); }
        assert_eq!([rest("Remove-Item a; Get-ChildItem", true), rest("Remove-Item a; .\\x.ps1", true), rest("Remove-Item a; Restart-Computer", true)], [Rest::Nothing, Rest::Unknown, Rest::Sure]);
    }

    #[test]
    fn what_the_shell_makes_out_of_a_path_is_not_known() {
        for p in ["$x/a", "$HOME/$x", "${HOME}/a`b`", "$HOMES/a", "~sam/a", "~+/a"] { assert!(is_open(p, false), "{p}"); }
        for p in ["~", "~/a", "$HOME", "$HOME/a", "${HOME}/a", "a%b"] { assert!(!is_open(p, false), "{p}"); }
        assert!(is_open("%TEMP%\\..", true) && is_open("%USERPROFILE%\\%x%", true) && !is_open("%USERPROFILE%\\a", true));
        assert!(of_command("HOME=/tmp/x; rm -rf ~/a", false).1 && !of_command("rm -rf ~/a", false).1);
    }

    #[test]
    fn what_is_there_is_counted_and_what_is_new_is_known() {
        let folder = std::env::temp_dir().join(format!("dive-facts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("old/deep")).unwrap();
        for n in ["old/1", "old/deep/2"] { fs::write(folder.join(n), "x".repeat(1500)).unwrap(); }
        fs::write(folder.join("blank"), "").unwrap();
        let at = |n: &str| folder.join(n).to_string_lossy().replace('\\', "/");
        std::thread::sleep(Duration::from_millis(30));
        let since = SystemTime::now();
        std::thread::sleep(Duration::from_millis(30));
        fs::write(folder.join("new"), "y").unwrap();
        let run = |c: String| of(&Action::Run { command: c }, false, since).unwrap();
        let f = run(format!("rm -rf {}", at("old")));
        assert_eq!((f.files.files, f.files.folders, f.files.bytes, f.fresh), (2, 2, 3000, false));
        assert!(f.text.ends_with("folder, 2 files, 3 KB"), "{}", f.text);
        assert!(run(format!("rm {}", at("new"))).fresh);
        assert!(run(format!("rm {}", at("nothing"))).fresh);
        let ours = places::ours().unwrap();
        assert!(run(format!("rm -r {}", ours.parent().unwrap().display())).ours && !run(format!("rm -r {}", at("old"))).ours);
        // A shell reads these as "old", "new" and "1".
        for p in ["ol[d-e]", "{old,x}", "old/[0-9]", "x/../y", "\"x \""] { let f = run(format!("rm -r {}", at(p))); assert!(!f.fresh && f.text.ends_with("only known when it runs"), "{f:?}"); }
        assert_eq!(run(format!("rm {}; ./x.sh", at("nothing"))).rest, Rest::Unknown);
        let f = run(format!("echo a > {}", at("old/1")));
        assert_eq!((f.files, f.fresh), (Files { replaced: 1, ..Files::default() }, false));
        assert!(f.text.ends_with("file, 2 KB, exists and would be replaced"), "{}", f.text);
        for c in ["ls > ", "ls | tee ", "truncate -s 0 "] { let f = run(format!("{c}{}", at("blank"))); assert_eq!((f.files, f.fresh, f.text.as_str()), (Files::default(), true, ""), "{c}"); }
        assert!(!run(format!("rm {}", at("blank"))).fresh);
        let made = |c: String| { let f = run(c); (f.files.replaced, f.fresh, f.rest) };
        assert_eq!([made(format!("dd if=/dev/zero of={} count=1", at("image"))), made(format!("dd if=/dev/zero of={} count=1", at("old/1")))], [(0, true, Rest::Unknown), (1, false, Rest::Unknown)]);
        let f = run(format!("cp {} {}", at("new"), at("old/1")));
        assert_eq!((f.files.replaced, f.fresh), (1, false));
        assert_eq!(of(&Action::Run { command: "ls".into() }, false, since), None);
        let far = of(&Action::Run { command: "rm \\\\server\\share\\a".into() }, true, since).unwrap();
        assert!(!far.fresh && far.text.ends_with("another computer, not looked at"), "{far:?}");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("gone\nb: does not exist", folder.join("odd")).unwrap();
            assert_eq!(run(format!("rm {}", at("odd"))).text.lines().count(), 1);
            let home = std::env::home_dir().unwrap();
            let link = home.join(format!(".dive-facts-{}", std::process::id()));
            std::os::unix::fs::symlink(folder.join("old"), &link).unwrap();
            let f = run(format!("rm -rf {}/*", link.display()));
            assert!(f.elsewhere && !f.fresh && !f.everything && f.text.contains("leads through a link"), "{f:?}");
            let f = run(format!("rm {}", link.display()));
            assert!(f.fresh && !f.elsewhere && f.text.contains("what is behind it stays"), "{f:?}");
            fs::remove_file(&link).unwrap();
            std::os::unix::fs::symlink(&home, &link).unwrap();
            assert!(run(format!("rm -rf {}/*", link.display())).everything);
            fs::remove_file(&link).unwrap();
            assert!(run("cd ~/not-there; rm -rf ./*".into()).everything);
            // A star on the way finds the link as well.
            let star = home.join(format!(".dive-fact?-{}", std::process::id()));
            std::os::unix::fs::symlink(folder.join("old"), &link).unwrap();
            assert!(run(format!("rm -rf {}/1", star.display())).elsewhere);
            // Emptying goes through a link, removing does not.
            let file = folder.join("to-1");
            std::os::unix::fs::symlink(folder.join("old/1"), &file).unwrap();
            assert!(run(format!("rm {}", file.display())).fresh && !run(format!("truncate -s 0 {}", file.display())).fresh);
            assert_eq!(run(format!("echo a > {}", file.display())).files.replaced, 1);
            assert!(!run("echo a > /proc/self/comm".into()).fresh);
            fs::remove_file(&link).unwrap();
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
