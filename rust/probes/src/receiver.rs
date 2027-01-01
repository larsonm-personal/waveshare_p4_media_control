//! One receiver on the P4 loopback interface. No radio or real equipment.
use denon_client::{
    Command, MENU_PORT, Power, Receiver, SendResult,
    reply::{DIAGNOSTICS, IDENTITY, INPUT_ASSIGN, INPUT_SETTINGS, MAIN_ZONE, Query, SOURCE_NAMES},
    sample::{
        self,
        http::{STEP_DOWN, receive, reply},
    },
};
use media_transport::now;
use std::{io::Write, net::TcpListener, thread, time::Duration};

const HOST: &str = "127.0.0.1";
const PORT: u16 = 8080;
const MODEL: &str = "AVR-X3900H";

enum Response<'a> {
    Ok(&'a [u8]),
    Chunked(&'a [u8]),
    Delayed(&'a [u8]),
    Missing,
    Lost,
}

fn serve(main: TcpListener, menu: TcpListener) -> usize {
    let initial = sample::level("-45.0", "BD");
    let lower = sample::level("-45.5", "BD");
    let remote = sample::level("-47.0", "BD");
    use Response::{Chunked, Delayed, Lost, Missing, Ok};
    // Every response closes the socket. A fresh model check must precede
    // each zone, diagnostics and command request, even after a good reply.
    let script = [
        (IDENTITY, Ok(sample::MODEL)), // Wrong model. No zone query should follow.
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::DISC)),
        (IDENTITY, Ok(sample::MODEL)),
        (DIAGNOSTICS, Chunked(sample::INFO)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::DISC)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::DISC)),
        (IDENTITY, Ok(sample::MODEL)),
        (DIAGNOSTICS, Chunked(sample::INFO)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::PLAYER)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::PLAYER)),
        (IDENTITY, Ok(sample::MODEL)),
        (DIAGNOSTICS, Missing),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::PLAYER)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(b"<rx>")),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(sample::STANDBY)),
        (IDENTITY, Ok(sample::SOURCES)),
        (INPUT_SETTINGS, Ok(sample::LABELS)),
        (SOURCE_NAMES, Ok(sample::NAMES)),
        (INPUT_ASSIGN, Ok(sample::ASSIGNMENTS)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&initial)),
        (
            IDENTITY,
            Ok(b"<Device_Info><ModelName>OTHER</ModelName></Device_Info>"),
        ),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&remote)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Delayed(&initial)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&initial)),
        (IDENTITY, Ok(sample::MODEL)),
        (STEP_DOWN, Ok(b"")),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&lower)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&initial)),
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&initial)),
        (IDENTITY, Ok(sample::MODEL)),
        (STEP_DOWN, Lost), // Applied, but no reply.
        (IDENTITY, Ok(sample::MODEL)),
        (MAIN_ZONE, Ok(&lower)),
    ];
    for (index, (query, response)) in script.iter().enumerate() {
        let server = if query.path.starts_with("/ajax/") {
            &menu
        } else {
            &main
        };
        let (mut stream, _) = server.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.set_nodelay(true).unwrap();
        let expected: [(Query, ()); 1] = [(*query, ())];
        assert_eq!(
            receive(&mut stream, &expected),
            Some(()),
            "unexpected request {}",
            index + 1
        );
        if query.path == STEP_DOWN.path {
            println!("Receiver got GET {} (0 bytes)", query.path);
        }
        match response {
            Ok(body) => reply(&mut stream, 200, body).unwrap(),
            Missing => reply(&mut stream, 404, b"Diagnostics unavailable").unwrap(),
            Lost => continue,
            Delayed(body) => {
                thread::sleep(Duration::from_millis(600));
                reply(&mut stream, 200, body).unwrap();
            }
            Chunked(body) => {
                stream.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").unwrap();
                for part in [&body[..10], &body[10..]] {
                    write!(stream, "{:x}\r\n", part.len()).unwrap();
                    stream.write_all(part).unwrap();
                    stream.write_all(b"\r\n").unwrap();
                }
                stream.write_all(b"0\r\n\r\n").unwrap();
            }
        }
    }
    script.len()
}

fn read() {
    assert!(Receiver::new(HOST, "OTHER", PORT).read().is_none());
    println!("Model mismatch rejected");
    let mut device = Receiver::new(HOST, MODEL, PORT);
    let disc = device.read().unwrap();
    assert!(sample::is_disc(&disc));
    let signal = disc.signal.unwrap();
    println!(
        "{} / {:.1} dB / {} {} / HDMI {} to {}",
        disc.zone.input,
        disc.zone.db.unwrap(),
        signal.codec,
        signal.sample_rate,
        signal.hdmi_in,
        signal.hdmi_out
    );
    let changed = device.read().unwrap();
    assert_eq!(changed.zone.input, "MPLAY");
    assert!(changed.signal.is_none());
    println!("Input switched to MPLAY during diagnostics. Old signal discarded.");
    let missing = device.read().unwrap();
    assert_eq!(missing.zone.muted, Some(true));
    assert!(missing.signal.is_none());
    println!("Diagnostics unavailable. Main zone still readable.");
    assert!(device.read_zone().is_none());
    let off = device.read().unwrap();
    assert_eq!(off.zone.power, Power::Standby);
    assert!(off.signal.is_none());
    println!("Invalid reply cleared. Receiver identified again in standby.");
    let inputs = device.inputs(MENU_PORT).unwrap();
    assert!(sample::correct_inputs(&inputs));
    for (input, port) in inputs.iter().zip([2, 4, 0]) {
        assert_eq!(input.hdmi_port, Some(port));
    }
    println!("Read main-zone labels, visibility and assigned HDMI ports in standby.");
}

fn step() {
    let mut device = Receiver::new(HOST, MODEL, PORT);
    let before = device.read_zone().unwrap();
    assert_eq!(before.db, Some(-45.0));
    assert_eq!(before.muted, Some(false));
    assert!(before.view().can_read_signal());
    let target = Command::SetVolume(-45.5);
    let mut send = |ms| device.send_if_unchanged(target, &before, now() + ms, || false, None);
    // Each scripted response closes its loopback socket. Two closes can
    // consume the original three seconds in ESP-EMU. Keep the positive
    // cases separate from the explicit expiry before and during a read.
    const VALID: u64 = 10_000;
    for budget in [0, VALID, VALID, 300] {
        assert_eq!(send(budget), SendResult::Skipped);
    }
    println!("Wrong model, changed level and both expired deadlines blocked.");
    assert_eq!(send(VALID), SendResult::Acknowledged);
    let after = device.read_zone().unwrap();
    assert!(after.same_source(&before));
    assert_eq!(after.muted, Some(false));
    assert_eq!(after.db, Some(-45.5));
    println!("One step confirmed from -45.0 to -45.5 dB.");

    device.reset();
    let restart = device.read_zone().unwrap();
    assert!(restart.same_control_state(&before));
    assert_eq!(
        device.send_if_unchanged(target, &restart, now() + VALID, || false, None),
        SendResult::Uncertain
    );
    let recovered = device.read_zone().unwrap();
    assert!(recovered.same_control_state(&after));
    println!("Lost reply. Fresh read found -45.5 dB without a second write.");
}

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    unsafe extern "C" {
        fn esp_netif_init() -> i32;
        fn esp_event_loop_create_default() -> i32;
    }
    // SAFETY: this standalone app initializes both SDK services once at startup.
    unsafe {
        assert_eq!(esp_netif_init(), 0);
        assert_eq!(esp_event_loop_create_default(), 0);
    }
    let main = TcpListener::bind((HOST, PORT)).unwrap();
    let menu = TcpListener::bind((HOST, MENU_PORT)).unwrap();
    let server = thread::Builder::new()
        .stack_size(16384)
        .spawn(move || serve(main, menu))
        .unwrap();
    read();
    step();
    let count = server.join().unwrap();
    assert_eq!(count, 48);
    println!("Denon loopback passed ({count}/48 requests)");
    #[cfg(feature = "disc")]
    {
        disc_client::loopback();
        println!("Panasonic status loopback passed (17/17 requests)");
    }
}
