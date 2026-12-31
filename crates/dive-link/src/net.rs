//! The endpoint underneath: how others find this device and when a line counts as dead.

use std::{
    fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr,
    endpoint::{PortmapperConfig, QuicTransportConfig, VarInt, presets},
};

/// How often a quiet line is asked for a sign of life.
const PULSE: Duration = Duration::from_secs(1);
/// A direct way that is silent for this long is given up, and the relay takes over.
const WAY_SILENT: Duration = Duration::from_millis(3000);
/// Silence on every way for this long ends the connection. The transport waits longer when answers have been slow lately, so sessions look for
/// themselves (`session::SILENT`), and this is for the time before one begins.
const LINE_SILENT: Duration = Duration::from_millis(4500);
/// Bytes on their way that the other side has not confirmed yet. Allows 80 Mbit/s at a round trip of 100 ms.
const ON_THE_WAY: u64 = 1 << 20;
/// Bytes that have arrived and that nobody has read yet. Keeps strangers from filling the memory.
const UNREAD: u32 = 4 << 20;
/// Pieces of pictures that may be on their way or unread at the same time.
const PIECES: u32 = 64;
/// Room for some 15 waiting `Quick` messages. When it is full, the oldest go first.
const QUICK_ROOM: usize = 1024;

/// An address on this computer for endpoints that work without the internet.
pub const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

pub struct Net {
    pub endpoint: Endpoint,
    pub local: Option<IpAddr>,
}

impl Net {
    /// With `local` the endpoint listens only there and uses neither relays nor address lookup. With `relay` it does not look for the nearest one,
    /// which can take three seconds.
    pub async fn open(key: SecretKey, alpn: &[u8], local: Option<IpAddr>, relay: Option<RelayUrl>) -> Result<Self> {
        let builder = match local {
            Some(ip) => Endpoint::builder(presets::Empty).relay_mode(RelayMode::Disabled).portmapper_config(PortmapperConfig::Disabled).clear_ip_transports().bind_addr(SocketAddr::new(ip, 0))?,
            None => Endpoint::builder(presets::N0),
        };
        let builder = match relay { Some(relay) => builder.relay_mode(RelayMode::custom([relay])), None => builder };
        // To see how things behave without a direct way.
        let builder = if local.is_none() && std::env::var_os("ORION_DIVE_RELAY_ONLY").is_some() { builder.clear_ip_transports() } else { builder };
        let crypto = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let endpoint = builder.crypto_provider(crypto).secret_key(key).alpns(vec![alpn.to_vec()]).transport_config(line()?).bind().await?;
        let net = Self { endpoint, local };
        if local.is_some() {
            let place = *net.endpoint.bound_sockets().first().context("no local address")?;
            leave(net.endpoint.id(), place)?;
        }
        Ok(net)
    }

    /// On the internet the key is enough to find a device.
    pub fn address(&self, id: EndpointId) -> EndpointAddr {
        let place = self.local.and_then(|_| find(id));
        EndpointAddr::from_parts(id, place.map(TransportAddr::Ip))
    }

    /// The relay through which others reach this device.
    pub fn relay(&self) -> Option<RelayUrl> { self.endpoint.addr().relay_urls().next().cloned() }

    /// Returns when others can find this device. `false` when that takes too long.
    pub async fn reachable(&self, patience: Duration) -> bool {
        self.local.is_some() || tokio::time::timeout(patience, self.endpoint.online()).await.is_ok()
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        if self.local.is_some() { forget(self.endpoint.id()); }
    }
}

fn line() -> Result<QuicTransportConfig> {
    Ok(QuicTransportConfig::builder()
        .keep_alive_interval(PULSE)
        .default_path_keep_alive_interval(PULSE)
        .default_path_max_idle_timeout(WAY_SILENT)
        .max_idle_timeout(Some(LINE_SILENT.try_into()?))
        .send_window(ON_THE_WAY)
        .receive_window(VarInt::from_u32(UNREAD))
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .max_concurrent_uni_streams(VarInt::from_u32(PIECES))
        .datagram_send_buffer_size(QUICK_ROOM)
        .datagram_receive_buffer_size(Some(4 * QUICK_ROOM))
        .build())
}

/// Endpoints that work without the internet find each other, also from process to process, through a small file with their address.
fn note(id: EndpointId) -> PathBuf { std::env::temp_dir().join("orion-dive-local").join(id.to_string()) }

pub fn leave(id: EndpointId, place: SocketAddr) -> io::Result<()> {
    let note = note(id);
    if let Some(folder) = note.parent() { fs::create_dir_all(folder)?; }
    fs::write(note, place.to_string())
}

pub fn find(id: EndpointId) -> Option<SocketAddr> { fs::read_to_string(note(id)).ok()?.parse().ok() }

pub fn forget(id: EndpointId) { let _ = fs::remove_file(note(id)); }
