//! What is kept on this device: settings, devices, requests. Each file is replaced as a whole, so a power cut cannot leave half of one.

use std::{collections::BTreeMap, fs, io::{Read, Seek, SeekFrom, Write}, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// The host's record starts a new file at this size and keeps one older one.
const JOURNAL_SIZE: u64 = 8 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub name: String,
    pub language: String,
    pub model: String,
    pub effort: String,
    pub limit_usd: f64,
    pub voice: VoiceSettings,
    pub marks: bool,
    pub picture: String,
    pub start_with: String,
    pub calm: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    pub provider: dive_voice::Provider,
    pub speak: bool,
    pub hands_free: bool,
    pub language: String,
    /// The chosen voice of each provider.
    pub ids: BTreeMap<String, String>,
    pub input: String,
    pub output: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { name: String::new(), language: "system".into(), model: "claude-opus-5-6".into(), effort: "low".into(), limit_usd: 2.0, voice: VoiceSettings::default(), marks: true,
            picture: "auto".into(), start_with: String::new(), calm: false }
    }
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self { provider: Default::default(), speak: true, hands_free: true, language: "auto".into(), ids: BTreeMap::new(), input: String::new(), output: String::new() }
    }
}

impl Settings {
    /// These settings with the given parts replaced. Parts that make no sense are refused as a whole.
    pub fn with(&self, part: &Value) -> Result<Self> {
        let mut all = serde_json::to_value(self)?;
        merge(&mut all, part);
        let mut new: Settings = serde_json::from_value(all).context("these settings cannot be read")?;
        new.limit_usd = if new.limit_usd.is_finite() { new.limit_usd.clamp(0.05, 500.0) } else { self.limit_usd };
        new.name = new.name.trim().chars().take(60).collect();
        if new.name.is_empty() { new.name = self.name.clone(); }
        Ok(new)
    }
}

fn merge(into: &mut Value, part: &Value) {
    match (into, part) {
        (Value::Object(a), Value::Object(b)) => for (k, v) in b { merge(a.entry(k.clone()).or_insert(Value::Null), v); },
        (a, b) => *a = b.clone(),
    }
}

/// A device that this one can control, and how much the model may do there on its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device { pub id: String, pub name: String, #[serde(default)] pub os: String, #[serde(default)] pub seen: u64, #[serde(default)] pub mode: dive_proto::Mode }

/// A device that can control this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guest { pub id: String, pub name: String, #[serde(default)] pub os: String, #[serde(default)] pub view_only: bool, #[serde(default)] pub seen: u64 }

/// One request as the controller remembers it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Past {
    pub at: u64, pub asked: String, pub said: String, pub did: Vec<Value>, pub usd: f64,
    /// Seconds from the request to the end of the answer, 0 when nobody knows.
    pub took: u32,
}

/// Milliseconds since 1970.
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

#[derive(Clone)]
pub struct Store { dir: PathBuf }

impl Store {
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(dir.join("history")).with_context(|| format!("cannot create {}", dir.display()))?;
        #[cfg(unix)]
        fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &std::path::Path { &self.dir }

    pub fn path(&self, name: &str) -> PathBuf { self.dir.join(name) }

    /// An unreadable file is set aside and counts as empty, so that the program always starts.
    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.path(name);
        let Ok(text) = fs::read(&path) else { return T::default() };
        serde_json::from_slice(&text).unwrap_or_else(|_| { let _ = fs::rename(&path, path.with_extension("broken")); T::default() })
    }

    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        let (path, new) = (self.path(name), self.path(&format!("{name}.new")));
        let mut file = private(&new, false)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()?;
        fs::rename(&new, &path).with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn remember(&self, device: &str, past: &Past) -> Result<()> { append(&self.history_file(device), &serde_json::to_value(past)?) }

    pub fn forget(&self, device: &str) { let _ = fs::remove_file(self.history_file(device)); }

    /// The newest `count` requests before a time, newest first.
    pub fn history(&self, device: &str, before: Option<u64>, count: usize) -> Vec<Past> {
        let mut lines = Vec::new();
        let _ = backwards(&self.history_file(device), |line| {
            if let Ok(p) = serde_json::from_slice::<Past>(line) && before.is_none_or(|b| p.at < b) { lines.push(p); }
            lines.len() < count
        });
        lines
    }

    /// The host's record of everything that was done here.
    pub fn note(&self, guest: &str, what: &str, more: Value) {
        let path = self.path("journal.jsonl");
        if fs::metadata(&path).is_ok_and(|m| m.len() > JOURNAL_SIZE) { let _ = fs::rename(&path, self.path("journal.old.jsonl")); }
        let mut line = json!({ "at": now(), "guest": guest, "what": what });
        merge(&mut line, &more);
        let _ = append(&path, &line);
    }

    fn history_file(&self, device: &str) -> PathBuf {
        let safe: String = device.chars().filter(char::is_ascii_alphanumeric).take(80).collect();
        self.dir.join("history").join(format!("{safe}.jsonl"))
    }
}

/// Opens a file that only this user can read.
pub fn private(path: &std::path::Path, append: bool) -> Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.create(true).write(true).append(append).truncate(!append);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path).with_context(|| format!("cannot write {}", path.display()))
}

fn append(path: &std::path::Path, line: &Value) -> Result<()> {
    let mut text = serde_json::to_vec(line)?;
    text.push(b'\n');
    private(path, true)?.write_all(&text)?;
    Ok(())
}

/// Hands out the lines of a file from the last to the first until `more` says no. Long files are read in pieces.
fn backwards(path: &std::path::Path, mut more: impl FnMut(&[u8]) -> bool) -> Result<()> {
    let mut file = fs::File::open(path)?;
    let mut at = file.metadata()?.len();
    let mut rest: Vec<u8> = Vec::new();
    while at > 0 {
        let size = at.min(64 << 10);
        at -= size;
        file.seek(SeekFrom::Start(at))?;
        let mut piece = vec![0; size as usize];
        file.read_exact(&mut piece)?;
        piece.extend_from_slice(&rest);
        // The first line of the piece may begin further ahead.
        let start = if at == 0 { 0 } else { match piece.iter().position(|b| *b == b'\n') { Some(i) => i + 1, None => { rest = piece; continue; } } };
        for line in piece[start..].rsplit(|b| *b == b'\n').filter(|l| !l.is_empty()) { if !more(line) { return Ok(()); } }
        rest = piece[..start].to_vec();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("dive-store-{name}-{}", std::process::id()));
        for f in ["settings.json", "history/abc.jsonl"] { let _ = fs::remove_file(dir.join(f)); }
        Store::open(dir).unwrap()
    }

    #[test]
    fn a_part_of_the_settings_changes_only_that_part() {
        let old = Settings { name: "Deck".into(), ..Default::default() };
        let new = old.with(&json!({ "voice": { "speak": false, "ids": { "fish": "abc" } }, "limit_usd": 9999, "name": "  " })).unwrap();
        assert!(!new.voice.speak && new.voice.hands_free && new.voice.ids["fish"] == "abc");
        assert_eq!((new.limit_usd, new.name.as_str(), new.model.as_str()), (500.0, "Deck", "claude-opus-5-6"));
        assert!(old.with(&json!({ "voice": "loud" })).is_err());
    }

    #[test]
    fn a_broken_file_does_not_stop_the_program() {
        let s = store("broken");
        fs::write(s.path("settings.json"), "{ half").unwrap();
        assert_eq!(s.load::<Settings>("settings.json"), Settings::default());
        assert!(s.path("settings.broken").exists());
        s.save("settings.json", &Settings { calm: true, ..Default::default() }).unwrap();
        assert!(s.load::<Settings>("settings.json").calm);
    }

    #[test]
    fn history_comes_newest_first_and_in_pages() {
        let s = store("history");
        let long = "x".repeat(3000);
        for at in 1..=100 { s.remember("a/b\\c", &Past { at, asked: format!("{at} {long}"), ..Default::default() }).unwrap(); }
        let at = |v: Vec<Past>| v.iter().map(|p| p.at).collect::<Vec<_>>();
        assert_eq!(at(s.history("abc", None, 3)), [100, 99, 98]);
        assert_eq!(at(s.history("abc", Some(3), 10)), [2, 1]);
        assert_eq!(s.history("abc", None, 1000).len(), 100);
        assert!(s.history("nobody", None, 5).is_empty());
    }
}
