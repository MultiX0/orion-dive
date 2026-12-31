//! Loudness of the usual sound output, and whatever player is running.

use std::{sync::mpsc, time::Duration};

use anyhow::{Context, Result, bail};
use windows::{
    Media::Control::{GlobalSystemMediaTransportControlsSession as Player, GlobalSystemMediaTransportControlsSessionManager as Players, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender},
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
};

use super::input::Hands;
use crate::{Media, Sound, keys::Key};

fn output() -> Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).context("the sound system does not answer")?;
        let device = match all.GetDefaultAudioEndpoint(eRender, eConsole) {
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => bail!("no sound output was found"),
            found => found.context("the sound system does not answer")?,
        };
        device.Activate(CLSCTX_ALL, None).context("the loudness could not be read")
    }
}

fn read(output: &IAudioEndpointVolume) -> Result<Sound> {
    let (level, muted) = unsafe { (output.GetMasterVolumeLevelScalar()?, output.GetMute()?) };
    Ok(Sound { percent: (level * 100.0).round().clamp(0.0, 100.0) as u8, muted: muted.as_bool() })
}

pub fn sound() -> Result<Sound> { read(&output()?) }

pub fn set_sound(percent: Option<u8>, muted: Option<bool>) -> Result<Sound> {
    let output = output()?;
    unsafe {
        if let Some(p) = percent { output.SetMasterVolumeLevelScalar(p.min(100) as f32 / 100.0, std::ptr::null()).context("the loudness could not be changed")?; }
        if let Some(m) = muted { output.SetMute(m, std::ptr::null()).context("the sound could not be muted")?; }
    }
    read(&output)
}

pub fn player(action: Media) -> Result<()> {
    let (tell, answer) = mpsc::channel();
    // A player that hangs must not hold up the caller.
    std::thread::Builder::new().name("player".into()).spawn(move || { let _ = tell.send(act(action)); })?;
    answer.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| bail!("the player did not answer"))
}

fn act(action: Media) -> Result<()> {
    // Windows before version 1809 has no list of players.
    let Ok(players) = Players::RequestAsync().and_then(|r| r.join()) else { return press(action) };
    let playing = |p: &Player| p.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing);
    let chosen = players.GetSessions().ok().and_then(|all| all.into_iter().find(playing)).or_else(|| players.GetCurrentSession().ok());
    let Some(player) = chosen else { bail!("nothing is playing") };
    let done = match action { Media::PlayPause => player.TryTogglePlayPauseAsync(), Media::Next => player.TrySkipNextAsync(), Media::Previous => player.TrySkipPreviousAsync() };
    // Some players listen only to the key.
    if done.and_then(|d| d.join()).unwrap_or(false) { Ok(()) } else { press(action) }
}

fn press(action: Media) -> Result<()> {
    Hands::default().chord(&[match action { Media::PlayPause => Key::PlayPause, Media::Next => Key::NextTrack, Media::Previous => Key::PreviousTrack }])
}
