//! Offline differential test driver. Accept synthetic presses on stdin.
//! Output scores and public labels only. No command library or transmitter.
use ir_match::{Error, Options, Query};
use ir_records::{Capture, CaptureId, Carrier, Repeat, Waveform};
use serde_json::{Value, json};
use std::{
    env,
    fs::File,
    io::{self, Read},
    time::Instant,
};

fn main() {
    let data: Value = serde_json::from_reader(io::stdin().lock()).unwrap();
    let raw: [Vec<i32>; 4] = serde_json::from_value(data["frames"].clone()).unwrap();
    let captures = std::array::from_fn(|i| Capture {
        waveform: Waveform::new(&raw[i], raw[i].len()).unwrap(),
        id: Some(CaptureId::new(1, i as u32 + 1).unwrap()),
        carrier: Carrier::Unknown,
        repeat: Repeat::NotFlagged,
    });
    let options = Options {
        gap_us: serde_json::from_value(data["gap_us"].clone()).unwrap(),
        tolerance_us: serde_json::from_value(data["tolerance_us"].clone()).unwrap(),
    };
    let query = match Query::new(captures, options) {
        Ok(query) => query,
        Err(error) => {
            println!("{}", json!({"error":format!("{error:?}")}));
            return;
        }
    };
    let mut file = File::open(env::args_os().nth(1).expect("supply index.bin")).unwrap();
    let size = usize::try_from(file.metadata().unwrap().len()).unwrap();
    let start = Instant::now();
    let report = query
        .search(
            size,
            |chunk| file.read_exact(chunk).map_err(|_| Error::Unavailable),
            data["contains"].as_str().unwrap_or_default(),
            &[],
        )
        .unwrap();
    let elapsed = start.elapsed().as_micros();
    let matches:Vec<_> = report.matches.iter().map(|m| json!({
        "profile":m.profile,"worst_us":m.worst_us(),
        "buttons":m.buttons.each_ref().map(|b| json!({"error_us":b.error_us,"labels":b.groups}))
    })).collect();
    println!(
        "{}",
        json!({
            "searched":report.searched,
            "profiles":report.profiles,
            "spread_us":query.spread_us(),
            "best_count":report.best_count(),
            "matches":matches,
            "us":elapsed
        })
    );
}
