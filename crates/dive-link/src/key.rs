//! The private key of this device: 32 bytes in a file that only the user can read.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

use anyhow::{Context, Result};
use iroh::SecretKey;

/// Reads the key, or makes it on first use. A damaged file is an error: a new key would silently cut this device off from all others.
pub fn load(file: &Path) -> Result<SecretKey> {
    match fs::read(file) {
        Ok(bytes) => {
            guard(file).context("the key file cannot be protected")?;
            let bytes: [u8; 32] = bytes.try_into().ok().context("the key file is damaged")?;
            Ok(SecretKey::from_bytes(&bytes))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => make(file).context("the key file cannot be written"),
        Err(e) => Err(e).context("the key file cannot be read"),
    }
}

/// Written beside its place and then moved there, so that a crash never leaves half a key.
fn make(file: &Path) -> Result<SecretKey> {
    if let Some(folder) = file.parent() { fs::create_dir_all(folder)?; }
    let key = SecretKey::generate();
    let new = file.with_extension(format!("new{}", std::process::id()));
    let _ = fs::remove_file(&new);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options.open(&new)?;
    out.write_all(&key.to_bytes())?;
    out.sync_all()?;
    drop(out);
    fs::rename(&new, file)?;
    Ok(key)
}

/// On Windows the folder of the user is private already.
#[cfg(not(unix))]
fn guard(_file: &Path) -> std::io::Result<()> { Ok(()) }

#[cfg(unix)]
fn guard(file: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if fs::metadata(file)?.permissions().mode() & 0o077 == 0 { return Ok(()); }
    fs::set_permissions(file, fs::Permissions::from_mode(0o600))
}
