//! What both measuring programs need.

use std::{fs, path::{Path, PathBuf}, time::Duration};

use anthropic::ClientBuilder;
use anyhow::{Context, Result, bail};
use dive_brain::second::{Second, Style};
use serde::de::DeserializeOwned;

/// Reads every line of every file in the folder, together with the name of its file.
pub fn labelled<T: DeserializeOwned>(folder: &Path) -> Result<Vec<(String, T)>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder).with_context(|| format!("nothing in {}", folder.display()))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jsonl")).collect();
    files.sort();
    let mut all = Vec::new();
    for f in files {
        let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        for (n, line) in fs::read_to_string(&f)?.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            all.push((name.clone(), serde_json::from_str(line).with_context(|| format!("{} line {}", f.display(), n + 1))?));
        }
    }
    Ok(all)
}

/// Every fifth one is only for measuring. The same ones on every computer.
pub fn belongs(part: &str, id: &str) -> Result<bool> {
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    // Names that differ in the last letter only must not all end up in the same part.
    let h = (h ^ h >> 33).wrapping_mul(0xff51_afd7_ed55_8ccd);
    let measures = (h ^ h >> 33) % 5 == 0;
    Ok(match part { "all" => true, "test" => measures, "dev" => !measures, other => bail!("there is no part {other}") })
}

/// The key comes from ANTHROPIC_API_KEY.
pub fn second(style: Style) -> Result<Second> {
    let client = ClientBuilder::new().api_key(std::env::var("ANTHROPIC_API_KEY").context("ANTHROPIC_API_KEY is missing")?).max_retries(4_u32);
    let client = match std::env::var("ANTHROPIC_BASE_URL") { Ok(url) => client.base_url(url), Err(_) => client }.build()?;
    Ok(Second::new(client, style))
}

pub fn share(n: usize, of: usize) -> String { if of == 0 { "-".into() } else { format!("{n} of {of} ({:.1} %)", 100.0 * n as f64 / of as f64) } }

pub fn times(mut took: Vec<Duration>) -> String {
    took.sort();
    if took.is_empty() { return "-".into(); }
    format!("{:.2} s in the middle, {:.2} s for the slowest twentieth", took[took.len() / 2].as_secs_f64(), took[took.len() * 19 / 20].as_secs_f64())
}
