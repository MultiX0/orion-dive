//! OpenH264, driven picture by picture. The rate control of the library spreads its bits over a steady film. A desktop stands
//! still and then changes at once, so the quantiser is chosen here, one for the whole picture.

use std::{ffi::c_int, ptr::null_mut, slice::from_raw_parts};

use anyhow::{Context, Result, ensure};
use openh264_sys2::*;

/// What the encoder takes, never less than this on a side.
pub const SMALLEST: u32 = 16;
/// The longer and the shorter side that it takes at most.
pub const LARGEST: (u32, u32) = (3840, 2160);

/// Brightness, and the two colour differences at half the size. Rows without padding, even sizes.
#[derive(Default)]
pub struct Planes { pub w: usize, pub h: usize, pub y: Vec<u8>, pub u: Vec<u8>, pub v: Vec<u8> }

impl Planes {
    pub fn new(w: usize, h: usize) -> Self { Self { w, h, y: vec![0; w * h], u: vec![128; w * h / 4], v: vec![128; w * h / 4] } }
}

pub struct H264 { raw: *mut ISVCEncoder, set: Option<Box<SEncParamExt>>, out: Box<SFrameBSInfo> }

// The object belongs to one owner, keeps nothing in thread storage and starts no threads with one slice per picture.
unsafe impl Send for H264 {}

macro_rules! call {
    ($self:ident.$name:ident $(, $arg:expr)*) => {
        // SAFETY: `raw` is a live encoder and every pointer that is passed outlives the call.
        match unsafe { (**$self.raw).$name.context("the encoder lacks a function")?($self.raw $(, $arg)*) } {
            0 => anyhow::Ok(()),
            e => Err(anyhow::anyhow!("the encoder failed in {}: {e}", stringify!($name))),
        }
    };
}

impl H264 {
    pub fn new() -> Result<Self> {
        let mut raw = null_mut();
        // SAFETY: writes a new object into `raw`.
        let e = unsafe { source::APILoader::WelsCreateSVCEncoder(&mut raw) };
        ensure!(e == 0 && !raw.is_null(), "the encoder could not be created: {e}");
        let this = Self { raw, set: None, out: Box::default() };
        // The library writes its remarks to the terminal otherwise.
        let mut quiet: c_int = WELS_LOG_QUIET;
        call!(this.SetOption, ENCODER_OPTION_TRACE_LEVEL, (&raw mut quiet).cast())?;
        Ok(this)
    }

    /// Returns whether the picture can be read without earlier ones, and its bytes. A new size starts with such a picture.
    pub fn encode(&mut self, p: &mut Planes, quantiser: u8, full: bool) -> Result<(bool, Vec<u8>)> {
        self.prepare(p.w as c_int, p.h as c_int, quantiser as c_int)?;
        if full { call!(self.ForceIntraFrame, true)?; }
        let (w, half) = (p.w as c_int, p.w as c_int / 2);
        let picture = SSourcePicture {
            iColorFormat: videoFormatI420, iStride: [w, half, half, 0], pData: [p.y.as_mut_ptr(), p.u.as_mut_ptr(), p.v.as_mut_ptr(), null_mut()],
            iPicWidth: w, iPicHeight: p.h as c_int, ..Default::default()
        };
        call!(self.EncodeFrame, &picture, &mut *self.out)?;
        let mut data = Vec::with_capacity(self.out.iFrameSizeInBytes.max(0) as usize);
        for layer in &self.out.sLayerInfo[..self.out.iLayerNum.clamp(0, 128) as usize] {
            // SAFETY: the library describes its own buffers, which stay as they are until the next picture.
            let sizes = unsafe { from_raw_parts(layer.pNalLengthInByte, layer.iNalCount as usize) };
            data.extend_from_slice(unsafe { from_raw_parts(layer.pBsBuf, sizes.iter().sum::<c_int>() as usize) });
        }
        ensure!(!data.is_empty(), "the encoder returned an empty picture");
        Ok((self.out.eFrameType == videoFrameTypeIDR, data))
    }

    fn prepare(&mut self, w: c_int, h: c_int, quantiser: c_int) -> Result<()> {
        if let Some(set) = &mut self.set {
            let layer = &mut set.sSpatialLayers[0];
            if (layer.iVideoWidth, layer.iVideoHeight, layer.iDLayerQp) == (w, h, quantiser) { return Ok(()); }
            // Without a new size this takes over the quantiser and nothing else.
            (layer.iVideoWidth, layer.iVideoHeight, layer.iDLayerQp) = (w, h, quantiser);
            (set.iPicWidth, set.iPicHeight) = (w, h);
            return call!(self.SetOption, ENCODER_OPTION_SVC_ENCODE_PARAM_EXT, (&raw mut **set).cast());
        }
        let mut set: Box<SEncParamExt> = Box::default();
        call!(self.GetDefaultParams, &mut *set)?;
        set.iUsageType = SCREEN_CONTENT_REAL_TIME;
        (set.iPicWidth, set.iPicHeight) = (w, h);
        set.iRCMode = RC_OFF_MODE;
        set.bEnableFrameSkip = false;
        set.fMaxFrameRate = 60.0;
        set.iTargetBitrate = 10_000_000;
        set.uiIntraPeriod = 0;
        set.iMultipleThreadIdc = 1;
        // Both are for films. The library would switch them off itself and then take every change for a new setup.
        set.bEnableAdaptiveQuant = false;
        set.bEnableBackgroundDetection = false;
        // The filter against visible blocks smears letters in full pictures. Moved down like this it does nothing up to the quantiser 27,
        // and still smooths a coarse film.
        (set.iLoopFilterAlphaC0Offset, set.iLoopFilterBetaOffset) = (-6, -6);
        let layer = &mut set.sSpatialLayers[0];
        (layer.iVideoWidth, layer.iVideoHeight, layer.iDLayerQp) = (w, h, quantiser);
        layer.fFrameRate = 60.0;
        layer.iSpatialBitrate = 10_000_000;
        layer.uiProfileIdc = PRO_BASELINE;
        layer.sSliceArgument.uiSliceMode = SM_SINGLE_SLICE;
        layer.sSliceArgument.uiSliceNum = 1;
        // Says in the stream what `canvas` and `Decoder` do: BT.709 over the full range, with the transfer curve of sRGB.
        layer.bVideoSignalTypePresent = true;
        layer.bFullRange = true;
        layer.bColorDescriptionPresent = true;
        (layer.uiColorPrimaries, layer.uiTransferCharacteristics, layer.uiColorMatrix) = (1, 13, 1);
        call!(self.InitializeExt, &*set)?;
        self.set = Some(set);
        Ok(())
    }
}

impl Drop for H264 {
    fn drop(&mut self) {
        // SAFETY: the object is not used after this.
        unsafe {
            if let Some(end) = (**self.raw).Uninitialize { end(self.raw); }
            source::APILoader::WelsDestroySVCEncoder(self.raw);
        }
    }
}
