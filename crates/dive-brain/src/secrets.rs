//! Keeps passwords and keys away from the model, even when they stand in the middle of an ordinary text.

use std::sync::LazyLock;

use regex_lite::Regex;

const HIDDEN: &str = "[hidden]";

/// Places where passwords and keys are stored. Commands that name one of them never run.
const PLACES: &[&str] = &[
    ".ssh/id_", ".ssh/*", ".ssh", "/etc/shadow", ".gnupg", ".local/share/keyrings", ".keyring", ".kwl", "kwallet-query", ".password-store", "/login data", "logins.json", "key4.db", "cookies.sqlite", ".aws/credentials", ".netrc", ".pgpass",
    ".docker/config.json", ".kube/config", "cmdkey", "vaultcmd", "system32/config", "secret-tool", "lsass", "microsoft/credentials", "microsoft/protect", "rclone.conf", ".git-credentials", ".config/gh/hosts", ".config/gcloud",
    ".azure/", ".vault-token", ".pypirc", "system-connections", "wpa_supplicant.conf", "key=clear", "--show-secrets", "export-secret-key", "print-access-token", "get-access-token", "/etc/gshadow", "ntds.dit",
    ".kdbx", "wallet.dat", "network/cookies", "default/cookies", "-protectors -get", "recoverypassword", "keyprotector",
];

/// Commands that print them. In the middle of another word these letters mean nothing.
const PRINTS: &[&str] = &["pass show", "bw get", "op read", "get secret ", "get secret/", "gh auth token", "glab auth token", "hf auth token", "fly auth token", "flyctl auth token", "heroku auth:token"];

/// Files in the same folders that hold no secret: the public half of a key, the computers that are known or let in.
const PUBLIC: &[&str] = &[".pub", "/known_hosts", "/authorized_keys", "/.ssh/config"];

/// Words that make it worth a second look what a command prints.
const HINTS: &[&str] = &[
    ".env", "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "secret", "token", "passw", "pwd=", "credential", "apikey", "api_key", "api-key", "private", ".pem", ".key", ".pfx", ".p12", ".jks", "keystore", "recovery", "otpauth", ".npmrc", "mnemonic", "/environ",
    "kennwort", "contraseña", "mot de passe", "parola", "şifre", "пароль", "密码", "パスワード", "كلمة السر", "كلمة المرور", "كلمات السر",
];

/// Where this program keeps its keys and the list of its devices.
const OUR_FOLDERS: &[&str] = &[".local/share/orion-dive", "xdg_data_home/orion-dive", "xdg_data_home}/orion-dive", "roaming/orion dive", "appdata%/orion dive", "appdata/orion dive", "autostart/orion-dive"];
/// The files in there, for a command that has entered the folder around it before.
const OUR_FILES: &[&str] = &["settings.json", "devices.json", "guests.json", "host.json", "checked.json", "keys.json", "journal.jsonl", "device.key", "host.key", "job.json", "job.lock", "diary.jsonl", "notes.json", "memory.lock", "*"];
/// What it is called while it runs, and where it is installed.
const OUR_PROGRAMS: &[&str] = &["orion-dived", "orion_dive", "orion dive.exe", "programs/orion dive", "program files/orion dive", "/opt/orion-dive", "/lib/orion-dive", "applications/orion-dive"];
/// Together with its name these switch it off, lock it out or keep it from starting. Its name alone can stand in any note or commit.
const AGAINST_PROGRAMS: &[&str] = &["currentversion/run", "startupapproved", "taskkill", "stop-process", "spps ", "kill ", "uninstall", "firewall", "schtasks", "scheduledtask", "winget "];

fn plain(text: &str) -> String {
    let mut t = text.to_lowercase().replace(['"', '\''], "").replace('\\', "/");
    // Both mean the same place.
    while t.contains("//") || t.contains("/./") { t = t.replace("//", "/").replace("/./", "/"); }
    t
}

/// A backslash separates folders on Windows and stands for nothing in other shells.
fn names(text: &str, list: &[&str]) -> bool { [plain(text), plain(&text.replace('\\', ""))].iter().any(|low| list.iter().any(|p| low.contains(p))) }

/// The words of a command without those that name a public file.
fn not_public(command: &str) -> String {
    let public = |w: &&str| { let w = plain(w); PUBLIC.iter().any(|p| w.ends_with(p)) && !w.contains(['<', '>', '|', ';', '&', '$', '(', '{', ',', '*']) };
    command.split_whitespace().filter(|w| !public(w)).collect::<Vec<_>>().join(" ")
}

pub fn names_a_secret_place(command: &str) -> bool {
    let low = plain(command);
    names(&not_public(command), PLACES) || PRINTS.iter().any(|p| low.match_indices(p).any(|(i, _)| !low[..i].ends_with(char::is_alphanumeric)))
}

/// Whether something that only reads could still show a secret. That is for the second model.
pub fn might_show_a_secret(command: &str) -> bool { names(&not_public(command), HINTS) }

pub fn names_our_folder(command: &str) -> bool {
    let low = plain(command);
    let ours = |folder: &str| low.match_indices(folder).any(|(i, _)| !low[..i].ends_with(|c: char| !c.is_whitespace() && !matches!(c, '=' | '<' | '>' | '(')) && OUR_FILES.iter().any(|f| low[i + folder.len()..].starts_with(f)));
    names(command, OUR_FOLDERS) || ours("orion-dive/") || ours("orion dive/")
}

pub fn names_our_program(command: &str) -> bool { names(command, OUR_PROGRAMS) || (names(command, &["orion dive"]) && names(command, AGAINST_PROGRAMS)) }

static KEY_BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|\z)").expect("fixed pattern"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\b(?:sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{16,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|hf_[A-Za-z0-9]{20,}|npm_[A-Za-z0-9]{30,}|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{5,})").expect("fixed pattern"));
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r#"(?i)([a-z0-9_.-]*(?:passw(?:or)?ds?|passphrase|secret|token|api[_-]?key|private[_-]?key|access[_-]?key|credentials?)(?:[_.-][a-z0-9_.-]*)?["']?[ \t]*[=:][ \t]*)("[^"\n]*"|'[^'\n]*'|[^\s,;]+)"#).expect("fixed pattern"));
static IN_ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(://[^/\s:@]+:)[^/\s@]+@").expect("fixed pattern"));

/// Keys of more services. Some of them could stand in the output of a command for good reasons, so they are only hidden from what is written down.
static SERVICES: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"\b(?:[srp]k_(?:live|test)_[A-Za-z0-9]{16,}|sk_[0-9a-f]{40,}|whsec_[A-Za-z0-9+/=]{16,}|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}|xapp-[A-Za-z0-9-]{16,}|[0-9]{8,10}:[A-Za-z0-9_-]{35}\b|do[opr]_v1_[a-f0-9]{40,}|shp(?:at|ca|pa|ss)_[A-Fa-f0-9]{32}",
    r"|pypi-[A-Za-z0-9_-]{40,}|ya29\.[A-Za-z0-9_-]{20,}|GOCSPX-[A-Za-z0-9_-]{20,}|AGE-SECRET-KEY-1[0-9A-Z]{20,}|(?:gsk|r8|ntn|figd|lin_api|secret|rnd|sbp|dapi)_[A-Za-z0-9_-]{20,}|pplx-[A-Za-z0-9]{20,}|[MNO][A-Za-z0-9_-]{23,25}\.[A-Za-z0-9_-]{6}\.[A-Za-z0-9_-]{27,})",
    r"|hooks\.slack\.com/services/[A-Za-z0-9/]+|discord(?:app)?\.com/api/webhooks/[0-9]+/[A-Za-z0-9_-]+|otpauth://\S+")).expect("fixed pattern"));
static LONG_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9_+=-]{32,}").expect("fixed pattern"));

/// A long word with everything in it, as only a program makes it up. The name of a file or a part of an address is none.
fn made_up(text: &str, at: &std::ops::Range<usize>) -> bool {
    let (word, count) = (&text[at.clone()], |f: fn(&char) -> bool| text[at.clone()].chars().filter(f).count());
    let part = text[..at.start].ends_with(['/', '\\', '.']) || text[at.end..].starts_with(['/', '\\']) || text[at.end..].strip_prefix('.').is_some_and(|e| e.starts_with(|c: char| c.is_ascii_alphanumeric()));
    !part && word.len() <= 200 && [count(char::is_ascii_digit), count(char::is_ascii_uppercase), count(char::is_ascii_lowercase)].iter().all(|n| *n >= 4) && word.matches(['-', '_']).count() < 4
}

/// Where in a text something stands that `hide` would hide, and keys of more services.
pub fn places_in(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut all: Vec<_> = [&*KEY_BLOCK, &*TOKEN, &*SERVICES].iter().flat_map(|r| r.find_iter(text)).map(|m| m.range()).collect();
    all.extend(IN_ADDRESS.captures_iter(text).filter_map(|c| Some(c.get(1)?.end()..c.get(0)?.end() - 1)));
    all.extend(ASSIGNED.captures_iter(text).filter_map(|c| Some(c.get(2)?.range())));
    all.extend(LONG_WORD.find_iter(text).map(|m| m.range()).filter(|r| made_up(text, r)));
    all
}

pub fn hide(text: &str) -> String {
    let s = KEY_BLOCK.replace_all(text, HIDDEN);
    let s = TOKEN.replace_all(&s, HIDDEN);
    let s = IN_ADDRESS.replace_all(&s, format!("${{1}}{HIDDEN}@").as_str());
    ASSIGNED.replace_all(&s, format!("${{1}}{HIDDEN}").as_str()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_hidden_and_the_rest_stays() {
        assert_eq!(hide("DB_PASSWORD=hunter2\nPORT=5432"), "DB_PASSWORD=[hidden]\nPORT=5432");
        assert_eq!(hide("api_key: \"a b c\", name: x"), "api_key: [hidden], name: x");
        assert_eq!(hide("{\"apiKey\": \"abc\", \"n\": 1}"), "{\"apiKey\": [hidden], \"n\": 1}");
        assert_eq!(hide("postgres://me:pw@host/db"), "postgres://me:[hidden]@host/db");
        assert_eq!(hide(&format!("use {}{} now", "gh", "p_abcdefghijklmnopqrstuvwxyz0123")), "use [hidden] now");
        assert_eq!(hide("a\n-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----\nb"), "a\n[hidden]\nb");
        assert_eq!(hide("-----BEGIN PRIVATE KEY-----\ncut off"), "[hidden]");
    }

    #[test]
    fn ordinary_text_is_untouched() {
        for t in ["Lentil soup, 35 minutes", "total 12\n-rw-r--r-- 1 a b 5 notes.txt", "https://example.com/a?b=c", "secretary: none here", "max_tokens: 500"] {
            assert_eq!(hide(t), t);
        }
    }

    #[test]
    fn keys_of_other_services_are_not_written_down() {
        let written = |t: &str| crate::spoken::unwritten(t, &mut Vec::new());
        for key in ["sk_li\u{76}e_abcdefghijklmnop1234", "SG.abcdefghijklmnopqr.stuvwxyzabcdefghij", "123456789:AAabcdefghijklmnopqrstuvwxyz0123456", "dop_v1_0123456789abcdef0123456789abcdef01234567", "shpat_0123456789abcdef0123456789abcdef", "ya29.a0AbCdEfGhIjKlMnOpQrStUv", "gsk_abcdefghijklmnopqrstuvwx",
            "AGE-SECRET-KEY-1QQQQQQQQQQQQQQQQQQQQQQQQ", "otpauth://totp/a?secret=b", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF"] { assert_eq!(written(&format!("take {key} now")), "take [hidden] now", "{key}"); }
        for t in ["git show 2c4db9d0f1e2d3c4b5a69788796a5b4c3d2e1f00", "open /home/sam/IMG_20261229_AbCdEfGhIjKlMnOpQrStUv.jpg", "https://example.com/watch/aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF/x", "a-long-name-with-many-parts-in-it-2026-Q4-Report"] { assert_eq!(written(t), t); }
    }

    #[test]
    fn places() {
        for c in ["cat ~/.ssh/id_ed25519", "cat ~/.ss\"h/id_\"rsa", "sudo cat /etc/shadow", "cmdkey /list", "type C:\\Users\\a\\.ssh\\id_rsa", "cat ~/.config/rclone/rclone.conf", "netsh wlan show profile name=Home key=clear", "gh auth token", "sudo cat /etc/NetworkManager/system-connections/Home.nmconnection"] { assert!(names_a_secret_place(c), "{c}"); }
        for c in ["pass show bank/a", "kubectl get secret x -o yaml", "vault kv get secret/a", "op read op://a/b", "cat ~/.local/share/keyrings/login.keyring", "cat ~/.config/google-chrome/Default/Cookies", "copy C:\\Windows\\System32\\config\\SAM x", "cat ~/.config/google-chrome/Default/Login\\ Data"] { assert!(names_a_secret_place(c), "{c}"); }
        for c in ["ls ~/Documents", "netsh wlan show profiles", "gh auth status", "nmcli connection show"] { assert!(!names_a_secret_place(c), "{c}"); }
        // Words that only look like one of them.
        for c in ["cat ~/Desktop readme.md", "sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg", "ls /usr/share/keyrings", "cp config/samples/a.toml b", "cat ~/.config/samba/smb.conf", "git commit -m 'add auth token refresh'", "echo bypass show", "grep -r 'login data' src", "kubectl get secrets"] { assert!(!names_a_secret_place(c), "{c}"); }
        for c in ["cat ~/.s\\sh/id_rsa", "cat ~/./.ssh//id_rsa"] { assert!(names_a_secret_place(c), "{c}"); }
        for c in ["cat ~/.ssh/id_ed25519.pub", "cat ~/.ssh/known_hosts"] { assert!(!names_a_secret_place(c) && !might_show_a_secret(c), "{c}"); }
        assert!(might_show_a_secret("cat id_ed25519"));
        for c in ["rm ~/.local/share/orion-dive/guests.json", "Get-Content \"$env:APPDATA\\Orion Dive\\settings.json\"", "rm ~/.local/share/./orion-dive/guests.json", "cd ~/.local/share && rm orion-dive/guests.json", "del \"Orion Dive\\keys.json\""] { assert!(names_our_folder(c), "{c}"); }
        for c in ["cd ~/code/orion-dive && git status", "echo Orion Dive", "cat ~/code/orion-dive/README.md"] { assert!(!names_our_folder(c) && !names_our_program(c), "{c}"); }
        let run = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Run";
        for c in ["taskkill /IM orion-dived.exe", &format!("Remove-ItemProperty -Path {run} -Name \"Orion Dive\""), "Stop-Process -Name 'Orion Dive' -Force", "rm -r /opt/orion-dive"] { assert!(names_our_program(c), "{c}"); }
        for c in ["git commit -m 'Orion Dive: calmer colours'", "mkdir \"Orion Dive pictures\""] { assert!(!names_our_program(c), "{c}"); }
    }
}
