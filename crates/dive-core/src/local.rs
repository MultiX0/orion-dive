//! The window and the program in the background talk over a socket that only this user can open. One JSON object per line, as in docs/CORE.md.

use std::{path::{Path, PathBuf}, time::{Duration, Instant}};

use anyhow::{Context, Result};
use serde_json::Value;
use tokio::{io::{AsyncBufReadExt, AsyncWriteExt, BufReader}, sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel}};

use crate::host::{self, In};

const PROGRAM: &str = if cfg!(windows) { "orion-dived.exe" } else { "orion-dived" };

/// The window's end of the socket.
pub struct Client { to: UnboundedSender<Value> }

impl Client {
    /// Keeps looking for the program in the background and passes on what it says. `Err` when it is not there, with the command that it has missed.
    pub fn start(dir: PathBuf, tell: impl Fn(Result<Value, Option<Value>>) + Send + 'static) -> Self {
        let (to, commands) = unbounded_channel();
        tokio::spawn(talk(dir, commands, tell));
        Self { to }
    }

    pub fn send(&self, command: Value) { let _ = self.to.send(command); }
}

async fn talk(dir: PathBuf, mut commands: UnboundedReceiver<Value>, tell: impl Fn(Result<Value, Option<Value>>) + Send) {
    let mut waiting: Option<Value> = None;
    let mut started: Option<Instant> = None;
    loop {
        if let Ok(stream) = socket::connect(&dir).await {
            started = None;
            let (read, mut write) = tokio::io::split(stream);
            let mut lines = BufReader::new(read).lines();
            loop {
                let command = match waiting.take() {
                    Some(c) => c,
                    None => tokio::select! {
                        line = lines.next_line() => match line {
                            Ok(Some(l)) => { if let Ok(v) = serde_json::from_str(&l) { tell(Ok(v)); } continue; }
                            _ => break,
                        },
                        c = commands.recv() => match c { Some(c) => c, None => return },
                    },
                };
                if write.write_all(format!("{command}\n").as_bytes()).await.is_err() { waiting = Some(command); break; }
            }
            tell(Err(None));
        }
        // It is not running. Only a command that switches something on starts it.
        match (&waiting, started) {
            (None, _) => waiting = tokio::select! { c = commands.recv() => match c { Some(c) => Some(c), None => return }, _ = tokio::time::sleep(Duration::from_secs(5)) => None },
            (Some(c), None) if c["on"].as_bool() == Some(true) && launch(&dir).is_ok() => started = Some(Instant::now()),
            (Some(_), Some(t)) if t.elapsed() < Duration::from_secs(10) => tokio::time::sleep(Duration::from_millis(50)).await,
            _ => {
                if waiting.as_ref().is_some_and(|c| c["do"] == "host" && c["on"] == false) { host::stay_off(&dir); }
                started = None;
                tell(Err(waiting.take()));
            }
        }
    }
}

/// How the program in the background is started. Inside an AppImage it lies in a folder that goes with the window, the image itself stays.
fn starter() -> Result<(PathBuf, &'static [&'static str])> {
    // The image of another program can have left these names behind.
    let inside = std::env::var_os("APPDIR").zip(std::env::current_exe().ok()).is_some_and(|(image, me)| me.starts_with(image));
    match std::env::var_os("APPIMAGE").filter(|_| inside) {
        Some(image) => Ok((image.into(), &["dived", "serve"])),
        None => Ok((program().context("orion-dived is not installed")?, &["serve"])),
    }
}

/// Starts the background program, free of this window.
fn launch(dir: &Path) -> Result<()> {
    let (program, words) = starter()?;
    let mut command = std::process::Command::new(program);
    command.args(words).arg("--data").arg(dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        std::os::windows::process::CommandExt::creation_flags(&mut command, DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Beside this program, in its `lib` folder, or anywhere on the search path.
pub fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ORION_DIVED") { return Some(p.into()); }
    let me = std::env::current_exe().ok()?;
    if me.file_name().is_some_and(|n| n == PROGRAM) { return Some(me); }
    let folder = me.parent()?.to_path_buf();
    let path = std::env::var_os("PATH").unwrap_or_default();
    [folder.join(PROGRAM), folder.join("lib").join(PROGRAM)].into_iter().chain(std::env::split_paths(&path).map(|p| p.join(PROGRAM))).find(|p| p.is_file())
}

/// Lets the background program start together with the system, or no longer.
pub fn start_with_the_system(on: bool, dir: &Path) { if std::env::var_os("ORION_DIVE_NO_AUTOSTART").is_none() { let _ = autostart(on, dir); } }

#[cfg(target_os = "linux")]
fn autostart(on: bool, dir: &Path) -> Result<()> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".config"))).context("no home folder")?;
    let file = config.join("autostart").join("orion-dive.desktop");
    if !on { return Ok(std::fs::remove_file(file)?); }
    let quoted = |p: &Path| format!("\"{}\"", p.display().to_string().replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$").replace('%', "%%"));
    let (program, words) = starter()?;
    std::fs::create_dir_all(config.join("autostart"))?;
    // With `TryExec` nothing happens any more after the program has been removed.
    let try_exec = program.display().to_string().replace('\\', "\\\\");
    std::fs::write(file, format!("[Desktop Entry]\nType=Application\nName=Orion Dive\nComment=Lets your paired devices control this computer\nTryExec={try_exec}\nExec={} {} --data {}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n", quoted(&program), words.join(" "), quoted(dir)))?;
    Ok(())
}

#[cfg(windows)]
fn autostart(on: bool, dir: &Path) -> Result<()> {
    let run = windows_registry::CURRENT_USER.create(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    if on { run.set_string("Orion Dive", format!("\"{}\" serve --data \"{}\"", program().context("orion-dived is not installed")?.display(), dir.display()))?; }
    else { run.remove_value("Orion Dive")?; }
    Ok(())
}

#[cfg(not(any(target_os = "linux", windows)))]
fn autostart(_: bool, _: &Path) -> Result<()> { Ok(()) }

/// The background program's end. Fails when it runs already.
pub struct Server { listener: socket::Listener }

impl Server {
    pub async fn open(dir: &Path) -> Result<Self> { Ok(Self { listener: socket::Listener::open(dir).await? }) }

    /// Connects every window with the host.
    pub async fn run(mut self, host: UnboundedSender<In>) {
        loop {
            // For example when too many files are open. That passes, and without a listener no window would find this program ever again.
            let Ok(stream) = self.listener.accept().await else { tokio::time::sleep(Duration::from_millis(200)).await; continue };
            let host = host.clone();
            tokio::spawn(async move {
                let (read, mut write) = tokio::io::split(stream);
                let (to, mut news) = unbounded_channel::<String>();
                let _ = host.send(In::Client(to));
                let telling = tokio::spawn(async move { while let Some(l) = news.recv().await { if write.write_all((l + "\n").as_bytes()).await.is_err() { break; } } });
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(l)) = lines.next_line().await { if let Ok(v) = serde_json::from_str(&l) { let _ = host.send(In::Command(v)); } }
                telling.abort();
            });
        }
    }
}

#[cfg(unix)]
mod socket {
    use std::path::{Path, PathBuf};

    use anyhow::{Result, bail};
    use tokio::net::{UnixListener, UnixStream};

    pub struct Listener(UnixListener);

    /// The folder is closed to other users, and so is everything in it.
    fn place(dir: &Path) -> PathBuf { dir.join("dived.sock") }

    impl Listener {
        pub async fn open(dir: &Path) -> Result<Self> {
            if connect(dir).await.is_ok() { bail!("Orion Dive already runs in the background"); }
            // Left behind by a process that was killed.
            let _ = std::fs::remove_file(place(dir));
            Ok(Self(UnixListener::bind(place(dir))?))
        }

        pub async fn accept(&mut self) -> Result<UnixStream> { Ok(self.0.accept().await?.0) }
    }

    pub async fn connect(dir: &Path) -> Result<UnixStream> { Ok(UnixStream::connect(place(dir)).await?) }
}

#[cfg(windows)]
mod socket {
    use std::{hash::{DefaultHasher, Hash, Hasher}, io::Error, os::windows::io::AsRawHandle, path::Path, ptr::null_mut};

    use anyhow::{Context, Result, ensure};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree},
        Security::{
            Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT},
            GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    pub struct Listener { name: String, next: NamedPipeServer }

    fn name(dir: &Path) -> String {
        let mut h = DefaultHasher::new();
        dir.to_string_lossy().to_lowercase().hash(&mut h);
        format!(r"\\.\pipe\orion-dived-{:016x}", h.finish())
    }

    /// The user of this program as Windows writes him, `S-1-5-21-...`.
    fn me() -> Result<String> {
        let (mut token, mut size) = (null_mut(), 0);
        // Room for the user and the longest number that one can have, 84 bytes.
        let mut user = [0u64; 16];
        // SAFETY: the pointers live as long as the calls, the size is the real one, and what Windows has filled in is read as what was asked for.
        unsafe {
            ensure!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0, "{}", Error::last_os_error());
            let found = GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut size);
            let error = Error::last_os_error();
            CloseHandle(token);
            ensure!(found != 0, "{error}");
            written((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid)
        }
    }

    /// The user who has made the pipe.
    fn owner(pipe: &NamedPipeClient) -> Result<String> {
        let (mut user, mut descriptor) = (null_mut(), null_mut());
        // SAFETY: the pipe is open, and the user points into the descriptor, which is freed afterwards.
        unsafe {
            let error = GetSecurityInfo(pipe.as_raw_handle().cast(), SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &mut user, null_mut(), null_mut(), null_mut(), &mut descriptor);
            ensure!(error == 0, "{}", Error::from_raw_os_error(error as i32));
            let user = written(user);
            LocalFree(descriptor);
            user
        }
    }

    /// # Safety
    /// `user` points to a valid number of a user.
    unsafe fn written(user: PSID) -> Result<String> {
        let mut text = null_mut();
        // SAFETY: Windows gives back a text that ends with a zero and is freed here.
        unsafe {
            ensure!(ConvertSidToStringSidW(user, &mut text) != 0, "{}", Error::last_os_error());
            let length = (0..).take_while(|i| *text.add(*i) != 0).count();
            let user = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            Ok(user)
        }
    }

    /// Full access for the owner and the system, nothing for anybody else and nothing over the network.
    /// The owner is named, because what a program with the rights of an administrator makes would belong to the group of administrators.
    fn serve(name: &str, first: bool) -> Result<NamedPipeServer> {
        let rules: Vec<u16> = format!("O:{}D:P(D;;GA;;;NU)(A;;GA;;;OW)(A;;GA;;;SY)", me()?).encode_utf16().chain([0]).collect();
        let mut descriptor = null_mut();
        // SAFETY: the text ends with a zero, and the descriptor is freed after the pipe has copied it.
        unsafe {
            ensure!(ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut()) != 0, "{}", Error::last_os_error());
            let mut access = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
            let pipe = ServerOptions::new().first_pipe_instance(first).reject_remote_clients(true).create_with_security_attributes_raw(name, (&raw mut access).cast());
            LocalFree(descriptor);
            Ok(pipe?)
        }
    }

    impl Listener {
        pub async fn open(dir: &Path) -> Result<Self> { let name = name(dir); Ok(Self { next: serve(&name, true).context("Orion Dive already runs in the background")?, name }) }

        pub async fn accept(&mut self) -> Result<NamedPipeServer> {
            self.next.connect().await?;
            let next = serve(&self.name, false)?;
            Ok(std::mem::replace(&mut self.next, next))
        }
    }

    pub async fn connect(dir: &Path) -> Result<NamedPipeClient> {
        let pipe = ClientOptions::new().open(name(dir))?;
        // Every user of this computer can make a pipe with this name and wait, but not one that belongs to somebody else. Nothing has been said yet.
        ensure!(owner(&pipe)? == me()?, "this pipe belongs to another user");
        Ok(pipe)
    }
}
