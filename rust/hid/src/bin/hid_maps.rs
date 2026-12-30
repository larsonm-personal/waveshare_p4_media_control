//! Inspect a saved GATT Report Map. This utility never opens a Bluetooth link.
use hid_input::{Clicker, Keyboard, REPORT_MAP, sample};
use std::{env, fs::File, io::Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let Some(path) = args.next() else {
        for (map, expected) in [
            (REPORT_MAP, &[(1, 1, 0xc0001), (2, 1, 0xc0001)][..]),
            (sample::CLICKER, &[(7, 1, 0xc0001), (2, 1, 0x10006)][..]),
            (sample::KEYBOARD, &[(0, 8, 0x10006)][..]),
            (sample::BITMAP, &[(3, 14, 0x10006), (7, 1, 0xc0001)][..]),
        ] {
            let inputs = sample::inputs(map).ok_or("No input reports")?;
            assert_eq!(inputs.len(), expected.len());
            for &(id, size, usage) in expected {
                let report = inputs.iter().find(|r| r.id == id).unwrap();
                assert_eq!((report.bytes, report.application), (size, Some(usage)));
            }
        }
        println!("HID report maps passed");
        return Ok(());
    };
    if args.next().is_some() {
        return Err("Usage: hid_maps [REPORT_MAP.bin]".into());
    }
    let mut data = Vec::new();
    File::open(path)?.take(513).read_to_end(&mut data)?;
    if !(1..=512).contains(&data.len()) {
        return Err("Expected a local Report Map of 1 to 512 bytes".into());
    }
    for report in sample::inputs(&data).ok_or("No input reports")? {
        let group = match report.application {
            Some(0xc0001) => "Consumer Control".into(),
            Some(0x10006) => "Keyboard".into(),
            Some(value) => format!("Application 0x{value:x}"),
            None => "Generic".into(),
        };
        println!("Input {}  bytes {}  {group}", report.id, report.bytes);
    }
    println!(
        "Keyboard map accepted {}  Clicker map accepted {}",
        Keyboard::default().open(&data) as u8,
        Clicker::default().open(&data) as u8
    );
    Ok(())
}
