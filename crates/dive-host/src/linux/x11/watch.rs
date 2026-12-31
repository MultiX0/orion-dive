//! Notices when somebody at the computer moves the mouse or presses a key.

use std::{collections::HashSet, time::{Duration, Instant}};

use anyhow::{Context, Result};
use x11rb::{
    connection::Connection,
    protocol::{Event, xinput::{self, ConnectionExt as _, XIEventMask}, xproto::ConnectionExt as _},
};

use crate::Touch;

const ESCAPE: u32 = 0xff1b;

pub fn start(f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> {
    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    x.xinput_xi_query_version(2, 2)?.reply().context("the X server has no XInput 2")?;
    let mask = xinput::EventMask { deviceid: 0, mask: vec![XIEventMask::RAW_MOTION | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_KEY_PRESS | XIEventMask::HIERARCHY] };
    x.xinput_xi_select_events(root, &[mask])?.check()?;
    let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
    let map = x.get_keyboard_mapping(first, last - first + 1)?.reply()?;
    let escape = map.keysyms.chunks(map.keysyms_per_keycode as usize).position(|r| r.first() == Some(&ESCAPE)).map(|i| first as u32 + i as u32);
    std::thread::Builder::new().name("hands".into()).spawn(move || {
        let mut ours = own_devices(&x);
        let mut last_escape: Option<Instant> = None;
        while let Ok(event) = x.wait_for_event() {
            let (device, key) = match &event {
                Event::XinputHierarchy(_) => { ours = own_devices(&x); continue; }
                Event::XinputRawMotion(e) => (e.sourceid, None),
                Event::XinputRawButtonPress(e) => (e.sourceid, None),
                Event::XinputRawKeyPress(e) => (e.sourceid, Some(e.detail)),
                _ => continue,
            };
            if ours.contains(&device) { continue; }
            if key.is_some() && key == escape {
                if last_escape.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(600)) { last_escape = None; f(Touch::EscapeTwice); continue; }
            }
            f(Touch::Hands);
        }
        f(Touch::Gone);
    })?;
    Ok(())
}

/// The devices behind the XTEST extension, which is how this program moves the pointer itself.
fn own_devices(x: &impl Connection) -> HashSet<u16> {
    let Some(all) = x.xinput_xi_query_device(0u16).ok().and_then(|c| c.reply().ok()) else { return HashSet::new() };
    all.infos.iter().filter(|d| String::from_utf8_lossy(&d.name).contains("XTEST")).map(|d| d.deviceid).collect()
}
