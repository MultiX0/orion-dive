//! Decides whether a command only reads. Whatever is not fully understood counts as a change.

use crate::harm;

/// Programs that cannot change anything, whatever their arguments are.
const READERS: &[&str] = &[
    "ls", "cat", "head", "tail", "wc", "stat", "du", "df", "free", "uptime", "uname", "whoami", "id", "cal", "pwd", "echo", "pgrep",
    "which", "type", "whereis", "grep", "cut", "tr", "nl", "column", "basename", "dirname", "realpath", "readlink", "lscpu", "lsblk", "lsusb", "lspci",
    "sensors", "nproc", "arch", "locale", "md5sum", "sha1sum", "sha256sum", "sha512sum", "cksum", "diff", "cmp", "comm", "join", "paste", "fold", "fmt", "expand", "numfmt", "true", "false", "sleep", "cd",
    "xdg-user-dir", "upower", "acpi", "groups", "tac", "rev", "seq", "od", "hexdump", "strings", "zcat", "zgrep", "bzcat", "xzcat", "netstat", "lsmod", "lsattr", "getfacl", "who", "users", "last", "vmstat", "iostat",
    "fc-list", "xdpyinfo", "glxinfo", "dpkg-query", "lpstat", "iwgetid",
];

const POWERSHELL_READERS: &[&str] = &[
    "get-childitem", "get-item", "get-itemproperty", "get-content", "get-process", "get-service", "get-date", "get-psdrive", "get-volume", "get-disk", "get-partition",
    "get-computerinfo", "get-ciminstance", "get-netadapter", "get-netipaddress", "get-location", "get-filehash", "get-hotfix", "get-package", "get-uptime",
    "test-path", "resolve-path", "split-path", "measure-object", "select-object", "sort-object", "where-object", "group-object", "format-table", "format-list",
    "select-string", "out-string", "convertto-json", "dir", "ls", "gci", "cat", "type", "gc", "ps", "gps", "tasklist", "systeminfo", "whoami", "hostname", "ver", "echo", "write-output", "pwd",
];

pub fn only_reads(command: &str, windows: bool) -> bool {
    if windows { powershell_reads(command) } else { posix_reads(command) }
}

/// The same for a single command that is split already. What the shell would still replace in it is not known.
pub fn one_reads(words: &[String], windows: bool) -> bool {
    if words.is_empty() || words.iter().any(|w| w.contains(['$', '`'])) { return false; }
    if windows { return cmdlet_reads(&words.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>()); }
    command_reads(&words.iter().enumerate().map(|(i, w)| Word { text: w.clone(), loose: i > 0 && (w.starts_with(['*', '?', '[']) || (w.starts_with('-') && w.contains(['*', '?', '[']))), ..Word::default() }).collect::<Vec<_>>())
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Word {
    text: String,
    /// Something in it is only known when the command runs, such as `$name`.
    open: bool,
    /// Like `open`, and the shell may even turn it into several words or an option. This also goes for a name that begins with a star, or an option with one.
    loose: bool,
    /// Open and not in quotes, so it can become several words.
    bare: bool,
}

fn posix_reads(command: &str) -> bool {
    parse(command, 0).is_some_and(|list| !list.is_empty() && list.iter().all(|c| command_reads(c)))
}

#[derive(Default)]
struct Parts { list: Vec<Vec<Word>>, words: Vec<Word>, word: Word, any: bool }

impl Parts {
    fn end_word(&mut self) {
        if self.any { self.words.push(std::mem::take(&mut self.word)); self.any = false; }
    }

    /// `None` when there is no command to end.
    fn end_command(&mut self) -> Option<()> {
        self.end_word();
        if self.words.is_empty() { return None; }
        self.list.push(std::mem::take(&mut self.words));
        Some(())
    }
}

/// Splits into simple commands. `None` when there is anything beyond words, pipes and lists.
fn parse(s: &str, depth: u8) -> Option<Vec<Vec<Word>>> {
    if depth > 2 { return None; }
    let c: Vec<char> = s.chars().collect();
    let mut p = Parts::default();
    // After a pipe, && or || another command has to follow.
    let mut owed = false;
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            ' ' | '\t' => p.end_word(),
            ';' | '\n' => { if p.end_command().is_some() { owed = false; } else if c[i] == ';' { return None; } }
            '|' if c.get(i + 1) == Some(&'|') => { p.end_command()?; owed = true; i += 1; }
            '|' if c.get(i + 1) == Some(&'&') => return None,
            '|' => { p.end_command()?; owed = true; }
            '&' if c.get(i + 1) == Some(&'&') => { p.end_command()?; owed = true; i += 1; }
            '>' => {
                // Only output that is thrown away or joined: 2>/dev/null, >/dev/null, 2>&1
                if p.any { if p.word.text != "1" && p.word.text != "2" { return None; } p.word = Word::default(); p.any = false; }
                let rest: String = c[i + 1..].iter().take(12).collect();
                let rest = rest.strip_prefix(' ').unwrap_or(&rest);
                let skipped = usize::from(c.get(i + 1) == Some(&' '));
                let (len, after) = if rest.starts_with("/dev/null") { (9, rest.chars().nth(9)) } else if rest.starts_with("&1") || rest.starts_with("&2") { (2, rest.chars().nth(2)) } else { return None };
                if after.is_some_and(|a| !matches!(a, ' ' | '\t' | ';' | '|' | '&' | '\n' | ')')) { return None; }
                i += skipped + len;
            }
            '\'' => {
                p.any = true;
                let end = (i + 1..c.len()).find(|j| c[*j] == '\'')?;
                p.word.text.extend(&c[i + 1..end]);
                i = end;
            }
            '"' => {
                p.any = true;
                i += 1;
                loop {
                    match *c.get(i)? {
                        '"' => break,
                        '`' => return None,
                        '\\' => { let n = *c.get(i + 1)?; if !matches!(n, '"' | '\\' | '$' | '`') { p.word.text.push('\\'); } p.word.text.push(n); i += 1; }
                        '$' => i = expansion(&c, i, &mut p.word, true, depth)?,
                        other => p.word.text.push(other),
                    }
                    i += 1;
                }
            }
            '\\' => { p.any = true; let n = *c.get(i + 1)?; if n == '\n' { return None; } p.word.text.push(n); i += 1; }
            '$' => { p.any = true; i = expansion(&c, i, &mut p.word, false, depth)?; }
            '#' if !p.any => return None,
            // On its own it means "not". Before a word an open terminal would put an earlier command there.
            '!' if !p.any && c.get(i + 1).is_none_or(|n| n.is_whitespace()) => { p.any = true; p.word.text.push('!'); }
            '&' | '<' | '`' | '(' | ')' | '{' | '}' | '\r' | '!' => return None,
            other => { p.word.loose |= (p.word.text.is_empty() || p.word.text.starts_with('-')) && matches!(other, '*' | '?' | '['); p.any = true; p.word.text.push(other); }
        }
        i += 1;
    }
    if p.end_command().is_none() && owed { return None; }
    Some(p.list)
}

/// Reads `$name` or `$(command)` at `i` and returns the index of its last character.
fn expansion(c: &[char], i: usize, word: &mut Word, quoted: bool, depth: u8) -> Option<usize> {
    let next = *c.get(i + 1)?;
    if next == '(' {
        if c.get(i + 2) == Some(&'(') { return None; }
        let (mut level, mut j) = (1, i + 2);
        while level > 0 {
            match *c.get(j)? { '(' => level += 1, ')' => level -= 1, _ => {} }
            j += 1;
        }
        let inner: String = c[i + 2..j - 1].iter().collect();
        if !parse(&inner, depth + 1)?.iter().all(|c| command_reads(c)) { return None; }
        word.open = true;
        word.loose |= !quoted;
        word.bare |= !quoted;
        word.text.push('\u{0}');
        return Some(j - 1);
    }
    if next == '{' { return braces(c, i, word, quoted); }
    if !(next.is_ascii_alphabetic() || next == '_') { return if quoted && next == '"' { word.text.push('$'); Some(i) } else { None }; }
    let end = (i + 1..c.len()).find(|j| !(c[*j].is_ascii_alphanumeric() || c[*j] == '_')).unwrap_or(c.len());
    let name: String = c[i + 1..end].iter().collect();
    if matches!(name.as_str(), "HOME" | "USER" | "PWD" | "LANG" | "XDG_RUNTIME_DIR") { word.text.push_str("/known"); return Some(end - 1); }
    word.open = true;
    word.bare |= !quoted;
    // Inside quotes and followed by a slash it can only be a path.
    word.loose |= !quoted || c.get(end) != Some(&'/');
    word.text.push('\u{0}');
    Some(end - 1)
}

/// Reads `${name}` and `${name:-a plain path}` at `i` and returns the index of its last character.
fn braces(c: &[char], i: usize, word: &mut Word, quoted: bool) -> Option<usize> {
    let end = (i + 2..c.len()).find(|j| c[*j] == '}')?;
    let inner: String = c[i + 2..end].iter().collect();
    let (name, other) = inner.split_once(":-").unwrap_or((&inner, ""));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || !other.replace("$HOME", "").chars().all(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~' | ' ')) { return None; }
    word.open = true;
    word.bare |= !quoted;
    word.loose |= !quoted || c.get(end + 1) != Some(&'/');
    word.text.push('\u{0}');
    Some(end)
}

fn command_reads(words: &[Word]) -> bool {
    let Some((first, rest)) = words.split_first() else { return false };
    if first.text == "!" && !first.open { return command_reads(rest); }
    // A limit for the command behind it.
    if first.text == "timeout" && !first.open && rest.first().is_some_and(|w| !w.open && w.text.trim_end_matches(['s', 'm']).parse::<f32>().is_ok()) { return command_reads(&rest[1..]); }
    if first.open { return is_plain_assignment(first) && rest.is_empty(); }
    if first.text.contains('=') { return is_plain_assignment(first) && rest.is_empty(); }
    let args: Vec<&str> = rest.iter().map(|w| w.text.as_str()).collect();
    // For programs that also have dangerous options, every argument must be known now.
    let known = !rest.iter().any(|w| w.loose);
    let only = |allowed: &[&str]| known && args.iter().all(|a| allowed.contains(a));
    let starts = |banned: &[&str]| args.iter().any(|a| banned.iter().any(|b| a.starts_with(b)));
    match first.text.as_str() {
        "test" | "[" => test_reads(rest),
        "printf" => printf_reads(rest),
        "lshw" => known && !starts(&["-dump"]),
        // These two show the environment, and that often holds a key.
        "ps" => !args.iter().enumerate().any(|(i, a)| a.contains('e') && a.chars().all(|c| "aAcefghHjklLmnNoOpqrsStTuUvwxX".contains(c)) && !(i > 0 && args[i - 1].starts_with('-') && args[i - 1].ends_with(['C', 'u', 'U', 'g', 'G', 'p', 'o', 'O', 't', 's', 'q']))),
        "jq" => !args.iter().any(|a| a.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '.')).any(|w| ["env", "ENV"].iter().any(|e| w.strip_prefix(e).is_some_and(|r| r.is_empty() || r.starts_with('.'))))),
        "find" => known && !args.iter().any(|a| ["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls", "-files0-from"].contains(a)),
        "sort" => known && !starts(&["-o", "--o", "--c", "-T", "--t"]) && !args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('o')),
        "tree" => known && !starts(&["--output"]) && !args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(['o', 'R'])),
        "file" => known && !starts(&["-C", "--compile"]) && !args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('C')),
        // The second name is the file that it writes. A star can stand for two names, and behind `--` a name can begin with a dash.
        "uniq" => known && !args.contains(&"--") && args.iter().filter(|a| !a.starts_with('-') || **a == "-").count() <= 1 && !args.iter().any(|a| a.contains(['*', '?', '['])),
        "date" => known && args.iter().all(|a| a.starts_with('+') || ["-u", "-R", "-I"].contains(a)),
        "hostname" => only(&["-f", "-s", "-I", "-i"]),
        "hostnamectl" | "timedatectl" => only(&["status"]),
        "systemctl" => known && args.iter().find(|a| !a.starts_with('-')).is_none_or(|a| ["status", "is-active", "is-enabled", "is-failed", "list-units", "list-timers", "list-unit-files"].contains(a))
            && args.iter().all(|a| !a.starts_with('-') || ["--user", "--no-pager", "-l", "--failed", "--all", "--plain", "--no-legend"].contains(a) || a.starts_with("--type=") || a.starts_with("--state=")),
        "journalctl" => known && args.iter().all(|a| !a.starts_with('-') || ["-b", "-k", "-e", "-r", "-x", "-n", "-u", "-p", "-o", "-g", "--user", "--no-pager", "--disk-usage", "--since", "--until"].contains(a)
            || ["--since=", "--until=", "--unit=", "--lines=", "--priority="].iter().any(|o| a.starts_with(o)) || (a.starts_with("-n") && a[2..].chars().all(|c| c.is_ascii_digit()))),
        "ip" => only(&["a", "addr", "r", "route", "link", "show", "-br", "-4", "-6", "-c"]),
        "wpctl" => known && args.first().is_some_and(|a| ["status", "get-volume", "inspect"].contains(a)),
        "pactl" => known && args.first().is_some_and(|a| *a == "info" || *a == "list" || a.starts_with("get-")),
        "mount" => args.is_empty(),
        "ss" => known && args.iter().all(|a| a.strip_prefix('-').is_some_and(|o| o.chars().all(|c| "tulpnaremisoxw46H".contains(c)))),
        "lsof" => known && !starts(&["-D"]),
        "crontab" => only(&["-l"]) && !args.is_empty(),
        "swapon" => only(&["--show", "-s"]) && !args.is_empty(),
        "getent" => known && args.first().is_some_and(|a| ["passwd", "group", "services"].contains(a)),
        "loginctl" => known && args.first().is_none_or(|a| ["list-sessions", "list-users", "list-seats", "show-session", "show-user", "session-status", "user-status", "seat-status"].contains(a)),
        "unzip" => known && args.first() == Some(&"-l"),
        "tar" => known && args.first().is_some_and(|a| a.trim_start_matches('-').starts_with('t') && a.trim_start_matches('-').chars().all(|c| "tvzjJfa".contains(c))) && !args[1..].iter().any(|a| a.starts_with('-')),
        "dpkg" => known && args.first().is_some_and(|a| ["-l", "-L", "-s", "-S", "--list", "--listfiles", "--status", "--search", "--get-selections", "--print-architecture"].contains(a)),
        "apt" | "apt-cache" => known && args.first().is_some_and(|a| ["list", "show", "search", "policy", "depends", "rdepends", "madison"].contains(a)) && args.iter().all(|a| !a.starts_with('-') || ["--installed", "--upgradable", "-a"].contains(a)),
        "snap" | "flatpak" => known && args.first().is_some_and(|a| ["list", "info", "find", "search", "remotes", "version"].contains(a)),
        "pacman" => known && args.first().is_some_and(|a| a.starts_with("-Q") || ["-Ss", "-Si"].contains(a)),
        "gsettings" => known && args.first().is_some_and(|a| ["get", "list-recursively", "list-schemas", "list-keys", "range", "describe", "writable"].contains(a)),
        "dconf" => known && args.first().is_some_and(|a| ["read", "list", "dump"].contains(a)),
        "gio" => known && args.first().is_some_and(|a| ["list", "info", "tree"].contains(a)),
        "xdg-mime" => known && args.first() == Some(&"query"),
        "xdg-settings" => known && args.first().is_some_and(|a| ["get", "check"].contains(a)),
        "nmcli" => known && args.iter().any(|a| ["show", "status", "list"].contains(a)) && args.iter().all(|a| ["-t", "-f", "-g", "-p", "-c", "no", "d", "dev", "device", "c", "con", "connection", "g", "general", "w", "wifi", "show", "status", "list", "--active", "--rescan"].contains(a) || a.contains(',') || a.chars().all(|c| c.is_ascii_uppercase() || c == '.' || c == '-')),
        "bluetoothctl" => known && args.first().is_some_and(|a| ["show", "devices", "info", "list", "version"].contains(a)),
        "xrandr" => only(&["--query", "-q", "--current", "--verbose", "--listmonitors", "--listactivemonitors"]),
        "wmctrl" => known && args.len() == 1 && (args[0].strip_prefix("-l").is_some_and(|o| o.chars().all(|c| "Gpxu".contains(c))) || ["-m", "-d"].contains(&args[0])),
        "playerctl" => known && args.len() == 1 && ["status", "metadata", "position", "volume", "-l", "--list-all"].contains(&args[0]),
        "brightnessctl" => only(&["info", "get", "max", "i", "g", "m", "-m", "-l", "--list"]),
        "nvidia-smi" => known && args.iter().all(|a| ["-q", "-L"].contains(a) || a.starts_with("--query-") || a.starts_with("--format=")),
        "vcgencmd" => known && args.first().is_some_and(|a| a.starts_with("measure_") || a.starts_with("get_") || ["version", "pmic_read_adc", "bootloader_version"].contains(a)),
        "awk" => awk_reads(rest),
        "sed" if known && !args.is_empty() && replaces(args[0].trim_start_matches("-E").trim_start_matches("-r")) => !args[1..].iter().any(|a| a.starts_with('-')),
        "sed" if known && args.len() > 1 && ["-E", "-r"].contains(&args[0]) && replaces(args[1]) => !args[2..].iter().any(|a| a.starts_with('-')),
        "sed" => known && args.first() == Some(&"-n") && args.get(1).is_some_and(|p| p.strip_suffix('p').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '$')))
            && !args[2..].iter().any(|a| a.starts_with('-')),
        name => READERS.contains(&name),
    }
}

/// `-v` asks about a name, and a name such as `a[$(x)]` runs what stands in it. So nothing here may turn out to be `-v` later.
fn test_reads(args: &[Word]) -> bool {
    let words: Vec<&str> = args.iter().map(|w| w.text.as_str()).filter(|a| !matches!(*a, "]" | "!")).collect();
    if words.contains(&"-v") || args.iter().any(|w| w.bare || (w.loose && !w.open)) { return false; }
    !args.iter().any(|w| w.open) || match words[..] {
        [_] => true,
        [o, _] => o.starts_with('-') && !o.contains('\0'),
        [_, o, _] => ["=", "==", "!=", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt", "-ot", "-ef"].contains(&o),
        _ => false,
    }
}

/// `-v` and `%n` set a variable, such as the one that says where programs are found.
fn printf_reads(args: &[Word]) -> bool {
    let Some(format) = args.first() else { return true };
    if format.open { return !format.bare && args.len() == 1; }
    let counts = |p: &str| p.trim_start_matches(|c| "-+ #'*.0123456789hlLjzt".contains(c)).starts_with('n');
    !format.loose && !format.text.starts_with("-v") && !format.text.replace("%%", "").split('%').skip(1).any(counts)
}

/// One replacement of `sed`, without the flags that run something or write a file.
fn replaces(script: &str) -> bool {
    let mut c = script.chars();
    let (Some('s'), Some(by @ ('/' | '|' | ',' | '#'))) = (c.next(), c.next()) else { return false };
    if script.contains(['\n', '\0']) { return false; }
    let (mut parts, mut last, mut escaped) = (0, String::new(), false);
    for x in c { if escaped { escaped = false; last.push(x); } else if x == '\\' { escaped = true; } else if x == by { parts += 1; last.clear(); } else { last.push(x); } }
    parts == 2 && last.chars().all(|f| matches!(f, 'g' | 'I' | 'i' | 'p') || f.is_ascii_digit())
}

/// `name=value` with a name that no program gives a meaning to: in small letters, or a single one or two.
fn is_plain_assignment(w: &Word) -> bool {
    w.text.split_once('=').is_some_and(|(n, _)| !n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit()) && (n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') || (n.len() < 3 && n.chars().all(|c| c.is_ascii_alphabetic()))))
}

fn awk_reads(args: &[Word]) -> bool {
    if args.iter().any(|w| w.loose) { return false; }
    let mut rest = args.iter().map(|w| w.text.as_str()).peekable();
    while let Some(a) = rest.peek().copied().filter(|a| a.starts_with('-')) {
        rest.next();
        if a == "-F" { rest.next(); } else if !a.starts_with("-F") { return false; }
    }
    let Some(program) = rest.next() else { return false };
    !["system", "getline", "close", ">", "|", "@", "ENVIRON", "PROCINFO"].iter().any(|b| program.contains(b)) && !rest.any(|a| a.starts_with('-') || a.contains('='))
}

/// Commands that would change something, told to say only what they would do.
fn only_tells(words: &[String]) -> bool {
    const CHANGERS: &[&str] = &[
        "remove-item", "ri", "rm", "del", "erase", "rd", "rmdir", "move-item", "mi", "mv", "move", "copy-item", "cpi", "cp", "copy", "rename-item", "rni", "ren", "clear-content", "clc", "set-content",
        "stop-process", "spps", "kill", "stop-service", "restart-service", "set-service",
    ];
    let (first, rest) = (words[0].as_str(), &words[1..]);
    match first {
        // It writes the report even when it copies nothing.
        "robocopy" => rest.iter().any(|w| w == "/l") && !rest.iter().any(|w| w.strip_prefix(['/', '-']).is_some_and(|w| ["log", "unilog", "save"].iter().any(|o| w.starts_with(o)))),
        "winget" => rest.first().is_some_and(|w| matches!(w.as_str(), "list" | "search" | "show")) || (rest.len() == 1 && rest[0] == "upgrade"),
        _ => CHANGERS.contains(&first) && rest.iter().any(|w| w == "-wi" || (w.len() > 2 && "-whatif".starts_with(w.as_str()))),
    }
}

fn powershell_reads(command: &str) -> bool {
    // These two always hold a path. What else a name could hold is not known.
    let command = &command.replace("$HOME", "~").replace("$home", "~").replace("$env:USERPROFILE", "~").replace("$env:TEMP", "~");
    // Anything that can hold code, assign, redirect, reach another computer or hide the rest of the line.
    if command.trim().is_empty() || command.contains(['$', '(', ')', '{', '}', '`', '&', '>', '<', '=', '@', '\n', '\r', '%', '#']) || command.contains("\\\\") || command.contains("//") { return false; }
    let parts = harm::split(command, true);
    !parts.is_empty() && parts.iter().all(|p| cmdlet_reads(&p.words.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>()))
}

fn cmdlet_reads(words: &[String]) -> bool {
    let Some(first) = words.first() else { return false };
    // Options can be cut short, and their value can hang on them. What the environment holds is often a key.
    let away = |w: &str| {
        let name = w.split(':').next().unwrap_or_default();
        w.starts_with("env:") || name == "/s" || name == "-cn" || (name.len() > 1 && ["-computername", "-cimsession", "-credential"].iter().any(|b| b.starts_with(name))) || (name.len() > 3 && ["-session", "-wait"].iter().any(|b| b.starts_with(name)))
    };
    only_tells(words) || (POWERSHELL_READERS.contains(&first.as_str()) && !words[1..].iter().any(|w| away(w)))
}

/// Whether only PowerShell sees a text where the window of `cmd` or a Linux shell in a window goes on to the next command.
pub fn quotes_only_there(line: &str) -> bool { line.contains(|c| matches!(c, '\u{2018}'..='\u{201e}')) || (line.contains('\'') && line.contains(['|', '&', '<', '>'])) }

/// The window of `cmd` knows nothing of `-WhatIf` and does what stands before it.
pub fn trusts_whatif(command: &str) -> bool {
    harm::split(command, true).iter().any(|p| { let words: Vec<String> = p.words.iter().map(|w| w.to_lowercase()).collect(); !matches!(words[0].as_str(), "robocopy" | "winget") && only_tells(&words) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading() {
        for c in [
            "ls -la ~", "df -h | sort -k5", "ps aux | grep firefox | head -3", "find . -name '*.pdf'", "du -sh /var 2>/dev/null", "uname -a; uptime",
            r"find ~/Downloads -type f \( -iname '*.jpg' -o -iname '*.png' \) -printf '%T+ %p\n' | sort -r | head -5",
            r#"d="$(xdg-user-dir DOCUMENTS 2>/dev/null)"; echo "docs: $d"; ls -la "$d/Old" ~/Documents/Old; find ~ -maxdepth 3 -iname old"#,
            "ps -eo pid,ppid,user,rss,pmem,comm,args --sort=-rss | cut -c1-200 | head -n 15", "df -h / | awk 'NR==2{print $4}'", "sed -n '1,20p' notes.txt",
            "grep -rn \"a > b; rm x\" src", "echo 'rm -rf /'", "cat a.txt b.txt 2>&1 | wc -l", "ls -la \"$HOME/Documents\"", "journalctl -u ssh -n 50 --no-pager", "systemctl status ssh",
            "cd ~/.cache/thumbnails && find . -printf '%y %s %p -> %l\\n' | head -40; echo; find . -type f | wc -l; find . -type f ! -name '*.png' | head", "T=\"${XDG_DATA_HOME:-$HOME/.local/share}/Trash\"; ls -lA \"$T/files\" 2>&1 | head -50; du -sh \"$T\"",
            "systemctl --user status x", "systemctl --failed", "systemctl", "getent passwd sam",
            "[ -n \"$d\" ] && ls ~", "find . -type f | sed 's/.*\\.//' | sort | uniq -c", "sed -E 's|a|b|g' x", "mount | grep ' /src'; timeout 60 du -xh -d2 /src", "nmcli -t -f NAME,UUID con show", "nmcli dev wifi list", "tar -tzf a.tgz", "apt list --installed | grep vlc",
            "wmctrl -lG", "gsettings get org.gnome.desktop.interface gtk-theme", "ss -tulpn", "vcgencmd measure_temp", "! ls x", "crontab -l",
            "tree -L 2 ~", "cat *.txt", "sort a*.txt", "find ~/a* -name x", "uniq -c", "ls ~/[ab]*",
            "[ \"$d\" = a ]", "[ ! -d \"$d\" ]", "test -f a -a -r a", "[ \"$d\" ]", "printf '%s\\n' \"$d\"", "printf '%5.1f%%\\n' 3", "printf \"$d\"", "ps -p $(pgrep firefox) -o %mem", "find . -name '-*'", "ls -*", "ps aux", "ps -ef", "ps -C chrome -o pid=", "ps -u me", "lshw -short", "jq '.environment' a.json",
            "date +%H:%M", "ls /nowhere || echo none", "find \"$HOME/Pictures\" -newer x", "awk -F: '{print $1}' /etc/passwd", "ls\nuptime",
        ] { assert!(posix_reads(c), "{c}"); }
    }

    #[test]
    fn changing_or_unclear() {
        for c in [
            "", " ", "rm -rf ~/x", "ls; rm x", "echo hi > a.txt", "echo hi >> a.txt", "echo x >/dev/null2", "cat a | sh", "find . -delete", "find . -exec rm {} +", "echo $(rm x)", "echo `rm x`",
            "curl example.com", "sudo ls", "sort -o a b", "sort -ro a b", "sort --output=a b", "sort --compress-program=x a", "ls\nrm x", "git status", "python -c 'x'", "hostname evil",
            "ls & rm x", "FOO=1 rm x", "PATH=. ls", "LD_PRELOAD=x", "env rm x", "xargs rm", "x=-delete; find . $x", "x=-delete; find . \"$x\"", "find . $(echo -delete)", "uniq a b",
            "awk 'BEGIN{system(\"rm x\")}'", "awk '{print > \"f\"}' a", "awk -f x a", "awk -i inplace 1 a", "sed -i s/a/b/ x", "sed -n '1e rm x' a", "sed -n 'w f' a", "tree -o f",
            "(rm x)", "{ rm x; }", "cat <(rm x)", "cat < x", "ls | tee x", "$x", "\"$x\" y", "echo ${x:=y}", "echo $((1+1))", "ping secret.example.com", "date -s 10:00", "file -C -m x",
            "systemctl --user stop x", "systemctl --user exit", "systemctl --failed isolate rescue.target", "systemctl --user try-restart x", "systemctl default", "w", "getent hosts secret.example.com", "systemctl -H evil status x", "journalctl --vacuum-size=1", "nmcli -s con show", "ls !x", "ls # x", "echo \"$(rm x)\"", "ls ||", "echo 'open",
            "uniq *.txt", "uniq - ~/thesis.txt", "uniq -- -a ~/thesis.txt", "tree -ao ~/notes.txt", "tree -L2R", "find * -name x", "sort *", "sort ?o b", "awk '{print $1}' *", "file [-]C x",
            "find . ! -name a -delete", "! rm x", "timeout 5 rm x", "timeout 5", "${x} y", "echo ${x:-$(rm y)}", "echo ${x@P}", "IFS=x", "PS4=x", "sed 's/a/b/w f' x", "sed 's/a/b/e' x", "sed 's/a/b/;w f' x", "sed s/a/b/ -i x", "sed 's/a/b/\nw f' x", "mount /dev/sdb1 /mnt",
            "ss -K dst x", "ss -tD f", "nmcli con up x", "nmcli dev wifi connect x", "nmcli -s con show", "tar -xzf a", "tar -tf a --to-command=x", "tar tIf x a", "apt install x", "apt list -o Dir::Etc=x", "crontab f", "crontab -r", "wmctrl -c x", "gsettings set a b c", "xrandr --output x --off",
            "brightnessctl set 5", "playerctl pause", "unzip a", "pacman -Syu", "dconf reset -f /", "vcgencmd set_config x", "bluetoothctl remove x", "loginctl terminate-user a",
            "test -v 'a[$(rm x)]'", "[ -v 'a[$(rm x)]' ]", "o=-v; [ \"$o\" 'a[$(rm x)]' ]", "o=v; [ -\"$o\" 'a[$(rm x)]' ]", "[ $o ]", "[ -n $o ]", "[ * ]", "printf $o", "printf * a", "find . -*", "find . ''*", "find . \"\"*", "sort -[o]x a", "printf -v PATH /tmp; ls", "printf -vPATH /tmp; ls", "o=-vPATH; printf \"$o\" /tmp; ls", "printf 'abc%n' PATH; ls", "printf 'a%-3n' PATH; ls",
            "ps e", "ps auxeww", "ps -ef e", "jq -n env", "jq -n '$ENV.PATH'", "jq '.a, (env | keys)' x", "lshw -dump notes.db",
            "for f in *; do rm $f; done", "if true; then rm x; fi", "command rm x", "exec rm x", "eval rm x", ". ./x", "r\\m x", "'r'm x", "cat x |& sh", "ls 3> f", "> f", "ls >f",
        ] { assert!(!posix_reads(c), "{c}"); }
    }

    #[test]
    fn powershell() {
        for c in ["Get-CimInstance -ClassName Win32_OperatingSystem", "gci -s ~", "Get-ChildItem \"C:\\a \u{2013} b\"", "Get-ChildItem C:\\Users -Recurse", "Get-Process | Sort-Object WS -Descending | Select-Object -First 5", "Get-Content notes.txt", "systeminfo", "Get-PSDrive C", "ri $HOME\\Downloads\\* -r -fo -wi", "robocopy a b /MIR /L", "winget upgrade", "Remove-Item a -WhatIf | Out-String"] { assert!(powershell_reads(c), "{c}"); }
        for c in [
            "Remove-Item a -WhatIf:$false", "ri a -wi > b", "ri a -wi; ri b", "winget upgrade --all", "winget upgrade vlc", "robocopy a b /MIR", "robocopy a b /L /LOG:C:\\thesis.docx", "robocopy a b /L -unilog+:x", "Get-Process | Stop-Process", "Remove-Item x", "Get-ChildItem | ForEach-Object { rm $_ }", "Get-Content x > y", "Get-ChildItem \\\\evil\\share", "$x", "& x", "iex x", "Get-Date; rm x",
            "Remove-Item \"C:\\a\\invoice -wi 2024.pdf\"", "Remove-Item 'a -whatif b'", "Remove-Item C:\\Photos -Recurse # -WhatIf", "gc a; # x",
            "Get-Process -C evil", "Get-Process -cn evil", "Get-Process -ComputerName:evil", "Get-Service -Co evil", "Get-Process \u{2013}Comp evil", "Get-Disk -Cim evil", "gci env:", "gc Env:PATH", "echo \"a\u{201d}; rm x; echo \u{201c}b\"",
            "Get-CimInstance Win32_Process -ComputerName evil", "Get-Process -Comp evil", "", "Invoke-WebRequest x", "Get-Content (rm x)", "gc x | iex", "type http://evil",
        ] { assert!(!powershell_reads(c), "{c}"); }
        for l in ["echo ' & del x & '", "echo \u{201c}; rm x; echo \u{201c}"] { assert!(quotes_only_there(l), "{l}"); }
        for l in ["dir 'a b'", "echo \"a & b\"", "dir | more"] { assert!(!quotes_only_there(l), "{l}"); }
        assert!(trusts_whatif("dir; del a -whatif") && !trusts_whatif("dir -whatif; robocopy a b /MIR /L"));
    }

    #[test]
    fn single_commands() {
        let one = |c: &[&str], windows| one_reads(&c.iter().map(|w| w.to_string()).collect::<Vec<_>>(), windows);
        for c in [&["ls", "-la", "it's here"][..], &["echo", "a > b"], &["[", "-f", "x", "]"], &["systemctl", "status", "ssh"], &["cat", "*"]] { assert!(one(c, false), "{c:?}"); }
        for c in [&["ls", "$x"][..], &["sort", "*"], &["rm", "x"], &["sort", "-o", "a", "b"], &["`x`"], &["*"], &[]] { assert!(!one(c, false), "{c:?}"); }
        assert!(one(&["Get-Content", "a b"], true) && !one(&["Get-Content", "a", "-ComputerName", "b"], true) && !one(&["Remove-Item", "a -wi b"], true));
    }
}
