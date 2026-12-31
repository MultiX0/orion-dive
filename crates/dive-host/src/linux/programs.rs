//! Finds installed programs by the names people use for them.

use std::{fs, os::unix::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}};

use anyhow::{Context, Result, anyhow, bail};

use crate::folders;

struct Program { file: String, name: String, words: String, exec: String, terminal: bool }

fn folders() -> Vec<PathBuf> {
    let home = std::env::var("XDG_DATA_HOME").unwrap_or_else(|_| format!("{}/.local/share", std::env::var("HOME").unwrap_or_default()));
    let rest = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(home).chain(rest.split(':').map(String::from)).map(|p| Path::new(&p).join("applications")).collect()
}

fn parse(entry: &str) -> Option<Program> {
    let (mut name, mut exec, mut words, mut terminal, mut inside) = (String::new(), String::new(), String::new(), false, false);
    for line in entry.lines() {
        if line.starts_with('[') { inside = line == "[Desktop Entry]"; continue; }
        let (true, Some((key, value))) = (inside, line.split_once('=')) else { continue };
        match key {
            "Name" => name = value.into(),
            "Exec" => exec = value.into(),
            "NoDisplay" | "Hidden" if value == "true" => return None,
            "Terminal" => terminal = value == "true",
            "Type" if value != "Application" => return None,
            k if ["Name[", "GenericName", "Keywords"].iter().any(|p| k.starts_with(p)) => { words.push_str(value); words.push(' '); }
            _ => {}
        }
    }
    (!name.is_empty() && !exec.is_empty()).then_some(Program { file: String::new(), name, words: words.to_lowercase(), exec, terminal })
}

fn all() -> Vec<Program> {
    folders().iter().filter_map(|f| fs::read_dir(f).ok()).flatten().flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "desktop"))
        .filter_map(|f| Some(Program { file: f.file_name().to_string_lossy().into_owned(), ..parse(&fs::read_to_string(f.path()).ok()?)? })).collect()
}

fn score(p: &Program, wanted: &str) -> u32 {
    let name = p.name.to_lowercase();
    let binary = p.exec.split_whitespace().next().and_then(|e| Path::new(e).file_name()).map(|b| b.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name == wanted || binary == wanted { return 100; }
    if name.starts_with(wanted) || binary.starts_with(wanted) { return 80; }
    if name.contains(wanted) || wanted.contains(&name) { return 60; }
    let parts: Vec<&str> = wanted.split_whitespace().filter(|w| w.len() > 2).collect();
    let hits = parts.iter().filter(|w| p.words.contains(**w) || name.contains(**w)).count();
    let found = if !parts.is_empty() && hits == parts.len() { 40 } else { (hits * 10) as u32 };
    // "Text editor settings" also mentions a text editor.
    let side = ["settings", "preferences", "rename"].iter().any(|w| name.contains(w) && !wanted.contains(w));
    if side { found / 2 } else { found }
}

/// The user's own choice for a purpose, as the system knows it.
fn chosen_for(purpose: &str) -> Option<String> {
    let kind = match purpose {
        "browser" | "web browser" | "internet" | "internet browser" => "x-scheme-handler/https",
        "text editor" | "editor" | "notepad" => "text/plain",
        "file manager" | "files" | "file browser" | "file explorer" => "inode/directory",
        "mail" | "email" | "e-mail" | "mail program" => "x-scheme-handler/mailto",
        "image viewer" | "picture viewer" | "photos" => "image/png",
        "pdf reader" | "pdf viewer" | "document viewer" => "application/pdf",
        "music player" | "audio player" => "audio/mpeg",
        "video player" => "video/mp4",
        _ => return None,
    };
    let out = Command::new("xdg-mime").args(["query", "default", kind]).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// As it is set up on this desktop. One that is switched off there points to the home folder itself.
pub(crate) fn known_folder(name: &str) -> Option<PathBuf> {
    let (key, usual) = match name {
        "desktop" => ("DESKTOP", "Desktop"), "documents" => ("DOCUMENTS", "Documents"), "downloads" => ("DOWNLOAD", "Downloads"),
        "pictures" => ("PICTURES", "Pictures"), "music" => ("MUSIC", "Music"), "videos" => ("VIDEOS", "Videos"),
        _ => return None,
    };
    let home = home();
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let list = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    Some(set_up(&list, key, &home).unwrap_or_else(|| home.join(usual))).filter(|p| *p != home)
}

fn set_up(list: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let value = list.lines().find_map(|l| l.trim().strip_prefix("XDG_")?.strip_prefix(key)?.strip_prefix("_DIR="))?.trim().trim_matches('"');
    Some(value.strip_prefix("$HOME").map_or_else(|| PathBuf::from(value), |rest| home.join(rest.trim_start_matches('/'))))
}

fn home() -> PathBuf { std::env::var_os("HOME").unwrap_or_default().into() }

fn start(mut command: Command) -> Result<()> {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn()?;
    Ok(())
}

/// The desktop knows which program opens an address, a file or a folder.
fn hand_over(what: &Path) -> Result<String> {
    let mut c = Command::new("xdg-open");
    c.arg(what);
    start(c).context("xdg-open is missing")?;
    Ok(format!("opened {}", what.display()))
}

pub fn open(target: &str) -> Result<String> {
    let target = target.trim();
    if target.is_empty() { bail!("nothing to open"); }
    if target.starts_with("http://") || target.starts_with("https://") { return hand_over(Path::new(target)); }
    let path = match target.strip_prefix('~') { Some(rest) if rest.is_empty() || rest.starts_with('/') => home().join(rest.trim_start_matches('/')), _ => target.into() };
    if path.is_absolute() { return if path.exists() { hand_over(&path) } else { Err(anyhow!("{} does not exist", path.display())) }; }
    let wanted = target.to_lowercase();
    if let Some(folder) = folders::place(&wanted).and_then(|n| if n == "home" { Some(home()) } else { folders::folder(n) }) { return hand_over(&folder); }
    let mut list = all();
    let chosen = chosen_for(&wanted);
    let rank = |p: &Program| if chosen.as_deref() == Some(&p.file) { 200 } else { score(p, &wanted) };
    list.sort_by_key(|p| std::cmp::Reverse(rank(p)));
    let Some(best) = list.first().filter(|p| rank(p) >= 20) else {
        let names: Vec<_> = list.iter().take(40).map(|p| p.name.as_str()).collect();
        bail!("no program called \"{target}\". Installed: {}", names.join(", "));
    };
    // Field codes such as %U stand for files, and there are none here.
    let line: Vec<&str> = best.exec.split_whitespace().filter(|w| !w.starts_with('%')).collect();
    let mut c = Command::new("sh");
    let run = if best.terminal { format!("x-terminal-emulator -e {}", line.join(" ")) } else { line.join(" ") };
    c.args(["-c", &format!("exec {run}")]);
    start(c)?;
    Ok(format!("opened {}", best.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_name_command_or_purpose() {
        let p = parse("[Desktop Entry]\nType=Application\nName=Mousepad\nGenericName=Text Editor\nExec=mousepad %F\n").unwrap();
        assert_eq!(score(&p, "mousepad"), 100);
        assert_eq!(score(&p, "text editor"), 40);
        assert_eq!(score(&p, "browser"), 0);
        let side = parse("[Desktop Entry]\nType=Application\nName=Mousepad Settings\nKeywords=text;editor;\nExec=mousepad --preferences\n").unwrap();
        assert!(score(&side, "text editor") < score(&p, "text editor"));
        assert_eq!(score(&side, "mousepad settings"), 100);
    }

    #[test]
    fn folders_can_lie_elsewhere() {
        let list = "# This file is written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/\"\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\nXDG_MUSIC_DIR=\"/mnt/big/music\"\n";
        let at = |key: &str| set_up(list, key, Path::new("/home/me"));
        assert_eq!((at("DOCUMENTS"), at("MUSIC"), at("DESKTOP"), at("VIDEOS")), (Some("/home/me/Dokumente".into()), Some("/mnt/big/music".into()), Some("/home/me".into()), None));
    }

    #[test]
    fn hidden_entries_are_skipped() {
        assert!(parse("[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n").is_none());
    }
}
