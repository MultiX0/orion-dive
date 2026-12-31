//! How long each step of a picture takes on this computer: cargo run --release -p dive-video --example measure

use std::time::{Duration, Instant};

use anyhow::Result;
use dive_video::{Decoder, Encoder, Picture, View};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::{Image, ImageRef}};
use yuv::{BufferStoreMut, YuvConversionMode, YuvPlanarImage, YuvPlanarImageMut, bgra_to_yuv420, yuv420_to_rgba};

// The steps are not public, so they are built in here once more.
#[path = "../src/canvas.rs"] #[allow(dead_code)] mod canvas;
#[path = "../src/h264.rs"] #[allow(dead_code)] mod h264;
#[path = "../tests/common/mod.rs"] mod common;

fn main() -> Result<()> {
    for screen in [(1280, 800), (1920, 1080)] {
        for view in [(800, 450), (1280, 720), screen] { measure(screen, View { w: view.0, h: view.1, fps: 30 })?; }
    }
    Ok(())
}

/// The processor time of this thread where the system tells it, because other programs do not count in it.
#[cfg(target_os = "linux")]
fn clock() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: writes into `t`.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t); }
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[cfg(not(target_os = "linux"))]
fn clock() -> Duration {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    START.elapsed()
}

struct Times(&'static str, Vec<Duration>);

impl Times {
    fn new(name: &'static str) -> Self { Self(name, Vec::new()) }
    fn take<T>(&mut self, f: impl FnOnce() -> Result<T>) -> Result<T> { let start = clock(); let r = f()?; self.1.push(clock() - start); Ok(r) }
}

impl Drop for Times {
    fn drop(&mut self) {
        self.1.sort();
        println!("  {:<50}{:7.2}{:7.2}", self.0, self.1[0].as_secs_f64() * 1e3, self.1[self.1.len() / 2].as_secs_f64() * 1e3);
    }
}

fn measure(screen: (u32, u32), view: View) -> Result<()> {
    let (w, h) = canvas::fit(screen, (view.w, view.h));
    println!("{} x {} seen as {w} x {h}, in milliseconds: the fastest and the middle one", screen.0, screen.1);
    let mut frame = common::desk(screen.0, screen.1, 4);
    let (mut dice, mut now) = (common::Dice(9), Instant::now());

    let (mut scaled, mut scaler) = (vec![0; w * h * 4], Resizer::new());
    let how = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3)).use_alpha(false);
    let mut t = Times::new("scale a whole picture");
    for _ in 0..60 {
        t.take(|| {
            let from = ImageRef::new(frame.w, frame.h, &frame.data, PixelType::U8x4)?;
            Ok(scaler.resize(&from, &mut Image::from_slice_u8(w as u32, h as u32, &mut scaled, PixelType::U8x4)?, &how)?)
        })?;
    }
    drop(t);

    let (mut p, half) = (h264::Planes::new(w, h), w as u32 / 2);
    let (mut there, mut back) = (Times::new("its colours for the codec"), Times::new("its colours back"));
    for _ in 0..200 {
        there.take(|| {
            let mut to = YuvPlanarImageMut {
                y_plane: BufferStoreMut::Borrowed(&mut p.y), y_stride: w as u32, u_plane: BufferStoreMut::Borrowed(&mut p.u), u_stride: half,
                v_plane: BufferStoreMut::Borrowed(&mut p.v), v_stride: half, width: w as u32, height: h as u32,
            };
            Ok(bgra_to_yuv420(&mut to, &scaled, w as u32 * 4, canvas::RANGE, canvas::MATRIX, YuvConversionMode::Balanced)?)
        })?;
        back.take(|| {
            let from = YuvPlanarImage { y_plane: &p.y, y_stride: w as u32, u_plane: &p.u, u_stride: half, v_plane: &p.v, v_stride: half, width: w as u32, height: h as u32 };
            Ok(yuv420_to_rgba(&from, &mut scaled, w as u32 * 4, canvas::RANGE, canvas::MATRIX)?)
        })?;
    }
    drop((there, back));

    let mut c = canvas::Canvas::default();
    c.look(&frame, view, now)?;
    let mut t = Times::new("compare a screen that did not change");
    for _ in 0..200 { t.take(|| c.look(&frame, view, now))?; }
    drop(t);

    let names = [
        ["a letter: compare, scale, colours", "a letter: encode", "a letter: decode, with the colours back"],
        ["everything new: compare, scale, colours", "everything new: encode", "everything new: decode, with the colours back"],
    ];
    for (full, names) in [false, true].into_iter().zip(names) {
        let (mut c, mut codec, mut decoder, mut picture) = (canvas::Canvas::default(), h264::H264::new()?, Decoder::new()?, Picture::default());
        c.look(&frame, view, now)?;
        decoder.decode(&codec.encode(&mut c.planes, 20, true)?.1, &mut picture)?;
        let [mut look, mut encode, mut decode] = names.map(Times::new);
        let (rounds, mut bytes) = (if full { 30 } else { 200 }, 0);
        for i in 0..rounds {
            if full { frame = common::desk(screen.0, screen.1, 20 + i); } else { common::write(&mut frame, 80 + i % 60 * 8, screen.1 / 4, 16, 16, [0; 3], &mut dice); }
            now += Duration::from_millis(100);
            look.take(|| c.look(&frame, view, now))?;
            let data = encode.take(|| codec.encode(&mut c.planes, 20, full))?.1;
            decode.take(|| decoder.decode(&data, &mut picture))?;
            bytes += data.len();
        }
        println!("  {} bytes for a picture", bytes / rounds as usize);
    }

    let (mut encoder, mut dice) = (Encoder::new()?, common::Dice(5));
    encoder.encode(&frame, view, 60_000_000, true)?;
    let mut t = Times::new("a letter: all that the host does after capturing");
    for i in 0..200 {
        common::write(&mut frame, 80 + i % 60 * 8, screen.1 / 4, 16, 16, [0; 3], &mut dice);
        t.take(|| encoder.encode(&frame, view, 60_000_000, false))?;
    }
    Ok(())
}
