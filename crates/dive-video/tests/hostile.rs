//! A paired computer can be in the wrong hands. What it sends as pictures must not harm the one that looks at them.

mod common;

use common::desk;
use dive_video::{Decoder, Encoder, Picture, View};

const ALL: View = View { w: 9999, h: 9999, fps: 30 };

/// Writes the numbers that describe a stream.
#[derive(Default)]
struct Bits { out: Vec<u8>, free: u32 }

impl Bits {
    fn put(&mut self, v: u64, n: u32) {
        for i in (0..n).rev() {
            if self.free == 0 { self.out.push(0); self.free = 8; }
            self.free -= 1;
            *self.out.last_mut().unwrap() |= ((v >> i & 1) as u8) << self.free;
        }
    }

    fn number(&mut self, v: u32) { let v = v as u64 + 1; let n = 64 - v.leading_zeros(); self.put(0, n - 1); self.put(v, n); }
}

/// The description of a stream with blocks of 16 points, the old pictures to keep, and what to cut off: left, right, top, bottom, in steps of two.
fn description(w: u32, h: u32, kept: u32, cut: [u32; 4]) -> Vec<u8> {
    let mut b = Bits { out: vec![0x67, 66, 0xc0, 52], free: 0 };
    for v in [0, 11, 2, kept] { b.number(v); }
    b.put(0, 1);
    for v in [w - 1, h - 1] { b.number(v); }
    b.put(0b111, 3);
    for v in cut { b.number(v); }
    b.put(0b01, 2);
    // Two empty bytes in a row would look like the start of the next piece.
    let mut out = vec![0, 0, 0, 1];
    for v in b.out { if v < 4 && out.len() > 6 && out.ends_with(&[0, 0]) { out.push(3); } out.push(v); }
    out
}

/// A full picture of our own encoder without the description at its beginning.
fn body(w: u32, h: u32) -> Vec<u8> {
    let data = Encoder::new().unwrap().encode(&desk(w, h, 1), ALL, 60_000_000, true).unwrap().data;
    let end = 5 + data[5..].windows(4).position(|p| p == [0, 0, 0, 1]).unwrap();
    data[end..].to_vec()
}

fn message(parts: &[&[u8]]) -> Vec<u8> { parts.concat() }

/// The memory that this program holds, in megabytes.
#[cfg(target_os = "linux")]
fn held() -> usize { std::fs::read_to_string("/proc/self/statm").unwrap().split(' ').nth(1).unwrap().parse::<usize>().unwrap() / 256 }

#[test]
fn edges_that_are_not_there_are_not_cut_off() {
    let body = body(640, 400);
    let mut p = Picture::default();
    assert!(Decoder::new().unwrap().decode(&message(&[&description(40, 25, 1, [0; 4]), &body]), &mut p).unwrap() && (p.w, p.h) == (640, 400));
    assert!(Decoder::new().unwrap().decode(&message(&[&description(40, 25, 1, [0, 7, 0, 7]), &body]), &mut p).unwrap() && (p.w, p.h) == (626, 386));
    // The first two add up to less than nothing in 32 bits. The library would let them pass and begin to read 46 MB behind its picture.
    for (kept, cut) in [(3, [0, 0, 32769, 2147450880]), (7, [32769, 2147450880, 0, 0]), (1, [160, 160, 0, 0]), (1, [0, 0, 100, 100])] {
        let (honest, evil) = (description(40, 25, 1, [0; 4]), description(40, 25, kept, cut));
        let mut decoder = Decoder::new().unwrap();
        assert!(decoder.decode(&message(&[&evil, &body]), &mut p).is_err(), "{cut:?}");
        assert!(decoder.decode(&message(&[&honest, &evil, &body]), &mut p).is_err(), "{cut:?}");
        assert!(decoder.decode(&message(&[&honest, &body]), &mut p).unwrap());
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_stream_cannot_ask_for_much_memory() {
    // 4096 x 2304, the most that the library takes, with sixteen old pictures.
    let body = body(4096, 2304);
    let (mut decoder, mut p, before) = (Decoder::new().unwrap(), Picture::default(), held());
    let _ = decoder.decode(&message(&[&description(240, 135, 16, [0; 4]), &body]), &mut p);
    println!("{} MB more", held() - before);
    assert!(held() - before < 150);
}

#[test]
fn a_message_is_one_picture() {
    // A picture in which nothing changes takes a few bytes, so a message has room for hours of them.
    let screen = desk(640, 400, 1);
    let (mut encoder, mut p) = (Encoder::new().unwrap(), Picture::default());
    let full = encoder.encode(&screen, ALL, 60_000_000, true).unwrap().data;
    let mut many = full.clone();
    for _ in 0..200 { many.extend(encoder.encode(&screen, ALL, 60_000_000, false).unwrap().data); }
    println!("{} bytes for a picture without news", (many.len() - full.len()) / 200);
    assert!(Decoder::new().unwrap().decode(&many, &mut p).is_err());
}
