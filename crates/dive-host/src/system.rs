//! Facts the system can give without looking at the screen.

use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};
#[cfg(not(windows))]
use sysinfo::Components;
use sysinfo::{Disks, ProcessesToUpdate, System};

/// A figure that the controller shows large.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Figure { pub label: &'static str, pub number: f64, pub unit: &'static str, pub part: Option<f32> }

pub const TOPICS: [&str; 6] = ["temperature", "storage", "memory", "processor", "programs", "uptime"];

/// Windows counts 1024 by 1024 by 1024 bytes as a gigabyte, and people compare our figures with the ones in its own windows.
const GB: f64 = if cfg!(windows) { 1_073_741_824.0 } else { 1e9 };
fn round(v: f64, digits: i32) -> f64 { let k = 10f64.powi(digits); (v * k).round() / k }

pub fn read(topics: &[String]) -> (Value, Vec<Figure>) {
    let mut out = serde_json::Map::new();
    let mut figures = Vec::new();
    let mut sys = System::new();
    for topic in topics {
        let value = match topic.as_str() {
            #[cfg(windows)]
            "temperature" => temperature(&mut figures),
            #[cfg(not(windows))]
            "temperature" => {
                let parts = Components::new_with_refreshed_list();
                let all: Vec<(String, f32)> = parts.iter()
                    .filter_map(|c| c.temperature().filter(|t| *t > 0.0 && *t < 130.0).map(|t| (c.label().to_string(), t))).collect();
                let cpu = all.iter().filter(|(n, _)| {
                    let n = n.to_lowercase();
                    ["package", "tctl", "cpu", "core", "soc"].iter().any(|k| n.contains(k))
                }).chain(all.iter()).map(|(_, t)| *t).next();
                if let Some(t) = cpu {
                    figures.push(Figure { label: "temperature", number: round(t as f64, 1), unit: "°C", part: Some(t / 100.0) });
                }
                match cpu {
                    Some(t) => json!({ "processor_celsius": round(t as f64, 1), "sensors": all.iter().take(8).map(|(n, t)| json!({"name": n, "celsius": round(*t as f64, 1)})).collect::<Vec<_>>() }),
                    None => json!("no sensor can be read on this computer"),
                }
            }
            "storage" => {
                let disks = Disks::new_with_refreshed_list();
                let mut seen = Vec::new();
                let list: Vec<Value> = disks.iter().filter(|d| d.total_space() > 1_000_000_000).filter_map(|d| {
                    // On Linux one volume can be mounted in several places. On Windows two volumes may well have the same name.
                    let id = if cfg!(windows) { (d.mount_point().as_os_str().to_owned(), 0) } else { (d.name().to_owned(), d.total_space()) };
                    if seen.contains(&id) { return None; }
                    seen.push(id);
                    Some(json!({ "place": d.mount_point().display().to_string(), "free_gb": round(d.available_space() as f64 / GB, 1), "total_gb": round(d.total_space() as f64 / GB, 1) }))
                }).collect();
                let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|_| "/".into());
                if let Some(d) = disks.iter().filter(|d| Path::new(&home).starts_with(d.mount_point()))
                    .max_by_key(|d| d.mount_point().as_os_str().len()) {
                    let (free, total) = (d.available_space() as f64, d.total_space().max(1) as f64);
                    figures.push(Figure { label: "free space", number: round(free / GB, 0), unit: "GB", part: Some((free / total) as f32) });
                }
                json!(list)
            }
            "memory" => {
                sys.refresh_memory();
                let (used, total) = (sys.used_memory() as f64, sys.total_memory().max(1) as f64);
                figures.push(Figure { label: "memory in use", number: round(used / GB, 1), unit: "GB", part: Some((used / total) as f32) });
                json!({ "used_gb": round(used / GB, 1), "total_gb": round(total / GB, 1) })
            }
            "processor" => {
                sys.refresh_cpu_usage();
                std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
                sys.refresh_cpu_usage();
                let load = sys.global_cpu_usage();
                figures.push(Figure { label: "processor load", number: round(load as f64, 0), unit: "%", part: Some(load / 100.0) });
                json!({ "name": sys.cpus().first().map(|c| c.brand().trim().to_string()), "cores": sys.cpus().len(), "load_percent": round(load as f64, 0) })
            }
            "programs" => {
                sys.refresh_processes(ProcessesToUpdate::All, true);
                let mut list: Vec<_> = sys.processes().values().filter(|p| p.thread_kind().is_none() && p.memory() > 0).collect();
                list.sort_by_key(|p| std::cmp::Reverse(p.memory()));
                json!(list.iter().take(12).map(|p| json!({ "pid": p.pid().as_u32(), "name": p.name().to_string_lossy(), "memory_mb": round(p.memory() as f64 / 1e6, 0) })).collect::<Vec<_>>())
            }
            "uptime" => json!({ "hours": round(System::uptime() as f64 / 3600.0, 1) }),
            other => json!(format!("unknown topic {other}")),
        };
        out.insert(topic.clone(), value);
    }
    (Value::Object(out), figures)
}

/// Windows keeps the sensors of the processor for programs with a driver of their own. What it does give is told under its own name.
#[cfg(windows)]
fn temperature(figures: &mut Vec<Figure>) -> Value {
    use crate::windows::sensors::{self, Reading};
    const WHY: &str = "not available: Windows gives the temperature of the processor only to programs that install a driver for it";
    let (cards, zones) = (sensors::graphics(), sensors::zones());
    let one = |r: &Reading| json!({ "name": r.name, "celsius": round(r.celsius, 1) });
    let cpu = zones.iter().find(|z| { let n = z.name.to_lowercase(); n.contains("cpu") || n.contains("proc") });
    let mut large = |label, r: &Reading| figures.push(Figure { label, number: round(r.celsius, 1), unit: "°C", part: Some(r.celsius as f32 / 100.0) });
    if let Some(r) = cpu { large("temperature", r); } else if let Some(r) = cards.first() { large("graphics temperature", r); }
    json!({
        "processor_celsius": cpu.map_or(json!(WHY), |r| json!(round(r.celsius, 1))),
        "graphics": cards.iter().map(one).collect::<Vec<_>>(),
        "other_sensors": zones.iter().filter(|z| Some(*z) != cpu).take(8).map(one).collect::<Vec<_>>(),
    })
}

pub fn process_name(pid: u32) -> Option<String> {
    let mut sys = System::new();
    let pid = sysinfo::Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).map(|p| p.name().to_string_lossy().into_owned())
}

/// Asks a program to end, by its number.
#[cfg(windows)]
pub fn end_process(pid: u32) -> bool { crate::windows::end_process(pid) }

/// Asks a program to end, by its number.
#[cfg(not(windows))]
pub fn end_process(pid: u32) -> bool {
    let mut sys = System::new();
    let pid = sysinfo::Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).is_some_and(|p| p.kill_with(sysinfo::Signal::Term).unwrap_or_else(|| p.kill()))
}

pub fn computer_name() -> String { System::host_name().unwrap_or_else(|| "computer".into()) }
pub fn system_name() -> String { System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into()) }
