//! The C interface for Flutter, as described in docs/CORE.md.

use std::{ffi::{CString, c_void}, ptr::null, sync::{Arc, Mutex, MutexGuard}};

use dive_core::{Core, Reader, Sink};

/// `Dart_CObject` of the Dart SDK as far as a string needs it: the kind, and a union of at most five words.
#[repr(C)]
struct DartObject { kind: i32, value: [u64; 5] }

const DART_STRING: i32 = 5;

/// `Dart_PostCObject`. It copies the message before it returns.
type Post = unsafe extern "C" fn(port: i64, message: *mut DartObject) -> bool;

struct Running { core: Core, pictures: Reader }

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<Running>> { RUNNING.lock().unwrap_or_else(|e| e.into_inner()) }

/// # Safety
/// `json` points to `length` readable bytes.
unsafe fn text<'a>(json: *const u8, length: usize) -> Option<&'a str> {
    if json.is_null() { return None; }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(json, length) }).ok()
}

/// # Safety
/// `post_cobject` is `NativeApi.postCObject` of the running Dart VM, `json` points to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_start(post_cobject: *mut c_void, port: i64, json: *const u8, length: usize) -> bool {
    let Some(start) = (unsafe { text(json, length) }) else { return false };
    if post_cobject.is_null() { return false; }
    let post: Post = unsafe { std::mem::transmute(post_cobject) };
    let sink: Sink = Arc::new(move |event: String| {
        let Ok(event) = CString::new(event) else { return };
        let mut message = DartObject { kind: DART_STRING, value: [event.as_ptr() as usize as u64, 0, 0, 0, 0] };
        // A port that is gone makes this return false, which is fine: nobody listens any more.
        unsafe { post(port, &mut message) };
    });
    let mut place = running();
    if let Some(r) = place.as_ref() { r.core.again(sink); return true; }
    match Core::start(start, sink) {
        Ok(core) => { let pictures = core.pictures(); *place = Some(Running { core, pictures }); true }
        Err(e) => { eprintln!("orion-dive: {e:#}"); false }
    }
}

/// # Safety
/// `json` points to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_send(json: *const u8, length: usize) {
    if let (Some(command), Some(r)) = (unsafe { text(json, length) }, running().as_ref()) { r.core.send(command); }
}

/// # Safety
/// `n`, `w` and `h` can be written to. The result is valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_picture(n: *mut u32, w: *mut u32, h: *mut u32) -> *const u8 {
    let mut place = running();
    let Some((number, width, height, pixels)) = place.as_mut().and_then(|r| r.pictures.newest()) else { return null() };
    unsafe { (*n, *w, *h) = (number, width, height); }
    pixels.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn dive_stop() { drop(running().take()); }

/// `Native.start` of the plugin `system`, called before the window opens. The network asks Android for its name servers through
/// this, and the sound for its devices.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_multix0_orion_1dive_system_Native_start<'a>(mut env: jni::EnvUnowned<'a>, _class: jni::objects::JClass<'a>, context: jni::objects::JObject<'a>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    env.with_env(|env| -> jni::errors::Result<()> {
        let (machine, context) = (env.get_java_vm()?, env.new_global_ref(&context)?);
        // SAFETY: the machine lives as long as the process, and the reference to the application is never given back.
        ONCE.call_once(|| unsafe { ndk_context::initialize_android_context(machine.get_raw().cast(), context.into_raw().cast()) });
        Ok(())
    }).resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `Native.network` of the plugin: the phone has moved to another network. Nothing else tells the connection.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_multix0_orion_1dive_system_Native_network<'a>(_env: jni::EnvUnowned<'a>, _class: jni::objects::JClass<'a>) {
    if let Some(r) = running().as_ref() { r.core.send(r#"{"do":"network"}"#); }
}

#[cfg(test)]
mod tests {
    use std::{ffi::{CStr, c_char}, ptr::null_mut, sync::mpsc, time::Duration};

    use super::*;

    static HEARD: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);

    /// Reads the message the way the Dart VM does.
    unsafe extern "C" fn post(port: i64, message: *mut DartObject) -> bool {
        let m = unsafe { &*message };
        assert_eq!((port, m.kind), (7, DART_STRING));
        let s = unsafe { CStr::from_ptr(m.value[0] as usize as *const c_char) }.to_str().unwrap().to_owned();
        HEARD.lock().unwrap().as_ref().unwrap().send(s).is_ok()
    }

    #[test]
    fn starts_answers_and_stops() {
        let (tx, rx) = mpsc::channel();
        *HEARD.lock().unwrap() = Some(tx);
        let dir = std::env::temp_dir().join(format!("dive-ffi-{}", std::process::id()));
        let start = serde_json::json!({ "do": "start", "data_dir": dir, "name": "Deck", "os": "android" }).to_string();
        let until = |on: &str| loop { let v: serde_json::Value = serde_json::from_str(&rx.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap(); if v["on"] == on { return v; } };
        unsafe {
            assert!(!dive_start(null_mut(), 7, start.as_ptr(), start.len()));
            assert!(dive_start(post as *mut c_void, 7, start.as_ptr(), start.len()));
            assert_eq!(until("ready")["me"]["name"], "Deck");
            let command = r#"{"do":"settings","voice":{"speak":false},"marks":false}"#;
            dive_send(command.as_ptr(), command.len());
            let s = until("settings");
            assert_eq!((&s["settings"]["voice"]["speak"], &s["settings"]["marks"], &s["settings"]["voice"]["provider"]), (&false.into(), &false.into(), &"fish".into()));
            let (mut n, mut w, mut h) = (0, 0, 0);
            assert!(dive_picture(&mut n, &mut w, &mut h).is_null());
            // A hot restart: the same core tells everything again.
            assert!(dive_start(post as *mut c_void, 7, start.as_ptr(), start.len()));
            assert_eq!(until("ready")["settings"]["marks"], false);
        }
        dive_stop();
        dive_stop();
    }
}
