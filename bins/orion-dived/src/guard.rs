//! Keeps the background program alive. When it breaks down while nobody is at home, nobody can start it again.

use std::{path::Path, process::ExitStatus, time::{Duration, Instant}};

use anyhow::Result;
use serde_json::json;
use tokio::{process::Command, time::{sleep, timeout}};

/// The pause before the next start. It doubles with every breakdown until the program has held out for a while.
const FIRST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(60);
const A_WHILE: Duration = Duration::from_secs(600);

/// Runs until the program ends on purpose. Returns its exit code.
#[tokio::main(flavor = "current_thread")]
pub async fn keep(dir: &Path) -> Result<i32> {
    let me = std::env::current_exe()?;
    let mut pause = FIRST;
    loop {
        let begun = Instant::now();
        let mut command = Command::new(&me);
        command.args(["serve", "--once", "--data"]).arg(dir);
        #[cfg(windows)]
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        let mut child = command.spawn()?;
        let ended = tokio::select! {
            ended = child.wait() => ended?,
            () = dive_core::told_to_end() => {
                let _ = timeout(Duration::from_secs(2), dive_core::tell_background(dir.into(), json!({ "do": "end" }), |v| v.is_some())).await;
                if timeout(Duration::from_secs(3), child.wait()).await.is_err() { child.kill().await?; }
                return Ok(0);
            }
        };
        if !broken(ended) { return Ok(ended.code().unwrap_or(0)); }
        if begun.elapsed() > A_WHILE { pause = FIRST; }
        tokio::select! { () = sleep(pause) => {}, () = dive_core::told_to_end() => return Ok(0) }
        pause = (pause * 2).min(LONGEST);
    }
}

/// With 0 and 1 it has ended by itself, and a person or the system ends it in other ways than a mistake does.
fn broken(ended: ExitStatus) -> bool {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&ended) { return !matches!(signal, 1 | 2 | 15); }
    // The end after a panic, and on Windows every failure for which the system ends a program, but not the end of the session.
    ended.code().is_some_and(|c| c == 101 || cfg!(windows) && c as u32 >> 28 == 0xc && c as u32 != 0xc000_013a)
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn only_a_breakdown_starts_it_again() {
        let after = |script| super::broken(std::process::Command::new("sh").args(["-c", script]).status().unwrap());
        assert_eq!(["exit 0", "exit 1", "kill -15 $$", "kill -2 $$", "kill -1 $$"].map(after), [false; 5]);
        assert_eq!(["exit 101", "kill -9 $$"].map(after), [true; 2]);
    }
}
