//! There and back: what goes into the encoder comes out of the decoder.

mod common;

use common::{Dice, compare, desk, even, fill, write};
use dive_host::Frame;
use dive_video::{Decoder, Encoder, Picture, View};

const FAST: u32 = 60_000_000;
const ALL: View = View { w: 9999, h: 9999, fps: 30 };

#[test]
fn text_comes_through_crisp() {
    let screen = desk(1920, 1080, 5);
    for view in [ALL, View { w: 1280, h: 720, fps: 30 }, View { w: 800, h: 480, fps: 30 }] {
        let (mut encoder, mut decoder, mut picture) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
        let e = encoder.encode(&screen, view, FAST, true).unwrap();
        assert!(decoder.decode(&e.data, &mut picture).unwrap());
        let like = compare(&screen.fit(view.w, view.h, false).unwrap(), &picture);
        println!("{} x {}: {} KB, {like}", e.w, e.h, e.data.len() / 1000);
        assert!(e.key && like.all > 31.0 && like.light > 37.0 && like.edges > 0.97);
    }
}

#[test]
fn colours_come_back_as_they_were() {
    let mut f = Frame { w: 1280, h: 720, data: vec![0; 1280 * 720 * 4] };
    let level = |i: u32| [0, 40, 85, 128, 170, 213, 255][i as usize];
    let patch = |i: u32| [level(i % 7), level(i / 7 % 7), level(i / 49 % 7)];
    for i in 0..343 { fill(&mut f, i % 20 * 64, i / 20 * 40, 64, 40, patch(i)); }
    let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
    decoder.decode(&encoder.encode(&f, ALL, FAST, true).unwrap().data, &mut p).unwrap();
    let (mut worst, mut sum) = (0, 0u32);
    for i in 0..343 {
        // The middle of the patch. At its edges the halved colours of two patches meet.
        let at = ((i / 20 * 40 + 20) * 1280 + i % 20 * 64 + 32) as usize * 4;
        for (c, want) in patch(i).into_iter().enumerate() { let d = p.rgba[at + c].abs_diff(want); worst = worst.max(d); sum += d as u32; }
        assert_eq!(p.rgba[at + 3], 255);
    }
    println!("343 colours: {worst} steps at most, {:.2} on average", sum as f64 / 343.0 / 3.0);
    assert!(worst <= 3);
}

#[test]
fn every_size_works() {
    for (w, h) in [(1, 1), (2, 2), (3, 200), (15, 17), (16, 16), (17, 33), (33, 19), (130, 98), (641, 367), (801, 479), (1366, 768), (1919, 1079), (200, 3000)] {
        for view in [ALL, View { w: 300, h: 200, fps: 30 }, View { w: 17, h: 90, fps: 30 }, View { w: 0, h: 0, fps: 0 }] {
            let screen = desk(w, h, 3);
            let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
            for i in 0..3 {
                let e = encoder.encode(&screen, view, FAST, false).unwrap();
                assert_eq!(e.key, i == 0);
                assert!(decoder.decode(&e.data, &mut p).unwrap());
                assert_eq!((p.w, p.h, p.rgba.len()), (e.w as u32, e.h as u32, e.w as usize * e.h as usize * 4), "{w} x {h} in {view:?}");
                assert!(p.w % 2 == 0 && p.h % 2 == 0);
            }
            if view == ALL && w >= 16 && h >= 16 { let like = compare(&even(&screen), &p); assert!(like.light > 36.0 && like.all > 30.0, "{w} x {h}: {like}"); }
        }
    }
}

#[test]
fn the_largest_screens_work() {
    for (screen, size) in [((3840, 2160), (3840, 2160)), ((2160, 3840), (2160, 3840)), ((5120, 2880), (3840, 2160))] {
        let mut f = Frame { w: screen.0, h: screen.1, data: vec![200; (screen.0 * screen.1 * 4) as usize] };
        fill(&mut f, screen.0 / 2, screen.1 / 2, 300, 200, [10, 20, 30]);
        let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
        let e = encoder.encode(&f, ALL, FAST, false).unwrap();
        assert_eq!((e.w, e.h), size);
        assert!(decoder.decode(&e.data, &mut p).unwrap());
        let at = ((p.h / 2 + 50) * p.w + p.w / 2 + 50) as usize * 4;
        assert!(p.rgba[at].abs_diff(10) <= 3 && p.rgba[at + 2].abs_diff(30) <= 3 && p.rgba[0].abs_diff(200) <= 3);
    }
}

#[test]
fn a_new_size_starts_with_a_full_picture() {
    let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
    let small = View { w: 800, h: 480, fps: 30 };
    for (screen, view, size, key) in [
        ((1280, 800), ALL, (1280, 800), true), ((1280, 800), ALL, (1280, 800), false), ((1280, 800), small, (768, 480), true),
        ((1280, 800), small, (768, 480), false), ((1920, 1080), small, (800, 450), true), ((640, 480), ALL, (640, 480), true), ((1280, 800), ALL, (1280, 800), true),
    ] {
        let screen = desk(screen.0, screen.1, 11);
        let e = encoder.encode(&screen, view, FAST, false).unwrap();
        assert_eq!((e.w, e.h, e.key), (size.0, size.1, key));
        assert!(decoder.decode(&e.data, &mut p).unwrap());
        assert!(compare(&screen.fit(view.w, view.h, false).unwrap(), &p).light > 37.0);
    }
}

#[test]
fn changes_add_up_to_the_same_picture() {
    let mut screen = desk(1280, 800, 9);
    let (mut encoder, mut decoder, mut p, mut dice) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default(), Dice(77));
    decoder.decode(&encoder.encode(&screen, ALL, FAST, true).unwrap().data, &mut p).unwrap();
    let first = compare(&screen, &p);
    let mut bytes = 0;
    for i in 0..60 {
        let (x, y) = (dice.roll(1100), dice.roll(700));
        match i % 3 {
            0 => fill(&mut screen, x, y, 90, 40, [dice.roll(256) as u8, dice.roll(256) as u8, dice.roll(256) as u8]),
            1 => write(&mut screen, x, y, 40, 16, [0; 3], &mut dice),
            // Moves everything up by some rows, as scrolling does.
            _ => screen.data.copy_within(1280 * 4 * 24.., 0),
        }
        let e = encoder.encode(&screen, ALL, FAST, false).unwrap();
        bytes += if e.key { 0 } else { e.data.len() };
        decoder.decode(&e.data, &mut p).unwrap();
    }
    let last = compare(&screen, &p);
    println!("{first}; after 60 changes of {} bytes each: {last}", bytes / 60);
    assert!(last.light > first.light - 1.5 && last.edges > first.edges - 0.01);
}

#[test]
fn another_colour_of_the_same_brightness_is_a_change() {
    let mut f = Frame { w: 320, h: 200, data: vec![0; 320 * 200 * 4] };
    // Both have a brightness of 101 in BT.709.
    fill(&mut f, 0, 0, 320, 200, [200, 81, 0]);
    let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
    decoder.decode(&encoder.encode(&f, ALL, FAST, true).unwrap().data, &mut p).unwrap();
    fill(&mut f, 96, 64, 64, 64, [0, 126, 150]);
    let e = encoder.encode(&f, ALL, FAST, false).unwrap();
    decoder.decode(&e.data, &mut p).unwrap();
    let at = (90 * 320 + 120) * 4;
    println!("{:?}, full: {}", &p.rgba[at..at + 3], e.key);
    assert!([0u8, 126, 150].iter().zip(&p.rgba[at..]).all(|(a, b)| a.abs_diff(*b) <= 4));
}

#[test]
fn a_slow_line_gets_a_coarse_picture_that_becomes_sharp() {
    let screen = desk(1280, 800, 21);
    let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
    // 1.5 Mbit/s, which is 19 KB for a picture.
    let coarse = encoder.encode(&screen, ALL, 1_500_000, true).unwrap();
    decoder.decode(&coarse.data, &mut p).unwrap();
    let before = compare(&screen, &p);
    let mut fine = Vec::new();
    for _ in 0..3 {
        let e = encoder.encode(&screen, ALL, FAST, false).unwrap();
        decoder.decode(&e.data, &mut p).unwrap();
        assert!(!e.key);
        fine.push(e.data.len());
    }
    let after = compare(&screen, &p);
    println!("{} KB: {before}; then {fine:?} bytes: {after}", coarse.data.len() / 1000);
    assert!(before.edges > 0.8 && after.light > 37.0 && after.edges > 0.97);
    // Sharp is sharp. Nothing is sent twice.
    assert!(fine[0] > 20_000 && fine[1] < fine[0] / 20 && fine[2] < 1000);
}

#[test]
fn damage_is_an_error_once_and_a_full_picture_heals_it() {
    let mut screen = desk(640, 400, 2);
    let (mut encoder, mut p, mut dice) = (Encoder::new().unwrap(), Picture::default(), Dice(1234));
    let full = encoder.encode(&screen, ALL, FAST, true).unwrap().data;
    fill(&mut screen, 100, 100, 200, 90, [200, 30, 30]);
    write(&mut screen, 100, 100, 200, 90, [255; 3], &mut Dice(5));
    let part = encoder.encode(&screen, ALL, FAST, false).unwrap().data;
    let after = encoder.encode(&screen, ALL, FAST, false).unwrap().data;
    let heal = encoder.encode(&screen, ALL, FAST, true).unwrap().data;

    let mut decoder = Decoder::new().unwrap();
    assert!(decoder.decode(&part, &mut p).is_err(), "it needs an earlier one");
    assert!(!decoder.decode(&after, &mut p).unwrap());
    let (mut noticed, mut tried) = (0, 0);
    for round in 0..200 {
        let mut decoder = Decoder::new().unwrap();
        let victim = if round % 2 == 0 { &full } else { &part };
        if round % 2 == 1 { assert!(decoder.decode(&full, &mut p).unwrap()); }
        let mut data = victim.clone();
        let at = dice.roll(data.len() as u32) as usize;
        match round / 2 % 4 {
            0 => data.truncate(at),
            1 => for i in 0..8 { let n = data.len(); data[(at + i) % n] = dice.roll(256) as u8; },
            2 => { data.drain(at / 2..at / 2 + at / 3); }
            _ => data[at..].fill(0),
        }
        tried += 1;
        // Wrong points can be valid. But whatever comes, it does not break off, and the next full picture is right.
        if decoder.decode(&data, &mut p).is_err() {
            noticed += 1;
            assert!(!decoder.decode(&after, &mut p).unwrap());
        }
        assert!(decoder.decode(&heal, &mut p).unwrap());
        assert!(compare(&screen, &p).light > 37.0);
    }
    println!("{noticed} of {tried} damaged pictures noticed");
    assert!(noticed > tried * 3 / 4);
    for junk in [&[][..], &[0], &[0, 0, 1], &[0, 0, 0, 1, 0x67], &[255; 3000]] {
        let _ = Decoder::new().unwrap().decode(junk, &mut p);
        let mut decoder = Decoder::new().unwrap();
        decoder.decode(&full, &mut p).unwrap();
        assert!(!decoder.decode(junk, &mut p).unwrap_or(false));
    }
}

#[test]
fn a_missing_picture_is_noticed() {
    let mut screen = desk(640, 400, 2);
    let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
    let mut pictures = Vec::new();
    for i in 0..4 {
        fill(&mut screen, 50 * i, 100, 40, 90, [200, 30, 30]);
        pictures.push(encoder.encode(&screen, ALL, FAST, i == 0).unwrap().data);
    }
    assert!(decoder.decode(&pictures[0], &mut p).unwrap());
    assert!(decoder.decode(&pictures[1], &mut p).unwrap());
    assert!(decoder.decode(&pictures[3], &mut p).is_err());
}
