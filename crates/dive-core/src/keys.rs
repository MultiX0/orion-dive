//! API keys. They lie in the system's own secret store, or in a file of this user where there is none.

use std::collections::BTreeMap;

use anyhow::Result;

use crate::store::Store;

pub const PROVIDERS: [&str; 5] = ["claude", "fish", "elevenlabs", "deepgram", "openai"];
const SERVICE: &str = "Orion Dive";
const FILE: &str = "keys.json";
/// Longer than this no store may keep the program waiting, except for a person who types a password.
#[cfg(target_os = "linux")]
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

type Keys = BTreeMap<String, String>;

/// Every stored key and where it lies, `system` or `file`.
pub async fn all(store: &Store) -> BTreeMap<String, (String, &'static str)> {
    let file: Keys = store.load(FILE);
    let mut found: BTreeMap<_, _> = file.into_iter().map(|(p, k)| (p, (k, "file"))).collect();
    let missing: Vec<&str> = PROVIDERS.into_iter().filter(|p| !found.contains_key(*p)).collect();
    if let Ok(kept) = system::read(&missing).await { found.extend(kept.into_iter().map(|(p, k)| (p, (k, "system")))); }
    found
}

/// Stores a key and tells where. An empty one is removed.
pub async fn set(store: &Store, provider: &str, value: &str) -> Result<&'static str> {
    let mut file: Keys = store.load(FILE);
    let was = file.remove(provider).is_some();
    let kept = if value.is_empty() { let _ = system::remove(provider).await; "" }
        else if system::write(provider, value).await.is_ok() { "system" }
        else { file.insert(provider.into(), value.into()); "file" };
    if was || kept == "file" { store.save(FILE, &file)?; }
    Ok(kept)
}

/// The Secret Service, which GNOME, KDE and others offer over D-Bus.
#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use anyhow::{Context, Result, bail, ensure};
    use futures_util::StreamExt;
    use tokio::time::timeout;
    use zbus::{Connection, Proxy, zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value}};

    use super::{Keys, PATIENCE, SERVICE};

    const BUS: &str = "org.freedesktop.secrets";
    const ROOT: &str = "/org/freedesktop/secrets";

    /// Session, parameters, value, type.
    type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

    struct Secrets { bus: Connection, session: OwnedObjectPath }

    impl Secrets {
        async fn open() -> Result<Self> {
            let bus = Connection::session().await?;
            let new = Self { bus, session: ObjectPath::try_from("/")?.into() };
            let (_, session): (OwnedValue, OwnedObjectPath) = new.call(ROOT, "Service", "OpenSession", &("plain", Value::from(""))).await?;
            Ok(Self { session, ..new })
        }

        async fn call<B: serde::Serialize + DynamicType, R: serde::de::DeserializeOwned + zbus::zvariant::Type>(&self, path: &str, part: &str, method: &str, body: &B) -> Result<R> {
            let interface = format!("org.freedesktop.Secret.{part}");
            let reply = timeout(PATIENCE, self.bus.call_method(Some(BUS), path, Some(interface.as_str()), method, body)).await.context("the secret store does not answer")??;
            Ok(reply.body().deserialize()?)
        }

        /// Entries of this program that can be read now, and those behind a lock.
        async fn find(&self, provider: &str) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)> { self.call(ROOT, "Service", "SearchItems", &(about(provider),)).await }

        /// Opens the lock. The system asks for the password when it needs one.
        async fn unlock(&self, what: &OwnedObjectPath) -> Result<()> {
            let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = self.call(ROOT, "Service", "Unlock", &(vec![what],)).await?;
            if prompt.as_str() == "/" { return Ok(()); }
            let proxy = Proxy::new(&self.bus, BUS, prompt.as_ref(), "org.freedesktop.Secret.Prompt").await?;
            let mut done = proxy.receive_signal("Completed").await?;
            proxy.call_method("Prompt", &("",)).await?;
            let answer = timeout(std::time::Duration::from_secs(120), done.next()).await.context("nobody opened the secret store")?.context("the secret store went away")?;
            let (dismissed, _): (bool, OwnedValue) = answer.body().deserialize()?;
            ensure!(!dismissed, "the secret store stays closed");
            Ok(())
        }
    }

    fn about(provider: &str) -> HashMap<&str, &str> { HashMap::from([("application", SERVICE), ("provider", provider)]) }

    pub async fn read(providers: &[&str]) -> Result<Keys> {
        let secrets = Secrets::open().await?;
        let mut found = Keys::new();
        for provider in providers {
            let (open, locked) = secrets.find(provider).await?;
            let Some(item) = open.first().or(locked.first()) else { continue };
            if open.is_empty() { secrets.unlock(item).await?; }
            let (secret,): (Secret,) = secrets.call(item.as_str(), "Item", "GetSecret", &(&secrets.session,)).await?;
            found.insert(provider.to_string(), String::from_utf8(secret.2)?);
        }
        Ok(found)
    }

    /// Fails when the store is locked, because a password box for every new key is worse than a private file.
    pub async fn write(provider: &str, value: &str) -> Result<()> {
        let secrets = Secrets::open().await?;
        let (place,): (OwnedObjectPath,) = secrets.call(ROOT, "Service", "ReadAlias", &("default",)).await?;
        ensure!(place.as_str() != "/", "there is no secret store");
        let collection = Proxy::new(&secrets.bus, BUS, place.as_ref(), "org.freedesktop.Secret.Collection").await?;
        ensure!(!collection.get_property::<bool>("Locked").await?, "the secret store is locked");
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(format!("{SERVICE}: {provider}"))),
            ("org.freedesktop.Secret.Item.Attributes", Value::from(about(provider))),
        ]);
        let secret = (&secrets.session, Vec::<u8>::new(), value.as_bytes(), "text/plain");
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = secrets.call(place.as_str(), "Collection", "CreateItem", &(properties, secret, true)).await?;
        if prompt.as_str() != "/" { bail!("the secret store wants a password"); }
        Ok(())
    }

    pub async fn remove(provider: &str) -> Result<()> {
        let secrets = Secrets::open().await?;
        let (open, locked) = secrets.find(provider).await?;
        for item in open.iter().chain(&locked) { let _: (OwnedObjectPath,) = secrets.call(item.as_str(), "Item", "Delete", &()).await?; }
        Ok(())
    }
}

/// The Windows Credential Manager.
#[cfg(windows)]
mod system {
    use std::ptr::null_mut;

    use anyhow::{Result, ensure};
    use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};

    use super::{Keys, SERVICE};

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
    fn target(provider: &str) -> Vec<u16> { wide(&format!("{SERVICE}/{provider}")) }

    pub async fn read(providers: &[&str]) -> Result<Keys> {
        let mut found = Keys::new();
        for provider in providers {
            let mut credential: *mut CREDENTIALW = null_mut();
            // SAFETY: on success the pointer is valid until CredFree, and the blob has the size that the entry tells.
            unsafe {
                if CredReadW(target(provider).as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) == 0 { continue; }
                let c = &*credential;
                let bytes = if c.CredentialBlobSize == 0 { Vec::new() } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
                CredFree(credential.cast());
                if let Ok(key) = String::from_utf8(bytes) && !key.is_empty() { found.insert(provider.to_string(), key); }
            }
        }
        Ok(found)
    }

    pub async fn write(provider: &str, value: &str) -> Result<()> {
        let (mut target, mut user, mut blob) = (target(provider), wide(provider), value.as_bytes().to_vec());
        let credential = CREDENTIALW {
            Flags: 0, Type: CRED_TYPE_GENERIC, TargetName: target.as_mut_ptr(), Comment: null_mut(), LastWritten: Default::default(), CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE, AttributeCount: 0, Attributes: null_mut(), TargetAlias: null_mut(), UserName: user.as_mut_ptr(),
        };
        // SAFETY: every pointer in the entry belongs to a buffer that lives until the call returns.
        ensure!(unsafe { CredWriteW(&credential, 0) } != 0, "{}", std::io::Error::last_os_error());
        Ok(())
    }

    pub async fn remove(provider: &str) -> Result<()> {
        // SAFETY: the name ends with a zero.
        unsafe { CredDeleteW(target(provider).as_ptr(), CRED_TYPE_GENERIC, 0) };
        Ok(())
    }
}

/// On Android the file lies in the app's private folder, which no other app can open and which is left out of backups.
#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    use anyhow::{Result, bail};

    use super::Keys;

    pub async fn read(_: &[&str]) -> Result<Keys> { Ok(Keys::new()) }
    pub async fn write(_: &str, _: &str) -> Result<()> { bail!("not here") }
    pub async fn remove(_: &str) -> Result<()> { Ok(()) }
}
