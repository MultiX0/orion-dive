//! Pictures as the graphics driver hands them out, turned upright and toned down into an ordinary frame.

use crate::Frame;

/// How far the desktop is turned to the right against the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn { None, Quarter, Half, ThreeQuarters }

/// A part of the driver's picture. `pitch` bytes lie between two rows, (x, y) is its place in the picture as the panel has it.
pub struct Piece<'a> { pub data: &'a [u8], pub pitch: usize, pub x: usize, pub y: usize, pub w: usize, pub h: usize }

/// Copies a part into the frame. With `tones` the part has half floats, otherwise bytes in the order of the frame.
///
/// The fourth byte becomes 255: scaling a picture takes it for transparency, and drivers leave anything there.
pub fn put(frame: &mut Frame, turn: Turn, piece: &Piece, tones: Option<&[u8]>) {
    let (fw, fh) = (frame.w as usize, frame.h as usize);
    let (panel_w, panel_h) = if matches!(turn, Turn::Quarter | Turn::ThreeQuarters) { (fh, fw) } else { (fw, fh) };
    let size = if tones.is_some() { 8 } else { 4 };
    if piece.x >= panel_w || piece.y >= panel_h { return; }
    let (w, h) = (piece.w.min(panel_w - piece.x), piece.h.min(panel_h - piece.y));
    for row in 0..h {
        let start = row * piece.pitch;
        let Some(from) = piece.data.get(start..start + w * size) else { return };
        let (x, y) = (piece.x, piece.y + row);
        if turn == Turn::None && tones.is_none() {
            let at = (y * fw + x) * 4;
            opaque(&mut frame.data[at..at + w * 4], from);
            continue;
        }
        let (mut at, step) = match turn {
            Turn::None => (y * fw + x, 1),
            Turn::Quarter => (x * fw + fw - 1 - y, fw as isize),
            Turn::Half => ((fh - 1 - y) * fw + fw - 1 - x, -1),
            Turn::ThreeQuarters => ((fh - 1 - x) * fw + y, -(fw as isize)),
        };
        for p in from.chunks_exact(size) {
            let bgrx = match tones {
                Some(t) => { let tone = |i: usize| t[u16::from_le_bytes([p[i], p[i + 1]]) as usize]; [tone(4), tone(2), tone(0), 255] }
                None => [p[0], p[1], p[2], 255],
            };
            frame.data[at * 4..at * 4 + 4].copy_from_slice(&bgrx);
            at = at.wrapping_add_signed(step);
        }
    }
}

/// Copies pixels and fills the fourth byte, four pixels at once so that it is also quick in programs built without optimisation.
pub fn opaque(to: &mut [u8], from: &[u8]) {
    let n = to.len().min(from.len()) / 4 * 4;
    let to = &mut to[..n];
    to.copy_from_slice(&from[..n]);
    let (start, middle, end) = unsafe { to.align_to_mut::<u128>() };
    if start.len() % 4 == 0 {
        for four in middle { *four |= 0xff00_0000_ff00_0000_ff00_0000_ff00_0000; }
        for p in start.chunks_exact_mut(4).chain(end.chunks_exact_mut(4)) { p[3] = 255; }
    } else {
        for p in to.chunks_exact_mut(4) { p[3] = 255; }
    }
}

/// Bytes for every half float of a screen with a wide range of brightness. `white` is the light value of plain white.
///
/// Whatever is brighter than white is cut off, so that ordinary windows look as they do on an ordinary screen.
pub fn tones(white: f32) -> Vec<u8> {
    let white = if white.is_finite() && white > 0.1 { white } else { 1.0 };
    (0..=u16::MAX).map(|bits| {
        let v = (half(bits) / white).clamp(0.0, 1.0);
        let v = if v.is_nan() { 0.0 } else if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    }).collect()
}

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exponent, fraction) = ((bits >> 10 & 31) as i32, (bits & 1023) as f32);
    sign * match exponent {
        0 => fraction * 2f32.powi(-24),
        31 if fraction == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        e => (1024.0 + fraction) * 2f32.powi(e - 25),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(w: u32, h: u32) -> Frame { Frame { w, h, data: vec![0; (w * h * 4) as usize] } }

    /// A picture whose first byte counts the pixels.
    fn counted(n: usize) -> Vec<u8> { (0..n).flat_map(|i| [i as u8, 0, 0, 0]).collect() }

    fn blues(f: &Frame) -> Vec<u8> { f.data.chunks(4).map(|p| p[0]).collect() }

    #[test]
    fn turned_screens_stand_upright() {
        // The panel shows 0 1 2 over 3 4 5.
        let whole = |data: &[u8], turn, w, h| { let mut f = empty(w, h); put(&mut f, turn, &Piece { data, pitch: 12, x: 0, y: 0, w: 3, h: 2 }, None); blues(&f) };
        let data = counted(6);
        assert_eq!(whole(&data, Turn::None, 3, 2), [0, 1, 2, 3, 4, 5]);
        assert_eq!(whole(&data, Turn::Quarter, 2, 3), [3, 0, 4, 1, 5, 2]);
        assert_eq!(whole(&data, Turn::Half, 3, 2), [5, 4, 3, 2, 1, 0]);
        assert_eq!(whole(&data, Turn::ThreeQuarters, 2, 3), [2, 5, 1, 4, 0, 3]);
    }

    #[test]
    fn parts_land_where_the_whole_picture_has_them() {
        let data = counted(40);
        for (turn, w, h) in [(Turn::None, 8, 5), (Turn::Quarter, 5, 8), (Turn::Half, 8, 5), (Turn::ThreeQuarters, 5, 8)] {
            let mut whole = empty(w, h);
            put(&mut whole, turn, &Piece { data: &data, pitch: 32, x: 0, y: 0, w: 8, h: 5 }, None);
            let mut parts = empty(w, h);
            for (x, y, pw, ph) in [(0, 0, 3, 5), (3, 0, 5, 2), (3, 2, 5, 3)] {
                put(&mut parts, turn, &Piece { data: &data[(y * 8 + x) * 4..], pitch: 32, x, y, w: pw, h: ph }, None);
            }
            assert_eq!(whole.data, parts.data, "{turn:?}");
            assert!(whole.data.chunks(4).all(|p| p[3] == 255));
        }
    }

    #[test]
    fn parts_outside_are_cut_off() {
        let mut f = empty(4, 4);
        put(&mut f, Turn::None, &Piece { data: &counted(16), pitch: 16, x: 2, y: 3, w: 4, h: 4 }, None);
        assert_eq!(blues(&f)[14..], [0, 1]);
        put(&mut f, Turn::None, &Piece { data: &counted(16), pitch: 16, x: 9, y: 0, w: 4, h: 4 }, None);
        put(&mut f, Turn::None, &Piece { data: &[1, 2, 3], pitch: 16, x: 0, y: 0, w: 4, h: 4 }, None);
        assert_eq!(blues(&f)[..14], [0; 14]);
    }

    #[test]
    fn the_fourth_byte_is_filled_wherever_a_row_begins() {
        let from: Vec<u8> = (0..200).collect();
        for start in 0..20 { for n in [0, 4, 16, 36, 100, 160] {
            let mut to = [7u8; 200];
            opaque(&mut to[start..start + n], &from[..n]);
            for (i, v) in to.iter().enumerate() {
                let expected = if i < start || i >= start + n { 7 } else if (i - start) % 4 == 3 { 255 } else { (i - start) as u8 };
                assert_eq!(*v, expected, "byte {i} of {n} from {start}");
            }
        } }
    }

    #[test]
    fn half_floats() {
        assert_eq!((half(0x3c00), half(0x4000), half(0x3800), half(0xbc00), half(0)), (1.0, 2.0, 0.5, -1.0, 0.0));
        assert_eq!(half(0x7bff), 65504.0);
        assert!(half(0x7c00).is_infinite() && half(0x7e00).is_nan());
        assert!((half(1) - 5.96e-8).abs() < 1e-9);
    }

    #[test]
    fn white_stays_white_on_bright_screens() {
        // 200 nits are 2.5 in these units.
        let t = tones(2.5);
        assert_eq!((t[0x4100], t[0], t[0x7c00], t[0x7e00], t[0xbc00]), (255, 0, 255, 0, 0));
        assert_eq!(t[0x4900], 255);
        // Middle grey: 0.2140 of white is byte 127.
        let grey = (0..0x7c00u16).min_by(|a, b| (half(*a) - 0.535).abs().total_cmp(&(half(*b) - 0.535).abs())).unwrap();
        assert!((126..=128).contains(&t[grey as usize]));
        assert!(t[..0x7c00].windows(2).all(|p| p[0] <= p[1]));
        assert_eq!(tones(f32::NAN)[0x3c00], 255);
    }

    #[test]
    fn toned_pictures_have_the_right_order() {
        let t = tones(1.0);
        let one = 0x3c00u16.to_le_bytes();
        // Pure red as half floats: red, green, blue, opacity.
        let red = [one[0], one[1], 0, 0, 0, 0, one[0], one[1]];
        let mut f = empty(1, 1);
        put(&mut f, Turn::None, &Piece { data: &red, pitch: 8, x: 0, y: 0, w: 1, h: 1 }, Some(&t));
        assert_eq!(f.data, [0, 0, 255, 255]);
    }
}
