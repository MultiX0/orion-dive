//! Loudness through PipeWire or PulseAudio, and whatever player is running through MPRIS.

use std::process::Command;

use anyhow::{Context, Result, bail};
use zbus::Connection;

use crate::{Media, Sound};

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).env("LC_ALL", "C").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn sound() -> Result<Sound> {
    if let Some(t) = output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) && let Some(s) = parse_wpctl(&t) { return Ok(s); }
    let level = output("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]).context("no sound output was found")?;
    let muted = output("pactl", &["get-sink-mute", "@DEFAULT_SINK@"]).is_some_and(|t| t.contains("yes"));
    let percent = level.split('%').next().and_then(|t| t.rsplit(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<u32>().ok()).context("the loudness could not be read")?;
    Ok(Sound { percent: percent.min(100) as u8, muted })
}

fn parse_wpctl(text: &str) -> Option<Sound> {
    let level: f64 = text.trim().strip_prefix("Volume:")?.split_whitespace().next()?.parse().ok()?;
    Some(Sound { percent: (level * 100.0).round().clamp(0.0, 100.0) as u8, muted: text.contains("[MUTED]") })
}

pub fn set_sound(percent: Option<u8>, muted: Option<bool>) -> Result<Sound> {
    if let Some(p) = percent {
        let p = format!("{}%", p.min(100));
        if output("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &p]).or_else(|| output("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &p])).is_none() { bail!("no sound output was found"); }
    }
    if let Some(m) = muted {
        let m = if m { "1" } else { "0" };
        if output("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", m]).or_else(|| output("pactl", &["set-sink-mute", "@DEFAULT_SINK@", m])).is_none() { bail!("no sound output was found"); }
    }
    sound()
}

pub fn player(action: Media) -> Result<()> {
    let method = match action { Media::PlayPause => "PlayPause", Media::Next => "Next", Media::Previous => "Previous" };
    // Callers may be inside a runtime already, so this one gets a thread of its own.
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
            let bus = Connection::session().await?;
            let reply = bus.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &()).await?;
            let names: Vec<String> = reply.body().deserialize()?;
            let mut players: Vec<String> = names.into_iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2.")).collect();
            if players.is_empty() { bail!("nothing is playing"); }
            for (i, p) in players.iter().enumerate() {
                if status(&bus, p).await.as_deref() == Some("Playing") { players.swap(0, i); break; }
            }
            bus.call_method(Some(players[0].as_str()), "/org/mpris/MediaPlayer2", Some("org.mpris.MediaPlayer2.Player"), method, &()).await?;
            Ok(())
        })
    }).join().unwrap_or_else(|_| bail!("the player did not answer"))
}

async fn status(bus: &Connection, player: &str) -> Option<String> {
    let reply = bus.call_method(Some(player), "/org/mpris/MediaPlayer2", Some("org.freedesktop.DBus.Properties"), "Get", &("org.mpris.MediaPlayer2.Player", "PlaybackStatus")).await.ok()?;
    String::try_from(reply.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wpctl_text() {
        assert_eq!(parse_wpctl("Volume: 0.40\n"), Some(Sound { percent: 40, muted: false }));
        assert_eq!(parse_wpctl("Volume: 1.25 [MUTED]\n"), Some(Sound { percent: 100, muted: true }));
        assert_eq!(parse_wpctl("nothing"), None);
    }
}
