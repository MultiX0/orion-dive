//! Commands for things that the user should see happen in a window. The model is sent there once, and may come back when that did not work.

use crate::{harm, names};

/// So many steps in the windows count as having tried.
const TRIED: usize = 2;

#[derive(Default)]
pub struct Sight { sent: bool, steps: usize }

impl Sight {
    pub fn begin(&mut self) { *self = Self::default(); }

    /// Something was done in a window.
    pub fn seen(&mut self) { self.steps += 1; }

    /// Why this command belongs into a window. `said` is what the user has said.
    pub fn instead(&mut self, command: &str, said: &[String], windows: bool) -> Option<&'static str> {
        if asks_for_a_command(said) || (self.sent && self.steps >= TRIED) { return None; }
        let why = belongs(command, windows)?;
        (self.sent, self.steps) = (true, 0);
        Some(why)
    }
}

fn asks_for_a_command(said: &[String]) -> bool {
    const WORDS: [&str; 14] = ["command", "terminal", "shell", "console", "script", "cmd", "bash", "الأمر", "أمر", "طرفية", "الطرفية", "تيرمنال", "ترمنال", "سكربت"];
    said.iter().any(|s| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w) || w == "powershell"))
}

fn belongs(command: &str, windows: bool) -> Option<&'static str> {
    let parts = harm::split(&harm::readable(command), windows);
    let lower = |w: &String| w.trim_matches(['"', '\'']).to_lowercase();
    let parts: Vec<Vec<String>> = parts.iter().map(|p| p.words.iter().map(lower).collect::<Vec<_>>()).filter(|w| !w.is_empty()).collect();
    if parts.is_empty() { return None; }
    let whole = harm::readable(command).to_lowercase();
    if parts.iter().any(|w| sets(w, &whole)) { return Some("this was not done. A setting is changed where the user can watch it: open its page in the settings and change it there"); }
    // A shell around it is not what counts.
    let around = |w: &Vec<String>| parts.len() > 1 && ["powershell", "pwsh", "cmd", "sh", "bash"].contains(&harm::program(&w[0]));
    let mut inner = parts.iter().filter(|w| !around(w)).peekable();
    if inner.peek().is_some() && inner.all(|w| only_opens(w)) { return Some("this was not done. Use the tool open for this, so that the window comes up in front, and go on in that window"); }
    None
}

/// Starts a program or opens a file, a folder or an address, and does nothing else. What would run a file goes the usual way, where the user is asked.
fn only_opens(words: &[String]) -> bool {
    const OPENERS: [&str; 9] = ["start-process", "start", "saps", "invoke-item", "ii", "explorer", "xdg-open", "gio", "gtk-launch"];
    let first = harm::program(&words[0]);
    let rest = &words[1..];
    let runs = rest.iter().any(|w| (names::is_program_file(w) && w.contains(['/', '\\'])) || ["-verb", "-argumentlist", "-args", "-wait"].contains(&w.as_str()));
    OPENERS.contains(&first) && !rest.is_empty() && !runs && (first != "gio" || rest[0] == "open")
}

/// Changes how the desktop looks, which has a page in the settings.
fn sets(words: &[String], line: &str) -> bool {
    let first = harm::program(&words[0]);
    match first {
        "set-itemproperty" | "sp" | "new-itemproperty" => ["themes\\personalize", "control panel\\desktop", "bluelightreduction"].iter().any(|k| line.contains(k)),
        "reg" => words.get(1).is_some_and(|w| w == "add") && ["themes\\personalize", "control panel\\desktop", "bluelightreduction"].iter().any(|k| line.contains(k)),
        "gsettings" => words.get(1).is_some_and(|w| w == "set") && ["org.gnome.desktop.interface", "org.gnome.desktop.background", "settings-daemon.plugins.color"].iter().any(|k| line.contains(k)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_a_window_goes_there() {
        for c in ["Start-Process notepad", "start msedge", "explorer.exe C:\\Users\\sam\\Documents", "Start-Process 'https://a.example'", "ii ~\\Downloads"] { assert!(belongs(c, true).is_some(), "{c}"); }
        assert!(belongs("Set-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize' -Name AppsUseLightTheme -Value 0", true).is_some());
        assert!(belongs(r#"powershell -NoProfile -Command "$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'; Set-ItemProperty $p AppsUseLightTheme 0""#, true).is_some());
        assert!(belongs(r#"powershell -NoProfile -Command "Start-Process notepad""#, true).is_some());
        for c in ["xdg-open ~/Documents", "gsettings set org.gnome.desktop.interface color-scheme prefer-dark"] { assert!(belongs(c, false).is_some(), "{c}"); }
    }

    #[test]
    fn work_for_the_shell_stays_there() {
        for c in ["Get-ChildItem -Recurse *.pdf", "git log -3", "Get-ChildItem *.tmp | Remove-Item", "Start-Process C:\\a\\setup.exe", "Get-Date; Start-Process notepad", "cmd /c a.cmd; powershell -File b.ps1", "Get-ItemProperty 'HKCU:\\Control Panel\\Desktop'", ""] { assert_eq!(belongs(c, true), None, "{c}"); }
        for c in ["find ~ -name '*.pdf'", "gio trash a", "gsettings get org.gnome.desktop.interface color-scheme", "ls | sort"] { assert_eq!(belongs(c, false), None, "{c}"); }
    }

    #[test]
    fn whoever_has_tried_the_window_may_come_back() {
        let (mut s, said) = (Sight::default(), ["Open the editor".to_string()]);
        assert!(s.instead("start notepad", &said, true).is_some() && s.instead("start notepad", &said, true).is_some());
        s.seen();
        s.seen();
        assert_eq!(s.instead("start notepad", &said, true), None);
        s.begin();
        assert!(s.instead("start notepad", &said, true).is_some());
        for asks in ["Run the command start notepad", "شغّل الأمر start notepad"] { assert_eq!(Sight::default().instead("start notepad", &[asks.into()], true), None, "{asks}"); }
    }
}
