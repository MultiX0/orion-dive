//! The live picture: compressing on the host, unpacking on the controller, and the pace between them.

mod canvas;
mod decode;
mod encode;
mod h264;
mod pace;
mod watch;

#[cfg(test)]
extern crate self as dive_video;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

pub use decode::Decoder;
pub use encode::Encoder;
pub use watch::watch_screen;

use dive_host::Closed;
use tokio::sync::{mpsc, watch as value};

/// What the controller wants to see. The picture is scaled to fit, never enlarged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View { pub w: u32, pub h: u32, pub fps: u8 }

/// One compressed picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoded { pub key: bool, pub w: u16, pub h: u16, pub data: Vec<u8> }

/// RGBA, rows without padding.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture { pub w: u32, pub h: u32, pub rgba: Vec<u8> }

/// A picture on its way to the controller.
#[derive(Clone, Debug, PartialEq)]
pub struct Live { pub n: u32, pub encoded: Encoded }

/// Why there are no pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blind { Closed(Closed), Broken }

/// Where the loop puts what it sees. Only pictures wait for each other, of the rest the newest counts.
pub struct Out { pictures: mpsc::Sender<Live>, pointer: value::Sender<(f32, f32)>, blind: value::Sender<Option<(u32, Blind)>>, last: u32 }

/// What the host sends while somebody watches.
pub struct Sight {
    pub pictures: mpsc::Receiver<Live>,
    /// The real pointer, from 0 to 1.
    pub pointer: value::Receiver<(f32, f32)>,
    /// Why nothing has come after the picture with this number. The next one ends it.
    pub blind: value::Receiver<Option<(u32, Blind)>>,
}

/// Room for so many pictures that wait. `last` is the number of the last one of an earlier loop, or 0.
pub fn channel(room: usize, last: u32) -> (Out, Sight) {
    let ((pictures, p), (pointer, m), (blind, b)) = (mpsc::channel(room), value::channel((0.5, 0.5)), value::channel(None));
    (Out { pictures, pointer, blind, last }, Sight { pictures: p, pointer: m, blind: b })
}
