//! Shut down, start one factory scene and shut it down again, using a simulated clock.
//! All equipment and command delivery are in memory.
use puck_config::files::factory;
use puck_room::Status;
use puck_sim::{Equipment, Run, TvLink};

fn main() {
    let config = &factory().model;
    let mut room = Run::new(config.clone(), false);
    let mut equipment = Equipment::new(config, TvLink::Independent, false, None);
    let mut now = 0;
    room.tick(&mut equipment, now);

    for name in ["off", "shield", "off"] {
        let target = config
            .targets
            .iter()
            .find(|t| t.id == name)
            .expect("factory scene");
        room.select(target, now);
        // A real display calls tick from its event loop. The bound here
        // only prevents a broken example from running forever.
        for _ in 0..960 {
            now += 125;
            room.tick(&mut equipment, now);
            for (ms, message) in room.host.log.drain() {
                println!("{ms:6} ms  {message}");
            }
            if !room.host.pending() {
                break;
            }
        }
        assert_eq!(room.host.progress().status, Status::Confirmed, "{name}");
    }
}
