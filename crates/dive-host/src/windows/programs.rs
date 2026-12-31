//! Finds installed programs by the names people use for them, and opens files and addresses with the programs the user has chosen.

use std::{fs, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc}, thread::sleep, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND},
        Storage::EnhancedStorage::PKEY_Link_TargetParsingPath,
        System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
        UI::{
            Shell::{
                ASSOCF, ASSOCF_IS_PROTOCOL, ASSOCF_NONE, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE, AssocIsDangerous, AssocQueryStringW, BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_ComputerFolder,
                FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_RecycleBinFolder, FOLDERID_Videos, IEnumShellItems, ILFree, IShellItem,
                IShellItem2, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST, SEE_MASK_NOASYNC, SHCreateItemInKnownFolder, SHELLEXECUTEINFOW, SHGetIDListFromObject, SHGetKnownFolderItem, SHGetKnownFolderPath, SIGDN,
                SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteExW,
            },
            WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL},
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, PWSTR},
};

use super::{desk::{self, Desk}, input, lock, taken, wide};
use crate::{Window, folders::place};

/// How long Windows may take. It answers late when it shows a question of its own.
const PATIENCE: Duration = Duration::from_secs(20);

/// Files that run something as soon as they are opened, beyond those that Windows itself calls dangerous.
const RUNS: [&str; 34] = [
    "ahk", "appinstaller", "application", "appref-ms", "appx", "appxbundle", "bat", "cmd", "com", "cpl", "exe", "hta", "jar", "js", "jse", "lnk", "msc", "msi", "msix", "msixbundle", "pif", "ps1", "ps1xml",
    "psm1", "py", "pyw", "rb", "reg", "scr", "settingcontent-ms", "url", "vbe", "vbs", "wsf",
];

struct Program { item: IShellItem, about: About }

/// What the start menu knows: the name, the model id of the program, and the file behind it if there is one.
#[derive(Clone, Default)]
struct About { name: String, id: String, file: String }

/// The start menu as it was read last. Reading it takes a slow computer more than a second.
static KNOWN: Mutex<Option<(Arc<Vec<About>>, Instant)>> = Mutex::new(None);
/// So long it stays as it is, however often a program is opened.
const FRESH: Duration = Duration::from_secs(60);
/// From here on a program fits so well that nothing newer has to be looked for.
const SURE: u32 = 80;

impl About {
    fn stem(&self) -> String { Path::new(&self.file).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default() }
}

fn score(p: &About, wanted: &str) -> u32 {
    let (name, binary) = (p.name.to_lowercase(), p.stem());
    let found = if name == wanted || binary == wanted { 100 }
        else if name.starts_with(wanted) || binary.starts_with(wanted) { 80 }
        else if name.contains(wanted) || (name.chars().count() > 2 && wanted.contains(&name)) { 60 }
        else {
            let words = format!("{name} {} {binary}", p.id.to_lowercase());
            let parts: Vec<&str> = wanted.split_whitespace().filter(|w| w.chars().count() > 2).collect();
            let hits = parts.iter().filter(|w| words.contains(**w)).count();
            if !parts.is_empty() && hits == parts.len() { 40 } else { (hits * 10) as u32 }
        };
    // The start menu is full of things around a program that nobody means who says its name.
    let side = ["settings", "preferences", "rename", "help", "manual", "documentation", "readme", "website", "release notes", "license", "faq", "repair", "safe mode"];
    if found < 100 && side.iter().any(|w| name.contains(w) && !wanted.contains(w)) { found / 2 } else { found }
}

fn removes_something(p: &About) -> bool {
    let name = p.name.to_lowercase();
    ["uninstall", "remove ", "deinstall", "désinstall", "desinstal", "إلغاء تثبيت", "إزالة"].iter().any(|w| name.contains(w)) || p.stem().starts_with("unins")
}

/// The user's own choice for a purpose: the ending of a file or the beginning of an address, and whether it is the latter.
fn kind_of(purpose: &str) -> Option<(&'static str, bool)> {
    Some(match purpose {
        "browser" | "web browser" | "internet" | "internet browser" => ("https", true),
        "text editor" | "editor" | "notepad" => (".txt", false),
        "mail" | "email" | "e-mail" | "mail program" => ("mailto", true),
        "image viewer" | "picture viewer" | "photos" => (".png", false),
        "pdf reader" | "pdf viewer" | "document viewer" => (".pdf", false),
        "music player" | "audio player" => (".mp3", false),
        "video player" => (".mp4", false),
        _ => return None,
    })
}

/// Parts of Windows itself. Their names depend on the language, their ids do not. The first one that is there is meant.
fn part_of_windows(purpose: &str) -> &'static [&'static str] {
    match purpose {
        "file manager" | "files" | "file browser" | "file explorer" | "explorer" => &["microsoft.windows.explorer"],
        "settings" | "system settings" | "windows settings" | "pc settings" => &["windows.immersivecontrolpanel"],
        "control panel" => &["microsoft.windows.controlpanel"],
        "task manager" => &["taskmgr"],
        "terminal" | "console" | "command line" | "shell" => &["microsoft.windowsterminal", "cmd.exe"],
        "command prompt" | "cmd" => &["cmd.exe"],
        "calculator" => &["microsoft.windowscalculator"],
        "clock" | "alarm" | "timer" => &["microsoft.windowsalarms"],
        "store" | "app store" | "microsoft store" => &["microsoft.windowsstore"],
        _ => &[],
    }
}

fn text_from(item: &IShellItem, kind: SIGDN) -> String { unsafe { item.GetDisplayName(kind) }.map(taken).unwrap_or_default() }

/// Everything in the start menu, store apps too.
fn installed() -> Result<Vec<Program>> {
    let mut all = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).context("the list of programs could not be read")?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).context("the list of programs could not be read")?;
        loop {
            let (mut some, mut n) = ([const { None::<IShellItem> }; 32], 0);
            if items.Next(&mut some, Some(&mut n)).is_err() || n == 0 { break; }
            all.extend(some.into_iter().flatten().map(|item| {
                let file = item.cast::<IShellItem2>().and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath)).map(taken).unwrap_or_default();
                Program { about: About { name: text_from(&item, SIGDN_NORMALDISPLAY), id: text_from(&item, SIGDN_PARENTRELATIVEPARSING), file }, item }
            }));
        }
    }
    *lock(&KNOWN) = Some((all.iter().map(|p| p.about.clone()).collect::<Vec<_>>().into(), Instant::now()));
    Ok(all)
}

/// Reads the start menu in the background, after a pause in which the computer may have more important things to do.
pub fn learn(after: Duration) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) { return; }
    let started = for_the_shell("programs", move || {
        sleep(after);
        let _ = installed();
        BUSY.store(false, Ordering::Release);
    });
    if started.is_err() { BUSY.store(false, Ordering::Release); }
}

/// The shell wants a thread that was prepared for it.
fn for_the_shell(name: &str, f: impl FnOnce() + Send + 'static) -> Result<()> {
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        f();
        if ready { unsafe { CoUninitialize() }; }
    })?;
    Ok(())
}

fn association(flags: ASSOCF, what: ASSOCSTR, kind: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut n = text.len() as u32;
    unsafe { AssocQueryStringW(flags, what, &HSTRING::from(kind), PCWSTR::null(), Some(PWSTR(text.as_mut_ptr())), &mut n) }.ok().ok()?;
    Some(wide(&text)).filter(|t| !t.is_empty())
}

/// Finds the program that the user has chosen for a purpose.
fn chosen(all: &[&About], purpose: &str) -> Option<usize> {
    for id in part_of_windows(purpose) {
        if let Some(i) = all.iter().position(|p| p.id.to_lowercase().contains(id) || p.file.to_lowercase().contains(id)) { return Some(i); }
    }
    let (kind, address) = kind_of(purpose)?;
    let flags = if address { ASSOCF_IS_PROTOCOL } else { ASSOCF_NONE };
    let by_id = association(flags, ASSOCSTR_APPID, kind).and_then(|id| all.iter().position(|p| p.id.eq_ignore_ascii_case(&id)));
    by_id.or_else(|| association(flags, ASSOCSTR_EXECUTABLE, kind).and_then(|file| all.iter().position(|p| p.file.eq_ignore_ascii_case(&file))))
}

enum Goal { Address(String), Path(PathBuf), Name(String) }

/// What is meant, without looking at the disk. `value` gives the variables of the environment.
fn goal(target: &str, value: impl Fn(&str) -> Option<String>) -> Result<Goal> {
    let target = target.trim().trim_matches('"');
    if target.is_empty() { bail!("nothing to open"); }
    if target.chars().any(char::is_control) { bail!("a name on one line is needed"); }
    let lower = target.to_lowercase();
    if ["http://", "https://", "mailto:", "ms-settings:"].iter().any(|p| lower.starts_with(p)) {
        // Programs get the address on their command line, where a quote would end it.
        return Ok(Goal::Address(target.replace('"', "%22").replace(' ', "%20")));
    }
    let home = value("USERPROFILE").unwrap_or_default();
    let path = match target.strip_prefix("~/").or_else(|| target.strip_prefix("~\\")) {
        Some(rest) => Path::new(&home).join(rest),
        None if target == "~" => PathBuf::from(&home),
        // A drive without a slash would mean the folder last used on it.
        None if matches!(target.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':']) => format!("{target}\\").into(),
        None => expand(target, &value).into(),
    };
    if path.is_absolute() { Ok(Goal::Path(path.to_string_lossy().replace('/', "\\").into())) } else { Ok(Goal::Name(target.into())) }
}

/// Puts in the values of variables such as %APPDATA%. Unknown ones stay as they are.
fn expand(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%').and_then(|(name, tail)| value(name).map(|v| (v, tail))) {
            Some((v, tail)) => { out.push_str(&v); rest = tail; }
            None => { out.push('%'); rest = after; }
        }
    }
    out + rest
}

/// The user's folders may lie elsewhere, for example in a synchronised folder.
fn moved(path: &Path) -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE").ok()?;
    let mut parts = path.strip_prefix(home).ok()?.components();
    let folder = known_folder(&parts.next()?.as_os_str().to_string_lossy())?;
    Some(folder.join(parts.as_path()))
}

pub(crate) fn known_folder(name: &str) -> Option<PathBuf> {
    let id: &GUID = match name.to_lowercase().as_str() {
        "desktop" => &FOLDERID_Desktop, "documents" => &FOLDERID_Documents, "downloads" => &FOLDERID_Downloads,
        "pictures" => &FOLDERID_Pictures, "music" => &FOLDERID_Music, "videos" => &FOLDERID_Videos,
        _ => return None,
    };
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(taken).filter(|p| !p.is_empty()).map(Into::into)
}

/// Places that Windows knows by itself, most of them on no disk.
fn corner(name: &str) -> Option<&'static GUID> {
    match name {
        "recycle bin" | "trash" | "trash can" | "bin" => Some(&FOLDERID_RecycleBinFolder),
        "this pc" | "my computer" | "computer" | "drives" => Some(&FOLDERID_ComputerFolder),
        "home folder" | "home directory" | "user folder" => Some(&FOLDERID_Profile),
        _ => None,
    }
}

/// Opening such a file means running it. That goes through a command, for which the user is asked.
fn runs(path: &Path) -> bool {
    let ending = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // Windows ignores dots and blanks at the end of a name, and a link may hide what it leads to.
    let plain = PathBuf::from(path.to_string_lossy().trim_end_matches([' ', '.']));
    let real = fs::canonicalize(path).unwrap_or_else(|_| plain.clone());
    !real.is_dir() && [ending(&plain), ending(&real)].iter().any(|e| RUNS.contains(&e.as_str()) || (!e.is_empty() && unsafe { AssocIsDangerous(&HSTRING::from(format!(".{e}"))) }.as_bool()))
}

pub fn open(target: &str) -> Result<String> {
    let goal = goal(target, |n| std::env::var(n).ok())?;
    let (tell, answer) = mpsc::channel();
    // It may stop at a question that Windows shows.
    for_the_shell("open", move || { let _ = tell.send(go(goal)); })?;
    answer.recv_timeout(PATIENCE).unwrap_or_else(|_| bail!("Windows has not opened it yet. Perhaps it asks something on the screen"))
}

fn go(goal: Goal) -> Result<String> {
    let desk = Desk::default();
    let before = desk.list().unwrap_or_default();
    let name = match goal {
        Goal::Address(a) => { start(Start::File(&a))?; a }
        Goal::Path(path) => open_path(path)?,
        Goal::Name(name) => {
            let wanted = name.to_lowercase();
            match (corner(&wanted), place(&wanted).and_then(known_folder)) {
                (Some(id), _) => open_corner(id)?,
                (None, Some(folder)) => open_path(folder)?,
                _ => open_program(&name, &wanted)?,
            }
        }
    };
    let opened = format!("opened {name}");
    std::thread::Builder::new().name("bring forward".into()).spawn(move || bring_forward(&desk, &before, &name))?;
    Ok(opened)
}

fn open_program(name: &str, wanted: &str) -> Result<String> {
    let known = lock(&KNOWN).clone();
    if let Some((all, read)) = known && let Some((i, _)) = best(&all.iter().collect::<Vec<_>>(), wanted).filter(|(_, fits)| *fits >= SURE)
        && let Ok(item) = unsafe { SHCreateItemInKnownFolder::<_, IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, &HSTRING::from(&all[i].id)) } {
        start(Start::Item(&item))?;
        // A program that was installed in the meantime may fit even better. It is known the next time.
        if read.elapsed() > FRESH { learn(Duration::from_secs(3)); }
        return Ok(all[i].name.clone());
    }
    let all = installed()?;
    let Some(p) = best(&all.iter().map(|p| &p.about).collect::<Vec<_>>(), wanted).map(|(i, _)| &all[i]) else {
        let names: Vec<_> = all.iter().filter(|p| !removes_something(&p.about)).take(40).map(|p| p.about.name.as_str()).collect();
        bail!("no program called \"{name}\". Installed: {}", names.join(", "));
    };
    start(Start::Item(&p.item))?;
    Ok(p.about.name.clone())
}

/// The one that is meant, and how well it fits.
fn best(all: &[&About], wanted: &str) -> Option<(usize, u32)> { choose(all, chosen(all, wanted), wanted) }

/// Of two that fit equally well the shorter name is the program, and the longer one something around it.
fn choose(all: &[&About], chosen: Option<usize>, wanted: &str) -> Option<(usize, u32)> {
    let asked = wanted.contains("install") || wanted.contains("remove");
    let rank = |i: usize, p: &About| if chosen == Some(i) { 200 } else if removes_something(p) && !asked { 0 } else { score(p, wanted) };
    let fits = all.iter().enumerate().map(|(i, p)| (i, rank(i, p), p.name.chars().count())).filter(|(_, rank, _)| *rank >= 20);
    fits.min_by_key(|(_, rank, length)| (std::cmp::Reverse(*rank), *length)).map(|(i, rank, _)| (i, rank))
}

fn open_corner(id: &GUID) -> Result<String> {
    let item: IShellItem = unsafe { SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None) }.context("Windows does not find it")?;
    start(Start::Item(&item))?;
    Ok(text_from(&item, SIGDN_NORMALDISPLAY))
}

fn open_path(path: PathBuf) -> Result<String> {
    let path = moved(&path).filter(|p| p.exists()).unwrap_or(path);
    let shown = path.display().to_string();
    if !path.exists() { bail!("{shown} does not exist"); }
    if runs(&path) { bail!("{shown} would run a program. Use a command for that, so that the user is asked first"); }
    start(Start::File(&shown))?;
    Ok(shown)
}

enum Start<'a> { File(&'a str), Item(&'a IShellItem) }

fn start(what: Start) -> Result<()> {
    // Whoever had the last input may put windows in front, and may pass this on to the new program.
    input::touch();
    let _ = unsafe { AllowSetForegroundWindow(u32::MAX) };
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, nShow: SW_SHOWNORMAL.0, ..Default::default() };
    let done = match what {
        Start::File(f) => { let f = HSTRING::from(f); info.lpFile = PCWSTR(f.as_ptr()); unsafe { ShellExecuteExW(&mut info) } }
        Start::Item(item) => unsafe {
            let id = SHGetIDListFromObject(item).context("the program could not be started")?;
            (info.fMask, info.lpIDList) = (info.fMask | SEE_MASK_IDLIST, id.cast());
            let done = ShellExecuteExW(&mut info);
            ILFree(Some(id));
            done
        },
    };
    match done {
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => bail!("somebody at the computer said no to the question of Windows"),
        Err(e) if e.code() == ERROR_NO_ASSOCIATION.to_hresult() => bail!("no program is chosen for this kind of file"),
        Err(e) if [ERROR_FILE_NOT_FOUND.to_hresult(), ERROR_PATH_NOT_FOUND.to_hresult()].contains(&e.code()) => bail!("Windows does not find it"),
        done => done.context("Windows could not open it"),
    }
}

/// New windows sometimes stay behind the others. Once, and only while nobody has gone on to something else, they are brought forward.
fn bring_forward(desk: &Desk, before: &[Window], name: &str) {
    let _pixels = super::Pixels::real();
    let (start, old) = (Instant::now(), before.iter().find(|w| w.front).map(|w| w.id));
    let mut seen: Option<(u64, Instant)> = None;
    while start.elapsed() < Duration::from_secs(8) {
        sleep(Duration::from_millis(100));
        let Ok(now) = desk.list() else { continue };
        if now.iter().find(|w| w.front).map(|w| w.id) != old { return; }
        let new = now.iter().find(|w| !before.iter().any(|b| b.id == w.id));
        // Programs that were running already only show their old window again.
        let known = |w: &&Window| Some(w.id) != old && (w.app.eq_ignore_ascii_case(name) || w.title.eq_ignore_ascii_case(name));
        let Some(w) = new.or_else(|| now.iter().find(known).filter(|_| start.elapsed() > Duration::from_millis(1500))) else { continue };
        // It gets a moment to come forward by itself.
        match seen {
            Some((id, since)) if id == w.id => if since.elapsed() > Duration::from_millis(300) { let _ = desk::focus(w.id); return; },
            _ => seen = Some((w.id, Instant::now())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(name: &str, id: &str, file: &str) -> About { About { name: name.into(), id: id.into(), file: file.into() } }

    fn menu() -> Vec<About> {
        vec![
            about("Uninstall Firefox", "Mozilla.Uninstall", r"C:\Program Files\Mozilla Firefox\uninstall\helper.exe"),
            about("Firefox Help", "firefox.help", ""),
            about("Firefox Private Browsing", "308046B0AF4A39CB;PrivateBrowsingAUMID", r"C:\Program Files\Mozilla Firefox\private_browsing.exe"),
            about("Firefox", "308046B0AF4A39CB", r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            about("Rechner", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", ""),
            about("Visual Studio Code", "Microsoft.VisualStudioCode", r"C:\Program Files\Microsoft VS Code\Code.exe"),
            about("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App", ""),
            about("PaintBrush Settings", "x", ""),
        ]
    }

    fn found(wanted: &str) -> Option<String> { let all = menu(); choose(&all.iter().collect::<Vec<_>>(), None, wanted).map(|(i, _)| all[i].name.clone()) }

    #[test]
    fn finds_by_name_file_or_id() {
        assert_eq!(found("firefox").as_deref(), Some("Firefox"));
        assert_eq!(found("code").as_deref(), Some("Visual Studio Code"));
        assert_eq!(found("visual studio").as_deref(), Some("Visual Studio Code"));
        assert_eq!(found("calculator").as_deref(), Some("Rechner"));
        assert_eq!(found("the firefox browser").as_deref(), Some("Firefox"));
        assert_eq!(found("paint").as_deref(), Some("Paint"));
        assert_eq!(found("blender"), None);
    }

    #[test]
    fn nothing_is_uninstalled_by_accident() {
        assert_eq!(found("uninstall firefox").as_deref(), Some("Uninstall Firefox"));
        assert_eq!(found("firefox help").as_deref(), Some("Firefox Help"));
        assert_eq!(choose(&[&about("Uninstall Gimp", "x", r"C:\Gimp\unins000.exe")], None, "gimp"), None);
        assert!(removes_something(&about("Aufräumen", "x", r"C:\X\unins000.exe")));
    }

    #[test]
    fn the_users_choice_wins() {
        let menu = menu();
        let all: Vec<&About> = menu.iter().collect();
        assert_eq!(choose(&all, Some(6), "firefox"), Some((6, 200)));
        // What only sounds a little like it is looked for in a new list first.
        assert!(choose(&all, None, "firefox").is_some_and(|(_, fits)| fits >= SURE) && choose(&all, None, "the firefox browser").is_some_and(|(_, fits)| fits < SURE));
        assert_eq!((kind_of("web browser"), kind_of("notepad"), kind_of("spreadsheet")), (Some(("https", true)), Some((".txt", false)), None));
        assert_eq!(part_of_windows("files"), ["microsoft.windows.explorer"]);
    }

    #[test]
    fn same_rules_as_on_linux() {
        let p = about("Mousepad", "org.xfce.mousepad text editor", r"C:\Mousepad\mousepad.exe");
        assert_eq!((score(&p, "mousepad"), score(&p, "mouse"), score(&p, "text editor"), score(&p, "browser")), (100, 80, 40, 0));
        let side = about("Mousepad Settings", "text editor", r"C:\Mousepad\other.exe");
        assert!(score(&side, "text editor") < score(&p, "text editor"));
        assert_eq!(score(&side, "mousepad settings"), 100);
    }

    fn value(name: &str) -> Option<String> { match name { "USERPROFILE" => Some(r"C:\Users\me".into()), "APPDATA" => Some(r"C:\Users\me\AppData\Roaming".into()), _ => None } }

    fn path(target: &str) -> Option<String> { match goal(target, value) { Ok(Goal::Path(p)) => Some(p.display().to_string()), _ => None } }

    #[test]
    fn paths_are_told_from_names() {
        assert_eq!(path("~/Downloads/a b.pdf").as_deref(), Some(r"C:\Users\me\Downloads\a b.pdf"));
        assert_eq!(path(r"%APPDATA%\x.txt").as_deref(), Some(r"C:\Users\me\AppData\Roaming\x.txt"));
        assert_eq!(path("D:/Pictures").as_deref(), Some(r"D:\Pictures"));
        assert_eq!(path("\"C:\\Program Files\"").as_deref(), Some(r"C:\Program Files"));
        assert_eq!(path("d:").as_deref(), Some(r"d:\"));
        // A slash alone means the current drive, which nobody here knows.
        for name in ["notepad", "100% fun", "/etc", "%NOPE%"] { assert!(matches!(goal(name, value), Ok(Goal::Name(_))), "{name}"); }
        assert!(goal("  ", value).is_err() && goal("a\nb", value).is_err());
    }

    #[test]
    fn addresses_cannot_end_the_command_line() {
        let Ok(Goal::Address(a)) = goal("https://example.org/a b\" --x", value) else { panic!("not an address") };
        assert_eq!(a, "https://example.org/a%20b%22%20--x");
        assert!(matches!(goal("HTTPS://example.org", value), Ok(Goal::Address(_))));
        for other in ["file:///C:/x.txt", "shell:startup", "tel:123"] { assert!(matches!(goal(other, value), Ok(Goal::Name(_))), "{other}"); }
    }

    #[test]
    fn variables_are_filled_in() {
        assert_eq!(expand(r"%APPDATA%\a", value), r"C:\Users\me\AppData\Roaming\a");
        assert_eq!(expand("50% of %NOPE% and 5%", value), "50% of %NOPE% and 5%");
    }

    #[test]
    fn places_are_not_programs() {
        assert!(corner("recycle bin").is_some() && corner("this pc").is_some() && corner("computer management").is_none());
    }
}
