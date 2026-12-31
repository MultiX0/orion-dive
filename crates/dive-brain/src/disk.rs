//! Files that survive a power cut, that only this user can read, and that two programs can use at the same time.

use std::{fs::{self, File, OpenOptions, TryLockError}, io::{self, Read, Seek, SeekFrom, Write}, path::Path, time::{Duration, Instant}};

/// Opens a file for writing, at its end when `more` is to be added.
fn private(path: &Path, more: bool) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.create(true).read(more).append(more).write(true).truncate(!more);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)
}

/// Puts a new file in the place of the old one. When this returns it is on the disk, and a power cut at any moment leaves the old one or the new one.
pub fn replace(path: &Path, text: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = private(&new, false)?;
    file.write_all(text)?;
    file.sync_all()?;
    rename(&new, path)?;
    // The name has only changed now, and that has to reach the disk as well.
    #[cfg(unix)]
    if let Some(folder) = path.parent() { File::open(folder)?.sync_all()?; }
    #[cfg(not(unix))]
    file.sync_all()?;
    Ok(())
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // On Windows a virus scanner or a backup can hold the old file open for a moment.
    for wait in [10, 40, 150] {
        match fs::rename(from, to) { Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(wait)), done => return done }
    }
    fs::rename(from, to)
}

/// Adds a line at the end. A half one that a power cut has left there is closed first, so that it spoils nothing but itself.
pub fn add_line(path: &Path, line: &[u8]) -> io::Result<()> {
    let mut file = private(path, true)?;
    let mut last = [b'\n'];
    if file.metadata()?.len() > 0 { file.seek(SeekFrom::End(-1))?; file.read_exact(&mut last)?; }
    let mut text = Vec::with_capacity(line.len() + 2);
    if last != *b"\n" { text.push(b'\n'); }
    text.extend_from_slice(line);
    text.push(b'\n');
    file.write_all(&text)?;
    file.sync_all()
}

/// Whether the file is gone, or empty when somebody holds it open.
pub fn remove(path: &Path) -> bool { match fs::remove_file(path) { Err(e) if e.kind() != io::ErrorKind::NotFound => private(path, false).is_ok(), _ => true } }

/// Keeps other programs out as long as the result is there. `None` when somebody else has it for longer than this, or when the disk knows no locks.
pub fn lock(path: &Path, patience: Duration) -> Option<File> {
    let (file, start) = (private(path, true).ok()?, Instant::now());
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < patience => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_line_spoils_only_itself() {
        let path = std::env::temp_dir().join(format!("dive-lines-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        add_line(&path, b"one").unwrap();
        // The power has gone in the middle of the second one.
        fs::write(&path, "one\ntw").unwrap();
        add_line(&path, b"three").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntw\nthree\n");
        replace(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(!path.with_extension("new").exists());
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn what_somebody_else_holds_is_waited_for_and_then_left() {
        let path = std::env::temp_dir().join(format!("dive-lock-{}", std::process::id()));
        let first = lock(&path, Duration::ZERO).unwrap();
        let start = Instant::now();
        assert!(lock(&path, Duration::from_millis(60)).is_none() && start.elapsed() >= Duration::from_millis(60));
        let waits = { let path = path.clone(); std::thread::spawn(move || lock(&path, Duration::from_secs(5)).is_some()) };
        drop(first);
        assert!(waits.join().unwrap());
        fs::remove_file(&path).unwrap();
    }
}
