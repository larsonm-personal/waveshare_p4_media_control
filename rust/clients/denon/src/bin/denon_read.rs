use denon_client::*;
use std::process::ExitCode;

fn compare(host: &str, model: &str, port: u16) -> ExitCode {
    let Some(first) = Receiver::sample_interface(host, model, port) else {
        eprintln!("No usable interface field for the expected model.");
        return ExitCode::FAILURE;
    };
    println!("Reference in memory. This cannot authenticate a receiver.");
    println!(
        "Enter = for the original host or another host to compare. Blank line ends the trial."
    );
    for line in std::io::stdin().lines() {
        let Ok(line) = line else {
            return ExitCode::FAILURE;
        };
        let target = match line.trim() {
            "" => break,
            "=" => host,
            other => other,
        };
        match Receiver::sample_interface(target, model, port) {
            Some(value) if value == first => println!("Same interface field."),
            Some(_) => println!("Different interface field."),
            None => println!("Inconclusive. Check connectivity, model and field availability."),
        }
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let only = args.first().is_some_and(|v| v == "--zone");
    let comparison = args.first().is_some_and(|v| v == "--compare-interface");
    if only || comparison {
        args.remove(0);
    }
    if !(1..=3).contains(&args.len()) || args[0].starts_with('-') {
        eprintln!("Usage: denon_read [--zone | --compare-interface] HOST [MODEL [PORT]]");
        return ExitCode::from(2);
    }
    let port = args
        .get(2)
        .map_or(Some(8080), |s| s.parse().ok())
        .unwrap_or(0);
    let model = args.get(1).map_or("AVR-X3900H", String::as_str);
    if comparison {
        return compare(&args[0], model, port);
    }
    let mut receiver = Receiver::new(&args[0], model, port);
    let reading = if only {
        receiver
            .read_zone()
            .map(|zone| Reading { zone, signal: None })
    } else {
        receiver.read()
    };
    let Some(r) = reading else {
        eprintln!("Unable to verify the Denon main zone");
        return ExitCode::FAILURE;
    };
    let z = r.zone;
    let on = z.power == Power::On;
    println!("Main zone {}", if on { "on" } else { "standby" });
    if !on {
        println!("Last reported settings (not active)");
    }
    let field = |key: &str, value: &str| {
        if !value.is_empty() {
            println!("{key} {value}");
        }
    };
    let toggle = |key: &str, value: Option<bool>| {
        if let Some(v) = value {
            field(key, if v { "on" } else { "off" });
        }
    };
    field("Input", &z.input);
    if let Some(db) = z.db {
        println!("Volume {db} dB");
    }
    toggle("Mute", z.muted);
    field("Mode", &z.mode);
    if let Some(s) = r.signal {
        if let Some(v) = s.compression {
            field("Compression", v.label());
        }
        if let Some(v) = s.dynamic_volume {
            field("Dynamic Volume", v.label());
        }
        toggle("Loudness Management", s.loudness);
        toggle("Dynamic EQ", s.dynamic_eq);
        field("Signal", &s.codec);
        field("Input channels", &s.channels.join(" "));
        field("Rate", &s.sample_rate);
        field("HDMI in", &s.hdmi_in);
        field("HDMI out", &s.hdmi_out);
        field("Range in", &s.hdr_in);
        field("Range out", &s.hdr_out);
    }
    ExitCode::SUCCESS
}
