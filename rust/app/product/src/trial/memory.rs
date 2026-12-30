//! Across emulated resets the host holds one serialized equipment snapshot.
//! Only the dial interprets its contents or issues commands.
use super::*;
use crate::platform::task;
use denon_client::{Compression, DynamicVolume};
use puck_config::Config;
use puck_sim::{self as sim, Equipment, Fault, Physical, TvLink};
use std::fmt::Write;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub static SWITCHES: AtomicU32 = AtomicU32::new(1);

fn read_room() -> Option<Json> {
    println!("SIMROOM?");
    let until = now() + 500;
    let mut buffer = Vec::new();
    while now() < until && buffer.len() < 16384 {
        let Some(b) = crate::platform::console::read_byte() else {
            task::pause(1);
            continue;
        };
        if matches!(b, b'\n' | b'\r') {
            return Json::parse(&buffer);
        }
        buffer.push(b);
        if buffer.len() % 64 == 0 {
            println!("SIMROOM+");
        }
    }
    None
}
pub fn recall(cfg: &Config) -> Option<Physical> {
    let record = read_room()?;
    let imported = record.contains("observed");
    let v = if imported {
        &record["observed"]
    } else {
        &record
    };
    let mut p = Equipment::new(cfg, TvLink::Independent, false, None).snapshot(cfg);
    p.on = v["on"].as_bool().unwrap_or(p.on);
    p.tv_on = v["tvOn"].as_bool().unwrap_or(p.tv_on);
    p.tv_source.input = v["tvSource"]["input"].string();
    p.tv_source.app = v["tvSource"]["app"].enabled();
    if let Some(i) = v["input"].as_str() {
        p.input = i.into();
    }
    if let Some(s) = v["sound"].as_str() {
        p.sound = s.into();
    }
    p.db = v["db"].as_f64().unwrap_or(p.db);
    p.muted = v["muted"].as_bool().unwrap_or(p.muted);
    for (id, on) in &mut p.outlets {
        *on = v["outlets"][id].as_bool().unwrap_or(*on);
    }
    if imported {
        if p.on {
            let audio = &v["audio"];
            p.compression =
                Compression::named(audio["compression"].text()).unwrap_or(p.compression);
            p.dynamic_volume =
                DynamicVolume::named(audio["dynamic_volume"].text()).unwrap_or(p.dynamic_volume);
            p.dynamic_eq = audio["dynamic_eq"].as_bool().unwrap_or(p.dynamic_eq);
            p.loudness = audio["loudness"].as_bool().unwrap_or(p.loudness);
        }
        println!("OTA equipment imported");
    } else {
        let index = |name: &str| usize::try_from(v[name].as_u64()?).ok();
        p.compression = *Compression::ALL.get(index("compression")?)?;
        p.dynamic_volume = *DynamicVolume::ALL.get(index("dynamicVolume")?)?;
        p.dynamic_eq = v["dynamicEq"].as_bool()?;
        p.loudness = v["loudness"].as_bool()?;
        p.test_id = v["testId"].string();
        p.test = *Fault::ALL.get(index("test")?)?;
        p.link = *TvLink::ALL.get(index("link")?)?;
        SWITCHES.store(v["ha"].as_u64().unwrap_or(1) as u32, Relaxed);
        println!("OTA equipment restored");
    }
    Some(p)
}
#[derive(Default)]
pub struct Memory {
    last: String,
}
impl Memory {
    pub fn record(&mut self, dial: &sim::Dial) {
        let p = dial.devices.snapshot(&dial.cfg);
        let text = json!({
            "on": p.on,
            "tvOn": p.tv_on,
            "input": p.input,
            "db": p.db,
            "muted": p.muted,
            "sound": p.sound,
            "compression": p.compression as u8,
            "dynamicVolume": p.dynamic_volume as u8,
            "dynamicEq": p.dynamic_eq,
            "loudness": p.loudness,
            "link": p.link as u8,
            "outlets": p.outlets,
            "testId": p.test_id,
            "test": p.test as u8,
            "tvSource": { "input": p.tv_source.input, "app": p.tv_source.app },
            "ha": SWITCHES.load(Relaxed)
        })
        .to_string();
        if self.last == text {
            return;
        }
        self.last = text;
        if self.last.is_ascii() {
            println!("SIMROOM {}", self.last);
            return;
        }
        // Each UTF-16 escape must fit through a byte-counted UART chunk.
        let mut ascii = String::new();
        for c in self.last.encode_utf16() {
            if c < 128 {
                ascii.push(c as u8 as char);
            } else {
                write!(ascii, "\\u{c:04x}").unwrap();
            }
        }
        println!("SIMROOM {ascii}");
    }
}
