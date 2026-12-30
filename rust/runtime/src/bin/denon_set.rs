use media_clients::denon::*;
use std::{process::ExitCode, thread::sleep, time::Duration};

fn run(args: &[String]) -> Result<(), &'static str> {
    let command = Command::setting(&args[1], &args[2])
        .ok_or("Unknown setting or value. Run denon_set for usage.")?;
    let port = args
        .get(3)
        .map_or(Some(8080), |s| s.parse().ok())
        .filter(|p| *p != 0)
        .ok_or("Invalid port")?;
    let mut receiver = Receiver::new(&args[0], "AVR-X3900H", port);
    let before = receiver
        .read_for(command)
        .ok_or("Unable to read main zone.")?;
    if before.zone.power != Power::On {
        return Err("Main zone is in standby.");
    }
    if before
        .matches(command)
        .ok_or("Setting unavailable for this signal or mode.")?
    {
        println!("Already set");
        return Ok(());
    }
    match receiver.send(command, Some(&before.zone), || {}) {
        SendResult::Skipped => return Err("Preflight failed. No command sent."),
        SendResult::Uncertain => {
            return Err("Sent once. The receiver did not acknowledge this setting.");
        }
        SendResult::Acknowledged => {}
    }
    for _ in 0..4 {
        sleep(Duration::from_millis(250));
        let after = receiver
            .read_for(command)
            .ok_or("Unable to verify command.")?;
        if command.needs_signal() && !before.zone.same_source(&after.zone)
            || matches!(command, Command::SoundMode(_)) && before.zone.input != after.zone.input
        {
            return Err("Denon source changed after sending. Setting unconfirmed.");
        }
        if matches!(command, Command::Compression(_))
            && after
                .signal
                .as_ref()
                .is_some_and(|s| Some(&s.codec) != before.signal.as_ref().map(|v| &v.codec))
        {
            return Err("Denon codec changed after sending. Compression unconfirmed.");
        }
        if after.matches(command) == Some(true) {
            println!("Confirmed {} {}", args[1], args[2]);
            return Ok(());
        }
    }
    Err("Sent once. The receiver did not confirm this setting.")
}
fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if !(3..=4).contains(&args.len()) {
        eprintln!(
            "Usage: denon_set HOST SETTING VALUE [PORT]\n  input           BD | MPLAY | SAT/CBL | BT | TV | NET | GAME | AUX1 | AUX2 | CD | PHONO | TUNER\n  compression     off | low | medium | high | auto\n  dynamic-volume  off | light | medium | heavy\n  mode            auto | stereo | direct | \"pure direct\"\n  loudness        on | off\n  dynamic-eq      on | off"
        );
        return ExitCode::from(2);
    }
    if let Err(message) = run(&args) {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
