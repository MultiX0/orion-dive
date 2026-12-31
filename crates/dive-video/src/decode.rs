//! The controller's end: compressed pictures back into points.

use anyhow::{Context, Result, bail, ensure};
use openh264::{OpenH264API, decoder::{Decoder as Codec, DecoderConfig, Flush}, formats::YUVSource};
use yuv::{YuvPlanarImage, yuv420_to_rgba};

use crate::{Picture, canvas::{MATRIX, RANGE}, h264::LARGEST};

pub struct Decoder { codec: Codec, state: State }

#[derive(PartialEq)]
enum State { Fresh, Going, Waiting }

impl Decoder {
    pub fn new() -> Result<Self> { Ok(Self { codec: codec()?, state: State::Fresh }) }

    /// Unpacks into `into`, reusing its memory. `false` when there is no picture yet.
    ///
    /// Damaged or missing data is an error, once: ask for a full picture then. Until that one comes the answer is `false`.
    pub fn decode(&mut self, data: &[u8], into: &mut Picture) -> Result<bool> {
        match (stands_alone(data), &self.state) {
            (false, State::Waiting) => return Ok(false),
            (false, State::Fresh) => { self.state = State::Waiting; bail!("the first picture needs an earlier one") }
            _ => {}
        }
        match self.unpack(data, into) {
            Ok(()) => { self.state = State::Going; Ok(true) }
            Err(e) => {
                // What the damaged data left behind goes with the old codec.
                (self.codec, self.state) = (codec()?, State::Waiting);
                Err(e)
            }
        }
    }

    fn unpack(&mut self, data: &[u8], into: &mut Picture) -> Result<()> {
        check(data)?;
        let p = self.codec.decode(data).context("the picture is damaged")?.context("the picture is not complete")?;
        let ((w, h), (y_stride, u_stride, v_stride)) = (p.dimensions(), p.strides());
        (into.w, into.h) = (w as u32, h as u32);
        into.rgba.resize(w * h * 4, 255);
        let from = YuvPlanarImage {
            y_plane: p.y(), y_stride: y_stride as u32, u_plane: p.u(), u_stride: u_stride as u32, v_plane: p.v(), v_stride: v_stride as u32,
            width: w as u32, height: h as u32,
        };
        // Every colour value goes to its four points as it is. Smoothing them puts a dirty rim around letters.
        yuv420_to_rgba(&from, &mut into.rgba, w as u32 * 4, RANGE, MATRIX).context("the picture has a strange size")
    }
}

// Waiting for later data would hold every picture back by one.
fn codec() -> Result<Codec> { Ok(Codec::with_api_config(OpenH264API::from_source(), DecoderConfig::new().flush_after_decode(Flush::NoFlush))?) }

/// Pictures that need no earlier one begin with the description of the stream.
fn stands_alone(data: &[u8]) -> bool {
    let zeros = data.iter().take_while(|b| **b == 0).count();
    zeros >= 2 && data.get(zeros) == Some(&1) && data.get(zeros + 1).is_some_and(|b| matches!(b & 31, 5 | 7))
}

/// Lets through only what our encoder makes. The library cuts off edges that are larger than the picture and then reads foreign memory, it
/// keeps as many old pictures as the stream likes, and it unpacks all pictures of a message, of which a small one can hold hours.
fn check(data: &[u8]) -> Result<()> {
    let marks: Vec<usize> = data.windows(3).enumerate().filter(|(_, w)| *w == [0, 0, 1]).map(|(i, _)| i).chain([data.len()]).collect();
    let mut pictures = 0;
    for piece in marks.windows(2).map(|m| &data[m[0] + 3..m[1]]) {
        match piece.first().map(|b| b & 31) {
            Some(1 | 5) => pictures += 1,
            Some(7) => ensure!(modest(piece) == Some(true), "the picture is described in a way that is not allowed"),
            Some(6 | 8 | 9) | None => {}
            Some(kind) => bail!("a piece of the kind {kind} does not belong into a picture"),
        }
    }
    ensure!(pictures < 2, "more than one picture in a message");
    Ok(())
}

/// Reads the description of a stream as far as the size. It has no empty bytes in a row, so nothing in it is escaped.
fn modest(piece: &[u8]) -> Option<bool> {
    if piece.windows(2).any(|w| w == [0, 0]) { return None; }
    let mut bits = Bits(piece, 8);
    let baseline = bits.take(8)? == 66;
    bits.take(16)?;
    for _ in 0..2 { bits.number()?; }
    match bits.number()? { 0 => { bits.number()?; } 2 => {} _ => return None }
    let kept = bits.number()?;
    bits.take(1)?;
    let points = (bits.number()? + 1) * (bits.number()? + 1) * 256;
    bits.take(2)?;
    // In steps of two points. Only what fills up the last blocks is cut off.
    let edges = bits.take(1)? == 0 || (0..4).try_fold(true, |ok, _| Some(ok & (bits.number()? < 8)))?;
    Some(baseline && kept <= 4 && points <= LARGEST.0 as u64 * LARGEST.1 as u64 && edges)
}

/// Bytes, and the next bit in them.
struct Bits<'a>(&'a [u8], usize);

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u64> {
        (0..n).try_fold(0, |v, _| { let b = self.0.get(self.1 / 8)? >> (7 - self.1 % 8) & 1; self.1 += 1; Some(v << 1 | b as u64) })
    }

    /// As many zeros as digits follow the first one.
    fn number(&mut self) -> Option<u64> {
        let mut digits = 0;
        while self.take(1)? == 0 { digits += 1; if digits > 16 { return None; } }
        Some((1 << digits) - 1 + self.take(digits)?)
    }
}
