//! A line that can be slow, long, cut or moved. The controllers sit on IPv4 and the host on IPv6, so nobody finds a way around it.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::{net::UdpSocket, sync::mpsc, task::{JoinHandle, JoinSet}, time::{Instant, sleep_until}};

use crate::{Link, net};

#[derive(Clone, Copy)]
pub struct Rules {
    pub open: bool,
    /// What the host says does not arrive.
    pub mute: bool,
    /// In each direction.
    pub delay: Duration,
    /// Bytes per second in each direction, 0 for no limit.
    pub rate: usize,
    /// Bytes that wait in front of a slow line before the next ones are lost.
    pub room: usize,
    /// One in so many is lost on the way, 0 for none.
    pub lost: u32,
}

impl Default for Rules {
    fn default() -> Self { Self { open: true, mute: false, delay: Duration::ZERO, rate: 0, room: 64 << 10, lost: 0 } }
}

pub struct Line { ends: Arc<Ends>, task: JoinHandle<()> }

struct Ends {
    front: UdpSocket,
    host: SocketAddr,
    /// What each controller looks like from the host.
    backs: Mutex<HashMap<SocketAddr, Arc<UdpSocket>>>,
    rules: Mutex<Rules>,
}

impl Line {
    /// From now on the host is reached only through this line.
    pub async fn before(host: &Link, rules: Rules) -> Self {
        let id = host.inner.net.endpoint.id();
        let ends = Arc::new(Ends { front: UdpSocket::bind("127.0.0.1:0").await.unwrap(), host: net::find(id).unwrap(), backs: Mutex::default(), rules: Mutex::new(rules) });
        net::leave(id, ends.front.local_addr().unwrap()).unwrap();
        Self { task: tokio::spawn(ends.clone().up()), ends }
    }

    pub fn set(&self, change: impl FnOnce(&mut Rules)) { change(&mut self.ends.rules.lock().unwrap()); }

    /// What the host sees when a phone goes from one network to another: the same device from a new address.
    pub fn move_controllers(&self) { self.ends.backs.lock().unwrap().clear(); }
}

impl Drop for Line {
    fn drop(&mut self) { self.task.abort(); }
}

impl Ends {
    async fn up(self: Arc<Self>) {
        let (mut tasks, mut data) = (JoinSet::new(), vec![0; 1 << 16]);
        let mut lane = Lane::new(&mut tasks);
        loop {
            let Ok((size, from)) = self.front.recv_from(&mut data).await else { continue };
            let known = self.backs.lock().unwrap().get(&from).cloned();
            let back = match known {
                Some(back) => back,
                None => {
                    let back = Arc::new(UdpSocket::bind("[::1]:0").await.unwrap());
                    self.backs.lock().unwrap().insert(from, back.clone());
                    tasks.spawn(self.clone().down(back.clone(), from));
                    back
                }
            };
            let (rules, host) = (*self.rules.lock().unwrap(), self.host);
            lane.carry(rules, data[..size].to_vec(), move |data| { let _ = back.try_send_to(&data, host); });
        }
    }

    async fn down(self: Arc<Self>, back: Arc<UdpSocket>, controller: SocketAddr) {
        let (mut tasks, mut data) = (JoinSet::new(), vec![0; 1 << 16]);
        let mut lane = Lane::new(&mut tasks);
        loop {
            let Ok(size) = back.recv(&mut data).await else { continue };
            let (rules, ends) = (*self.rules.lock().unwrap(), self.clone());
            if rules.mute { continue; }
            lane.carry(rules, data[..size].to_vec(), move |data| { let _ = ends.front.try_send_to(&data, controller); });
        }
    }
}

type Delivery = Box<dyn FnOnce() + Send>;

/// One direction of the line.
struct Lane { free: Instant, queue: mpsc::UnboundedSender<(Instant, Delivery)>, dice: u32 }

impl Lane {
    fn new(tasks: &mut JoinSet<()>) -> Self {
        let (queue, mut due) = mpsc::unbounded_channel::<(Instant, Delivery)>();
        tasks.spawn(async move { while let Some((at, deliver)) = due.recv().await { sleep_until(at).await; deliver(); } });
        Self { free: Instant::now(), queue, dice: 1 }
    }

    fn carry(&mut self, rules: Rules, data: Vec<u8>, deliver: impl FnOnce(Vec<u8>) + Send + 'static) {
        let now = Instant::now();
        self.free = self.free.max(now);
        if !rules.open { return; }
        if rules.rate > 0 {
            if (self.free - now).as_secs_f64() * rules.rate as f64 > rules.room as f64 { return; }
            self.free += Duration::from_secs_f64(data.len() as f64 / rules.rate as f64);
        }
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        if rules.lost > 0 && (self.dice >> 8).is_multiple_of(rules.lost) { return; }
        let _ = self.queue.send((self.free + rules.delay, Box::new(move || deliver(data))));
    }
}
