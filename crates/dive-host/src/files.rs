//! Moves, copies and removes files in a way that can be reversed. Nothing is ever overwritten.

use std::{fs, io, path::{Component, Path, PathBuf}};

use anyhow::{Context, Result, bail};

/// What brings one thing back.
#[derive(Debug, Clone, PartialEq)]
enum Back {
    Move { from: PathBuf, to: PathBuf },
    /// A copy that was made.
    Copy(PathBuf),
    /// A folder that was made.
    Folder(PathBuf),
    /// Something in the recycle bin, by the place where it was.
    Restore(PathBuf),
}

/// The file steps of one session, so that the last ones can be reversed.
#[derive(Default)]
pub struct Files { steps: Vec<Vec<Back>> }

/// Asked between two files, so that a long copy can be stopped.
pub type Stop<'a> = &'a dyn Fn() -> bool;

fn home() -> PathBuf { std::env::home_dir().unwrap_or_default() }

fn is_there(p: &Path) -> bool { fs::symlink_metadata(p).is_ok() }

/// `~/a`, `$HOME/a` and `a` all lead into the home folder.
pub fn full(path: &str) -> PathBuf {
    let p = path.trim();
    let rest = ["~", "${HOME}", "$HOME", "$env:USERPROFILE", "%USERPROFILE%"].iter().find_map(|h| p.strip_prefix(h)).filter(|r| r.is_empty() || r.starts_with(['/', '\\']));
    let p = match rest { Some(r) => home().join(r.trim_start_matches(['/', '\\'])), None => home().join(p) };
    // Without this "a/../../b" would look as if it were inside a.
    let mut clean = PathBuf::new();
    for c in p.components() { match c { Component::ParentDir => { clean.pop(); } Component::CurDir => {} c => clean.push(c) } }
    clean
}

/// The things a path with `*` and `?` stands for. A path without them stands for itself, whether it exists or not.
pub fn expand(path: &str) -> Vec<PathBuf> { expand_all(path).0 }

/// The same, and whether these are certainly all of them: no folder on the way was closed or too full.
pub fn expand_all(path: &str) -> (Vec<PathBuf>, bool) {
    const MOST: usize = 20_000;
    let mut found = vec![PathBuf::new()];
    let mut all = true;
    for part in full(path).components() {
        let name = part.as_os_str().to_string_lossy();
        if !matches!(part, Component::Normal(_)) || !name.contains(['*', '?']) { for f in &mut found { f.push(part); } continue; }
        let mut next = Vec::new();
        for folder in &found {
            let list = match fs::read_dir(folder) { Ok(l) => l, Err(e) => { all &= matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory); continue; } };
            for (i, entry) in list.enumerate() {
                if i == MOST { all = false; break; }
                let Ok(entry) = entry else { all = false; continue };
                let n = entry.file_name();
                let n = n.to_string_lossy();
                if (!n.starts_with('.') || name.starts_with('.')) && fits(&name, &n) { next.push(entry.path()); }
            }
        }
        next.sort();
        all &= next.len() <= MOST;
        next.truncate(MOST);
        found = next;
    }
    (found, all)
}

fn fits(pattern: &str, name: &str) -> bool {
    let low = |s: &str| -> Vec<char> { if cfg!(windows) { s.to_lowercase().chars().collect() } else { s.chars().collect() } };
    let (p, n) = (low(pattern), low(name));
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) && p[i] != '*' { i += 1; j += 1; }
        else if i < p.len() && p[i] == '*' { star = Some((i, j)); i += 1; }
        else if let Some((s, from)) = star { i = s + 1; j = from + 1; star = Some((s, from + 1)); }
        else { return false; }
    }
    p[i..].iter().all(|c| *c == '*')
}

impl Files {
    pub fn relocate(&mut self, from: &[String], to: &str, keep: bool, stop: Stop) -> Result<String> {
        let things = things(from)?;
        let goal = full(to);
        let several = things.len() > 1 || from.iter().any(|f| f.contains(['*', '?']));
        let into = if goal.is_dir() { !(things.len() == 1 && same(&things[0], &goal)) } else { several || to.trim_end().ends_with(['/', '\\']) };
        if into && is_there(&goal) && !goal.is_dir() { bail!("{} is not a folder", goal.display()); }
        // Everything is checked before the first thing moves.
        let mut plan = Vec::new();
        for t in &things {
            let end = if into { goal.join(t.file_name().context("a whole drive cannot be moved")?) } else { goal.clone() };
            if end == *t { bail!("{} is there already", t.display()); }
            if is_there(&end) && !same(t, &end) || plan.iter().any(|(_, e)| *e == end) { bail!("{} exists already, nothing was changed", end.display()); }
            if end.starts_with(t) && t.is_dir() { bail!("{} cannot go into itself", t.display()); }
            plan.push((t.clone(), end));
        }
        let mut done = Vec::new();
        let result = (|| -> Result<()> {
            make_folder(if into { &goal } else { goal.parent().unwrap_or(&goal) }, &mut done)?;
            for (t, end) in plan {
                if stop() { bail!("stopped"); }
                // Somebody else can have put something there since, and for some drives two names are one.
                if is_there(&end) && !same(&t, &end) { bail!("{} exists already", end.display()); }
                if keep {
                    done.push(Back::Copy(end.clone()));
                    copy(&t, &end, stop)?;
                } else {
                    match fs::rename(&t, &end) {
                        Ok(()) => {}
                        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                            if let Err(e) = copy(&t, &end, stop).and_then(|()| if weigh(&t) == weigh(&end) { Ok(()) } else { bail!("the copy is not complete") }) {
                                let _ = remove(&end);
                                return Err(e);
                            }
                            remove(&t)?;
                        }
                        Err(e) => return Err(e).with_context(|| format!("{} could not be moved", t.display())),
                    }
                    done.push(Back::Move { from: end, to: t });
                }
            }
            Ok(())
        })();
        let count = done.iter().filter(|b| !matches!(b, Back::Folder(_))).count();
        if !done.is_empty() { self.steps.push(done); }
        result.with_context(|| format!("{count} of {} done", things.len()))?;
        Ok(format!("{} {count} to {}", if keep { "copied" } else { "moved" }, goal.display()))
    }

    pub fn new_folder(&mut self, to: &str) -> Result<String> {
        let goal = full(to);
        if is_there(&goal) { bail!("{} exists already", goal.display()); }
        let mut done = Vec::new();
        make_folder(&goal, &mut done)?;
        self.steps.push(done);
        Ok(format!("made {}", goal.display()))
    }

    pub fn trash(&mut self, from: &[String], stop: Stop) -> Result<String> {
        let things = things(from)?;
        let mut done = Vec::new();
        let result = things.iter().try_for_each(|t| {
            if stop() { bail!("stopped"); }
            into_bin(t).with_context(|| format!("{} could not be put into the recycle bin", t.display()))?;
            done.push(Back::Restore(t.clone()));
            Ok(())
        });
        let count = done.len();
        if count > 0 { self.steps.push(done); }
        result.with_context(|| format!("{count} of {} done", things.len()))?;
        Ok(format!("put {count} into the recycle bin"))
    }

    /// Reverses the last step that is not reversed yet.
    pub fn undo(&mut self) -> Result<String> {
        let step = self.steps.pop().context("there is no file step to reverse")?;
        let (mut count, mut left) = (0, Vec::new());
        for back in step.into_iter().rev() {
            let done: Result<()> = match &back {
                Back::Move { from, to } => if is_there(to) && !same(from, to) { Err(anyhow::anyhow!("{} exists again", to.display())) } else { fs::rename(from, to).or_else(|_| { copy(from, to, &|| false).map_err(io::Error::other)?; remove(from) }).map_err(Into::into) },
                Back::Copy(p) => if is_there(p) { into_bin(p) } else { Ok(()) },
                // Only when nothing has been put into it since.
                Back::Folder(p) => { let _ = fs::remove_dir(p); continue; }
                Back::Restore(p) => restore(p),
            };
            match done { Ok(()) => count += 1, Err(e) => left.push(e.to_string()) }
        }
        if !left.is_empty() { bail!("{count} brought back, but: {}", left.join("; ")); }
        Ok(format!("brought back {count}"))
    }
}

fn things(from: &[String]) -> Result<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> = Vec::new();
    for f in from {
        let found = expand(f);
        if found.is_empty() || !found.iter().all(|p| is_there(p)) { bail!("{f} does not exist"); }
        for p in found {
            if p.parent().is_none() || home().starts_with(&p) || holds_home(&p) { bail!("{} holds everything of the user and stays where it is", p.display()); }
            if !list.contains(&p) { list.push(p); }
        }
    }
    Ok(list)
}

/// The same thing under two names, for example with another capital letter on Windows. A link is not the thing that it leads to.
fn same(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    if let (Ok(a), Ok(b)) = (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
        use std::os::unix::fs::MetadataExt;
        // On a drive that makes no difference between "a" and "A" both lead to one entry.
        if (a.dev(), a.ino()) == (b.dev(), b.ino()) && (a.is_dir() || a.nlink() == 1) { return true; }
    }
    same_name(&resolved(a), &resolved(b))
}

fn same_name(a: &Path, b: &Path) -> bool { if cfg!(windows) { a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() } else { a == b } }

/// Whether the home folder lies in this one, by whatever way it is named.
fn holds_home(p: &Path) -> bool {
    let (p, home) = (resolved(p), home());
    [fs::canonicalize(&home).unwrap_or_default(), home].iter().any(|h| h.ancestors().any(|a| same_name(&resolved(a), &p)))
}

fn make_folder(p: &Path, done: &mut Vec<Back>) -> Result<()> {
    if p.is_dir() { return Ok(()); }
    if let Some(up) = p.parent() { make_folder(up, done)?; }
    fs::create_dir(p).with_context(|| format!("{} could not be made", p.display()))?;
    done.push(Back::Folder(p.into()));
    Ok(())
}

fn copy(from: &Path, to: &Path, stop: Stop) -> Result<()> {
    if stop() { bail!("stopped"); }
    let kind = fs::symlink_metadata(from)?;
    if kind.is_symlink() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
        #[cfg(not(unix))]
        if fs::metadata(from)?.is_dir() { bail!("{} is a link to another folder", from.display()); } else { fs::copy(from, to)?; }
    } else if kind.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? { let entry = entry?; copy(&entry.path(), &to.join(entry.file_name()), stop)?; }
    } else {
        // Reading a pipe or a device can last for ever.
        if !kind.is_file() { bail!("{} is no file, folder or link", from.display()); }
        if is_there(to) { bail!("{} exists already", to.display()); }
        fs::copy(from, to).with_context(|| format!("{} could not be copied", from.display()))?;
    }
    // Pictures stay from the day when they were taken, and a private folder stays private. Windows does that itself.
    #[cfg(unix)]
    if !kind.is_symlink() {
        let _ = fs::set_permissions(to, kind.permissions());
        let _ = kind.modified().and_then(|m| fs::File::open(to)?.set_modified(m));
    }
    Ok(())
}

/// Number of files and their size, to see whether a copy is complete.
fn weigh(p: &Path) -> (u64, u64) {
    let Ok(kind) = fs::symlink_metadata(p) else { return (0, 0) };
    if !kind.is_dir() { return (1, if kind.is_symlink() { 0 } else { kind.len() }); }
    fs::read_dir(p).into_iter().flatten().flatten().map(|e| weigh(&e.path())).fold((1, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

fn remove(p: &Path) -> io::Result<()> { if fs::symlink_metadata(p)?.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) } }

#[cfg(any(target_os = "linux", windows))]
fn into_bin(p: &Path) -> Result<()> {
    #[cfg(windows)]
    anyhow::ensure!(has_bin(p), "this drive has no recycle bin, nothing was removed");
    Ok(trash::delete(p)?)
}

/// Windows keeps a recycle bin only on drives that are built in or behave like it. From a memory stick or the network it removes files for good.
#[cfg(windows)]
fn has_bin(p: &Path) -> bool {
    use windows::{Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW}, core::{HSTRING, PCWSTR}};
    const FIXED: u32 = 3;
    let mut root = [0; 261];
    unsafe { GetVolumePathNameW(&HSTRING::from(p.parent().unwrap_or(p).as_os_str()), &mut root).is_ok() && GetDriveTypeW(PCWSTR(root.as_ptr())) == FIXED }
}

#[cfg(any(target_os = "linux", windows))]
fn restore(p: &Path) -> Result<()> {
    let wanted = resolved(p);
    let item = trash::os_limited::list()?.into_iter().filter(|i| same_name(&resolved(&i.original_path()), &wanted)).max_by_key(|i| i.time_deleted)
        .with_context(|| format!("{} is no longer in the recycle bin", p.display()))?;
    trash::os_limited::restore_all([item]).map_err(|e| anyhow::anyhow!("{} could not be brought back ({e})", p.display()))
}

/// With links in its folder followed, because that is how the recycle bin remembers it.
fn resolved(p: &Path) -> PathBuf {
    match (p.parent().and_then(|f| fs::canonicalize(f).ok()), p.file_name()) { (Some(folder), Some(name)) => folder.join(name), _ => p.into() }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn into_bin(_: &Path) -> Result<()> { bail!("this system has no recycle bin") }

#[cfg(not(any(target_os = "linux", windows)))]
fn restore(_: &Path) -> Result<()> { bail!("this system has no recycle bin") }

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own inside the home folder, because the recycle bin works per drive.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let p = home().join(format!(".dive-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn file(&self, name: &str, text: &str) { let p = self.0.join(name); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, text).unwrap(); }
        fn at(&self, name: &str) -> String { self.0.join(name).to_string_lossy().into_owned() }
        fn has(&self, name: &str) -> bool { is_there(&self.0.join(name)) }
    }

    impl Drop for Place { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    const GO_ON: Stop = &|| false;

    #[cfg(unix)]
    #[test]
    fn a_copy_keeps_the_dates_and_ends() {
        use std::{os::unix::fs::PermissionsExt, time::{Duration, SystemTime}};
        let p = Place::new("dates");
        p.file("a/b.jpg", "x");
        let old = SystemTime::now() - Duration::from_secs(400 * 24 * 3600);
        for n in ["a/b.jpg", "a"] { fs::File::open(p.at(n)).unwrap().set_modified(old).unwrap(); }
        fs::set_permissions(p.at("a"), fs::Permissions::from_mode(0o700)).unwrap();
        copy(Path::new(&p.at("a")), Path::new(&p.at("c")), GO_ON).unwrap();
        for n in ["c", "c/b.jpg"] { let d = fs::metadata(p.at(n)).unwrap().modified().unwrap(); assert!(d < SystemTime::now() - Duration::from_secs(399 * 24 * 3600), "{n}"); }
        assert_eq!(fs::metadata(p.at("c")).unwrap().permissions().mode() & 0o777, 0o700);
        // Nobody writes into this one.
        assert!(std::process::Command::new("mkfifo").arg(p.at("a/pipe")).status().unwrap().success());
        assert!(copy(Path::new(&p.at("a")), Path::new(&p.at("d")), GO_ON).unwrap_err().to_string().contains("is no file"));
    }

    #[test]
    fn moving_several_into_a_new_folder_and_back() {
        let (p, mut f) = (Place::new("move"), Files::default());
        for n in ["a.pdf", "b.pdf", "c.txt"] { p.file(n, n); }
        f.relocate(&[p.at("*.pdf")], &p.at("papers/2026"), false, GO_ON).unwrap();
        assert!(p.has("papers/2026/a.pdf") && p.has("papers/2026/b.pdf") && !p.has("a.pdf") && p.has("c.txt"));
        f.undo().unwrap();
        assert!(p.has("a.pdf") && p.has("b.pdf") && !p.has("papers"));
        assert!(f.undo().is_err());
    }

    #[test]
    fn nothing_is_overwritten_and_nothing_moves_when_one_would_be() {
        let (p, mut f) = (Place::new("keep"), Files::default());
        for n in ["a", "b", "to/b"] { p.file(n, n); }
        assert!(f.relocate(&[p.at("a"), p.at("b")], &p.at("to"), false, GO_ON).is_err());
        assert!(p.has("a") && p.has("b") && !p.has("to/a"));
        assert_eq!(fs::read_to_string(p.0.join("to/b")).unwrap(), "to/b");
        assert!(f.relocate(&[p.at("a")], &p.at("b"), true, GO_ON).is_err());
        assert!(f.relocate(&[p.at("to")], &p.at("to/inner"), false, GO_ON).is_err());
        assert!(f.relocate(&[p.at("nothing")], &p.at("to"), false, GO_ON).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_the_file_it_leads_to() {
        let (p, mut f) = (Place::new("link"), Files::default());
        p.file("papers/report.pdf", "all of it");
        p.file("desk/x", "x");
        std::os::unix::fs::symlink(p.0.join("papers/report.pdf"), p.0.join("desk/report.pdf")).unwrap();
        for keep in [false, true] { assert!(f.relocate(&[p.at("desk/report.pdf")], &p.at("papers"), keep, GO_ON).is_err()); }
        // A copy that was never made is not thrown away later.
        assert!(f.undo().is_err());
        assert_eq!(fs::read_to_string(p.0.join("papers/report.pdf")).unwrap(), "all of it");
        // Two names for one folder are no reason to refuse.
        std::os::unix::fs::symlink(p.0.join("papers"), p.0.join("also")).unwrap();
        assert!(f.relocate(&[p.at("also")], &p.at("papers"), false, GO_ON).is_ok() && p.has("papers/also"));
        assert!(same(&p.0.join("papers/report.pdf"), &p.0.join("papers/also/report.pdf")));
    }

    #[test]
    fn what_came_in_between_stays() {
        let (p, mut f) = (Place::new("between"), Files::default());
        for n in ["a", "b", "to/x"] { p.file(n, n); }
        // While the first one is on its way, somebody puts a "b" there.
        let asked = std::cell::Cell::new(0);
        let stop = || { asked.set(asked.get() + 1); if asked.get() == 2 { p.file("to/b", "somebody else's"); } false };
        assert!(f.relocate(&[p.at("a"), p.at("b")], &p.at("to"), false, &stop).is_err());
        assert_eq!((fs::read_to_string(p.0.join("to/b")).unwrap().as_str(), p.has("b")), ("somebody else's", true));
        f.undo().unwrap();
        assert!(p.has("a") && p.has("to/b"));
    }

    #[test]
    fn renaming_and_copying() {
        let (p, mut f) = (Place::new("name"), Files::default());
        p.file("notes/one.txt", "1");
        f.relocate(&[p.at("notes")], &p.at("old notes"), false, GO_ON).unwrap();
        assert!(p.has("old notes/one.txt") && !p.has("notes"));
        f.relocate(&[p.at("old notes")], &p.at("copy"), true, GO_ON).unwrap();
        assert!(p.has("copy/one.txt") && p.has("old notes/one.txt"));
        f.undo().unwrap();
        assert!(!p.has("copy") && p.has("old notes/one.txt"));
        f.undo().unwrap();
        assert!(p.has("notes/one.txt") && !p.has("old notes"));
    }

    #[test]
    fn out_of_the_bin_again() {
        let (p, mut f) = (Place::new("bin"), Files::default());
        p.file("a.txt", "first");
        p.file("d/b.txt", "inside");
        f.trash(&[p.at("a.txt"), p.at("d")], GO_ON).unwrap();
        assert!(!p.has("a.txt") && !p.has("d"));
        // The newest one counts when the same name was thrown away twice.
        p.file("a.txt", "second");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        f.trash(&[p.at("a.txt")], GO_ON).unwrap();
        f.undo().unwrap();
        assert_eq!(fs::read_to_string(p.0.join("a.txt")).unwrap(), "second");
        fs::remove_file(p.0.join("a.txt")).unwrap();
        f.undo().unwrap();
        assert_eq!(fs::read_to_string(p.0.join("a.txt")).unwrap(), "first");
        assert_eq!(fs::read_to_string(p.0.join("d/b.txt")).unwrap(), "inside");
    }

    #[test]
    fn the_home_folder_stays() {
        let mut f = Files::default();
        for path in ["~", "/", "~/..", "$HOME/"] { assert!(f.trash(&[path.into()], GO_ON).is_err(), "{path}"); }
        #[cfg(unix)]
        {
            let p = Place::new("home");
            std::os::unix::fs::symlink(home().parent().unwrap(), p.0.join("way")).unwrap();
            let around = p.0.join("way").join(home().file_name().unwrap());
            assert!(holds_home(&around) && !holds_home(&p.0.join("way")) && !holds_home(&p.0));
        }
    }

    #[test]
    fn names_with_stars() {
        assert!(fits("*.pdf", "a.pdf") && fits("a*b*c", "aXbYc") && fits("?.txt", "a.txt") && fits("*", "x"));
        assert!(!fits("*.pdf", "a.pdf.txt") && !fits("a*c", "ab") && !fits("?", ""));
        assert_eq!(full("~/a/../b"), home().join("b"));
        assert_eq!(expand("~/not/here"), [home().join("not/here")]);
    }
}
