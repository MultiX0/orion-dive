//! A library with the C interface of docs/CORE.md that answers every command with itself. For native_test.dart.

use std::{ffi::{CString, c_char, c_void}, ptr::null, slice, str, sync::Mutex, thread};

#[repr(C)]
struct DartObject { kind: i32, value: [u64; 5] }
type Post = unsafe extern "C" fn(i64, *mut DartObject) -> bool;

static PORT: Mutex<Option<(Post, i64)>> = Mutex::new(None);
static PICTURE: Mutex<(u32, [u8; 32])> = Mutex::new((0, [0; 32]));

fn post(kind: i32, text: &str) {
    let text = CString::new(text).unwrap();
    if let Some((post, port)) = *PORT.lock().unwrap() {
        let mut message = DartObject { kind, value: [if kind == 5 { text.as_ptr() as *const c_char as u64 } else { 7 }, 0, 0, 0, 0] };
        unsafe { post(port, &mut message) };
    }
}

fn quoted(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_start(function: *mut c_void, port: i64, json: *const u8, length: usize) -> bool {
    let text = str::from_utf8(unsafe { slice::from_raw_parts(json, length) }).unwrap().to_owned();
    if text.contains("refuse") { return false; }
    *PORT.lock().unwrap() = Some((unsafe { std::mem::transmute::<*mut c_void, Post>(function) }, port));
    // Events come from threads that Dart knows nothing about.
    thread::spawn(move || {
        post(5, &format!(r#"{{"on":"ready","me":{{"id":"me","name":{}}}}}"#, quoted(&text)));
        for bad in ["", "{", "[]", "null", r#"{"on":"tomorrow"}"#, r#"{"on":7}"#] { post(5, bad); }
        post(2, "");
        for n in 0..2000 { post(5, &format!(r#"{{"on":"spoken","id":1,"chars":{n}}}"#)); }
    }).join().is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_send(json: *const u8, length: usize) {
    let text = str::from_utf8(unsafe { slice::from_raw_parts(json, length) }).unwrap();
    post(5, &format!(r#"{{"on":"say","id":1,"text":{},"end":true}}"#, quoted(text)));
}

/// Four by two pixels. The first call finds nothing yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dive_picture(n: *mut u32, w: *mut u32, h: *mut u32) -> *const u8 {
    let mut picture = PICTURE.lock().unwrap();
    picture.0 += 1;
    if picture.0 == 1 { return null(); }
    let number = picture.0;
    for (i, byte) in picture.1.iter_mut().enumerate() { *byte = i as u8 + number as u8; }
    unsafe { (*n, *w, *h) = (number, 4, 2) };
    picture.1.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn dive_stop() { *PORT.lock().unwrap() = None; }
