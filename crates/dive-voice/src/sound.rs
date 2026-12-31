//! Microphones and speakers behind a small trait. The devices of this computer are one implementation, memory for tests is
//! another, and a phone can bring one that uses its own echo canceller.

use std::{any::Any, sync::{Arc, Mutex, atomic::{AtomicU32, Ordering}}, time::Duration};

use cpal::{BufferSize, Data, ErrorKind, FromSample, Sample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize, SupportedStreamConfig, traits::{DeviceTrait, HostTrait, StreamTrait}};

use crate::{Trouble, net::Fault};

/// Takes mono sound from the microphone. Called by the device's own thread, so it never waits for anything.
pub type Take = Box<dyn FnMut(&[f32]) + Send>;
/// Fills in the mono sound that is played next. The second value is the time until it is heard.
pub type Fill = Box<dyn FnMut(&mut [f32], Duration) + Send>;
/// Told when an open device is gone.
pub type Lost = Box<dyn FnMut(Fault) + Send>;

/// An open device. Dropping `keep` closes it.
pub struct Open {
    pub rate: u32,
    pub keep: Box<dyn Any>,
}

/// Belongs to one thread of its own, so its calls may take a while.
pub trait Devices: Send + 'static {
    /// An empty name means the system's own choice, which also replaces a device that is not there.
    fn microphone(&mut self, name: &str, take: Take, lost: Lost) -> Result<Open, Fault>;
    fn speaker(&mut self, name: &str, fill: Fill, lost: Lost) -> Result<Open, Fault>;
}

/// ALSA on Linux, WASAPI on Windows.
#[derive(Default)]
pub struct System {
    /// How often the speaker ran out of sound since it was opened, and the length of its pieces.
    strain: Arc<AtomicU32>,
    patience: u32,
}

/// More gaps than this, and the speaker is opened again with longer pieces.
const GAPS: u32 = 4;

/// Names of the microphones and the speakers, for the settings. Can take a moment.
pub fn names() -> (Vec<String>, Vec<String>) {
    fn list(found: Result<impl Iterator<Item = cpal::Device>, cpal::Error>) -> Vec<String> {
        let mut names: Vec<String> = found.into_iter().flatten().filter_map(|d| name(&d)).collect();
        names.sort();
        names.dedup();
        names
    }
    let host = cpal::default_host();
    (list(host.input_devices()), list(host.output_devices()))
}

fn name(device: &cpal::Device) -> Option<String> { device.description().ok().map(|d| d.name().to_owned()) }

impl Devices for System {
    fn microphone(&mut self, wanted: &str, take: Take, lost: Lost) -> Result<Open, Fault> {
        let host = cpal::default_host();
        let named = if wanted.is_empty() { None } else { host.input_devices()?.find(|d| name(d).as_deref() == Some(wanted)) };
        let device = named.or_else(|| host.default_input_device()).ok_or_else(|| Fault::new(Trouble::NoDevice, "no microphone was found"))?;
        let found = device.default_input_config()?;
        let (format, channels) = (found.sample_format(), found.channels().max(1) as usize);
        // The stream may have to be built twice. Nobody else ever locks these.
        let (take, lost) = (Arc::new(Mutex::new(take)), Arc::new(Mutex::new(lost)));
        let stream = build(&found, 10, |config| {
            let (take, lost, mut mono) = (take.clone(), lost.clone(), Vec::with_capacity(1 << 14));
            device.build_input_stream_raw(config, format, move |data, _| {
                mono.clear();
                read(data, channels, &mut mono);
                if let Ok(mut take) = take.lock() { take(&mono); }
            }, move |e| if !harmless(&e) && let Ok(mut lost) = lost.lock() { lost(e.into()); }, None)
        })?;
        stream.play()?;
        Ok(Open { rate: found.sample_rate(), keep: Box::new(stream) })
    }

    fn speaker(&mut self, wanted: &str, fill: Fill, lost: Lost) -> Result<Open, Fault> {
        let host = cpal::default_host();
        let named = if wanted.is_empty() { None } else { host.output_devices()?.find(|d| name(d).as_deref() == Some(wanted)) };
        let device = named.or_else(|| host.default_output_device()).ok_or_else(|| Fault::new(Trouble::NoDevice, "no speaker was found"))?;
        let found = device.default_output_config()?;
        let (format, channels) = (found.sample_format(), found.channels().max(1) as usize);
        if self.strain.swap(0, Ordering::Relaxed) > GAPS { self.patience = (self.patience + 1).min(2); }
        let (fill, lost) = (Arc::new(Mutex::new(fill)), Arc::new(Mutex::new(lost)));
        let stream = build(&found, 10 << self.patience, |config| {
            let (fill, lost, strain, mut mono) = (fill.clone(), lost.clone(), self.strain.clone(), Vec::with_capacity(1 << 14));
            device.build_output_stream_raw(config, format, move |data, info| {
                let time = info.timestamp();
                mono.clear();
                mono.resize(data.len() / channels, 0.0);
                if let Ok(mut fill) = fill.lock() { fill(&mut mono, time.playback.checked_duration_since(time.callback).unwrap_or_default()); }
                write(data, channels, &mono);
            }, move |e| {
                let gone = if e.kind() == ErrorKind::Xrun { strain.fetch_add(1, Ordering::Relaxed) == GAPS } else { !harmless(&e) };
                if gone && let Ok(mut lost) = lost.lock() { lost(e.into()); }
            }, None)
        })?;
        stream.play()?;
        Ok(Open { rate: found.sample_rate(), keep: Box::new(stream) })
    }
}

/// Asks for pieces of a few milliseconds. A device that refuses gets its own choice.
fn build<S>(found: &SupportedStreamConfig, ms: u32, open: impl Fn(StreamConfig) -> Result<S, cpal::Error>) -> Result<S, cpal::Error> {
    let mut config = found.config();
    if let SupportedBufferSize::Range { min, max } = found.buffer_size() && min <= max {
        config.buffer_size = BufferSize::Fixed((config.sample_rate * ms / 1000).clamp(*min, *max));
        if let Ok(stream) = open(config) { return Ok(stream); }
    }
    config.buffer_size = BufferSize::Default;
    open(config)
}

/// The stream goes on after these.
fn harmless(e: &cpal::Error) -> bool { matches!(e.kind(), ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied) }

impl From<cpal::Error> for Fault {
    fn from(e: cpal::Error) -> Self {
        let what = match e.kind() {
            ErrorKind::PermissionDenied => Trouble::NoPermission,
            ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable | ErrorKind::StreamInvalidated => Trouble::NoDevice,
            ErrorKind::DeviceBusy => Trouble::Busy,
            _ => Trouble::Other,
        };
        Fault::new(what, e.to_string())
    }
}

macro_rules! by_format {
    ($format:expr, $call:ident($($arg:expr),*)) => {
        match $format {
            SampleFormat::F32 => $call::<f32>($($arg),*), SampleFormat::I16 => $call::<i16>($($arg),*), SampleFormat::I32 => $call::<i32>($($arg),*),
            SampleFormat::I24 => $call::<cpal::I24>($($arg),*), SampleFormat::U8 => $call::<u8>($($arg),*), SampleFormat::U16 => $call::<u16>($($arg),*),
            SampleFormat::F64 => $call::<f64>($($arg),*), SampleFormat::I8 => $call::<i8>($($arg),*), SampleFormat::U32 => $call::<u32>($($arg),*),
            _ => {}
        }
    };
}

fn read(data: &Data, channels: usize, mono: &mut Vec<f32>) {
    fn mix<T: SizedSample>(data: &Data, channels: usize, mono: &mut Vec<f32>) where f32: FromSample<T> {
        let frames = data.as_slice::<T>().unwrap_or_default().chunks_exact(channels);
        mono.extend(frames.map(|f| f.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32));
    }
    by_format!(data.sample_format(), mix(data, channels, mono));
}

/// The voice goes to the two front speakers.
fn write(data: &mut Data, channels: usize, mono: &[f32]) {
    fn spread<T: SizedSample + FromSample<f32>>(data: &mut Data, channels: usize, mono: &[f32]) {
        for (frame, v) in data.as_slice_mut::<T>().unwrap_or_default().chunks_exact_mut(channels).zip(mono) {
            for (i, s) in frame.iter_mut().enumerate() { *s = if i < 2 { T::from_sample(v.clamp(-1.0, 1.0)) } else { T::EQUILIBRIUM }; }
        }
    }
    by_format!(data.sample_format(), spread(data, channels, mono));
}
