//! Drive All off on a virtual clock using two independent HTTP peers.
use assistant_client as assistant;
use denon_client::{self as denon, Receiver};
use media_transport::http::Server;
use puck_config::files::factory;
use puck_room::{Command, Host, Phase, Power, on, outlets::Switches};
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args()
        .skip(1)
        .map(|p| p.parse::<u16>().expect("Loopback port"));
    let mut receiver = Receiver::new("127.0.0.1", "AVR-X3900H", args.next().unwrap());
    let server = Server::new("127.0.0.1", args.next().unwrap(), false);
    let cfg = factory().model.clone();
    let mut switches = Switches::new(["switch.private_z".into(), "switch.private_a".into()], &cfg);
    let mut room = Host::new(cfg.clone(), false);
    room.select(&cfg.targets[0], 0, 0);
    let mut reading = denon::Reading::default();
    for now in (0..60000).step_by(125) {
        if !room.pending() {
            break;
        }
        reading.zone = receiver.read_zone().unwrap_or_default();
        room.receiver_pending = false;
        room.seen
            .receiver
            .record(on(reading.zone.power == denon::Power::On), now, now);
        room.seen.tv.record(Power::Off, now, now);
        switches.sample(&mut room.seen);
        room.advance(&reading.view(), switches.waiting(), false, now, None);
        let step = room.status();
        if step.phase == Phase::Send {
            if let Some((id, on)) = switches.begin_write(step, now) {
                let reply = assistant::desktop_write(&server, &id, on, || {
                    room.dispatched(now, "Home Assistant HTTP")
                });
                switches.record_write(reply);
            } else if matches!(step.command, Command::Receiver { on: false }) {
                let mut sent = false;
                receiver.send(denon::Command::Power(denon::Power::Standby), None, || {
                    sent = true;
                    room.dispatched(now, "Denon HTTP");
                });
                if !sent {
                    eprintln!("Check Denon model");
                    return ExitCode::FAILURE;
                }
                room.receiver_pending = true;
            } else {
                panic!("Unexpected shutdown command");
            }
        }
        if let Some((_, id)) = switches.read(room.status(), now) {
            let reading = assistant::desktop_read(&server, &id);
            switches.record_read(assistant::switch_state(&reading), now);
        }
        for (at, message) in room.log.drain() {
            println!("OUTPUT [{at} ms] LOOPBACK  {message}");
        }
    }
    assert!(!room.pending());
    if room.status().phase == Phase::Ready {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}
