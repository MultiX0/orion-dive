//! The core without a window, for tests: takes commands of docs/CORE.md as JSON lines and prints the events with the time in milliseconds.
//!
//! `cargo run -p dive-core --example console -- DATA_DIR NAME`

use std::{io::BufRead, sync::Arc, time::Instant};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let (dir, name) = (args.next().unwrap_or_else(|| "console-data".into()), args.next().unwrap_or_else(|| "Console".into()));
    let since = Instant::now();
    let start = serde_json::json!({ "do": "start", "data_dir": dir, "name": name, "os": std::env::consts::OS });
    let core = dive_core::Core::start(&start.to_string(), Arc::new(move |e| println!("{} {e}", since.elapsed().as_millis())))?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        match line.strip_prefix("wait ") { Some(ms) => std::thread::sleep(std::time::Duration::from_millis(ms.trim().parse()?)), None => core.send(&line) }
    }
    Ok(())
}
