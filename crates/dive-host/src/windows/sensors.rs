//! Temperatures, as far as an ordinary program gets to know them.

use std::ffi::{CStr, c_char, c_void};

use windows::{
    Win32::System::{
        LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        Performance::{
            PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
            PdhOpenQueryW,
        },
    },
    core::{PCSTR, PCWSTR, s, w},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Reading { pub name: String, pub celsius: f64 }

/// Graphics cards of NVIDIA, through the library that comes with their driver.
pub fn graphics() -> Vec<Reading> {
    type Plain = unsafe extern "C" fn() -> i32;
    type Count = unsafe extern "C" fn(*mut u32) -> i32;
    type Card = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
    type Name = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32;
    type Heat = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
    const CHIP: u32 = 0;
    unsafe {
        // Only the folder of the system is searched, so nobody can put another file in the way.
        let Ok(library) = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return Vec::new() };
        let find = |name: PCSTR| GetProcAddress(library, name);
        let (Some(init), Some(shutdown), Some(count), Some(card), Some(name), Some(heat)) = (find(s!("nvmlInit_v2")), find(s!("nvmlShutdown")), find(s!("nvmlDeviceGetCount_v2")),
            find(s!("nvmlDeviceGetHandleByIndex_v2")), find(s!("nvmlDeviceGetName")), find(s!("nvmlDeviceGetTemperature"))) else { return Vec::new() };
        let init = std::mem::transmute::<unsafe extern "system" fn() -> isize, Plain>(init);
        let shutdown = std::mem::transmute::<unsafe extern "system" fn() -> isize, Plain>(shutdown);
        let count = std::mem::transmute::<unsafe extern "system" fn() -> isize, Count>(count);
        let card = std::mem::transmute::<unsafe extern "system" fn() -> isize, Card>(card);
        let name = std::mem::transmute::<unsafe extern "system" fn() -> isize, Name>(name);
        let heat = std::mem::transmute::<unsafe extern "system" fn() -> isize, Heat>(heat);
        if init() != 0 { return Vec::new(); }
        let mut n = 0;
        if count(&mut n) != 0 { n = 0; }
        let all = (0..n.min(8)).filter_map(|i| {
            let (mut handle, mut text, mut celsius) = (std::ptr::null_mut(), [0 as c_char; 96], 0);
            if card(i, &mut handle) != 0 || heat(handle, CHIP, &mut celsius) != 0 { return None; }
            let known = name(handle, text.as_mut_ptr(), text.len() as u32 - 1) == 0;
            let name = if known { CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned() } else { "graphics card".into() };
            Some(Reading { name, celsius: celsius as f64 }).filter(|r| is_likely(r.celsius))
        }).collect();
        shutdown();
        all
    }
}

/// The zones that the firmware of the computer reports. Many computers have none, and few say what they measure.
pub fn zones() -> Vec<Reading> {
    let fine = counters(w!(r"\Thermal Zone Information(*)\High Precision Temperature"));
    let all = if fine.is_empty() { counters(w!(r"\Thermal Zone Information(*)\Temperature")).into_iter().map(|(n, v)| (n, v * 10.0)).collect() } else { fine };
    all.into_iter().filter_map(|(name, tenths)| zone(&name, tenths)).collect()
}

/// Turns tenths of kelvin into degrees. Some firmware always gives the same number because nothing is connected to it.
fn zone(name: &str, tenths: f64) -> Option<Reading> {
    if [2900.0, 3010.0, 3030.0].contains(&tenths) { return None; }
    let celsius = tenths / 10.0 - 273.15;
    is_likely(celsius).then(|| Reading { name: name.rsplit(['.', '\\']).next().unwrap_or(name).into(), celsius })
}

fn is_likely(celsius: f64) -> bool { (5.0..120.0).contains(&celsius) }

/// All instances of a performance counter with their values.
fn counters(path: PCWSTR) -> Vec<(String, f64)> {
    let (mut query, mut counter) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
    let mut all = Vec::new();
    unsafe {
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 { return all; }
        let (mut bytes, mut n) = (0, 0);
        if PdhAddEnglishCounterW(query, path, 0, &mut counter) == 0 && PdhCollectQueryData(query) == 0
            && PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, None) == PDH_MORE_DATA {
            // The names lie behind the entries in the same block, which has to begin where an entry may begin.
            let mut block = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = block.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, Some(items)) == 0 {
                all.extend(std::slice::from_raw_parts(items, n as usize).iter().filter(|i| i.FmtValue.CStatus <= 1 && !i.szName.is_null())
                    .map(|i| (String::from_utf16_lossy(i.szName.as_wide()), i.FmtValue.Anonymous.doubleValue)));
            }
        }
        PdhCloseQuery(query);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_are_read_in_tenths_of_kelvin() {
        assert_eq!(zone(r"\_TZ.CPUZ", 3331.5), Some(Reading { name: "CPUZ".into(), celsius: 3331.5 / 10.0 - 273.15 }));
        assert_eq!(zone(r"\_TZ.TZ00", 3010.0), None);
        assert_eq!(zone(r"\_TZ.TZ00", 0.0), None);
        assert_eq!(zone(r"\_TZ.TZ00", 9999.0), None);
    }
}
