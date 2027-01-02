//! Fixed test identities only in the signed simulator. Reopen NVS on each
//! step so the caller can change public settings or reboot in between.
use super::{Nvs, Result, player::Trial};
use hid_input::{
    Identity,
    host::{Event, Peer},
    media_keys::{LinkId, NEXT, PREVIOUS, RIGHT, UP},
    sample,
};
use puck_profiles::devices::{
    Devices,
    input::{Input, Kind},
    output::Target::{Phone, Shield},
};

const MAP: u8 = 2;

fn peer(id: u8, connection: u16) -> Peer {
    Peer {
        identity: Identity {
            kind: 1,
            address: [id; 6],
        },
        token: LinkId::new(connection).unwrap(),
        bonded: true,
        central: true,
        encrypted: true,
    }
}

fn click(input: &mut Input, peer: Peer, value: u8) -> Option<Event> {
    input.report(peer, MAP, u16::from(sample::CLICKER_ID), &[value], 20)
}

pub fn check(test: &str) -> Result<()> {
    let mut devices = Devices::open(&Nvs)?;
    let mut input = Input::default();
    let mut player = Trial::open(&devices)?;
    let clicker = peer(87, 1);
    let keyboard = peer(88, 2);
    match test {
        "bind" | "empty" => {
            player.empty();
            assert!(!input.attach(&devices, &Nvs, keyboard, MAP, sample::KEYBOARD)?);
            assert!(!input.attach(&devices, &Nvs, clicker, MAP, sample::CLICKER)?);
            if test == "bind" {
                let prompt = input
                    .begin(
                        clicker.identity,
                        Kind::Clicker,
                        clicker,
                        MAP,
                        sample::CLICKER,
                        0,
                    )
                    .unwrap();
                assert_eq!(click(&mut input, clicker, 0), None);
                assert_eq!(
                    click(&mut input, clicker, sample::PREVIOUS),
                    Some(Event::Learned(PREVIOUS))
                );
                input.confirm(prompt, &mut devices, &Nvs, clicker, Some(NEXT), 50)?;
                player.bind(&mut devices, Phone)?;
            }
        }
        "replace" => {
            let phone = player.connect(Phone);
            let next = peer(87, 3);
            assert!(!input.attach(&devices, &Nvs, keyboard, MAP, sample::CLICKER)?);
            assert!(input.attach(&devices, &Nvs, next, MAP, sample::CLICKER)?);
            assert_eq!(click(&mut input, next, sample::PREVIOUS), None);
            assert_eq!(click(&mut input, next, 0), None);
            assert_eq!(
                click(&mut input, next, sample::PREVIOUS),
                Some(Event::Media(NEXT))
            );
            player.send(Phone, phone, NEXT);
            assert_eq!(input.stop(), Some(Event::Release));
            player.send(Phone, phone, UP);
            player.forget(&mut devices, Phone)?;
            player.released(Phone, 2);
            player.bind(&mut devices, Shield)?;
            let prompt = input
                .begin(
                    keyboard.identity,
                    Kind::Keyboard,
                    keyboard,
                    MAP,
                    sample::SPLIT_KEYBOARD,
                    30,
                )
                .unwrap();
            // Modifiers are up, but Enter from pairing is still held.
            assert_eq!(input.report(keyboard, MAP, 1, &[0], 40), None);
            assert_eq!(input.report(keyboard, MAP, 2, &[0x28], 41), None);
            assert!(!input.keyboard_tested());
            assert_eq!(input.report(keyboard, MAP, 2, &[0], 42), None);
            assert_eq!(input.report(keyboard, MAP, 2, &[4], 43), None);
            assert!(input.keyboard_tested());
            input.confirm(prompt, &mut devices, &Nvs, keyboard, None, 50)?;
            devices.confirm_unbond(&Nvs, clicker.identity)?;
        }
        "forget" => {
            assert!(!input.attach(&devices, &Nvs, clicker, MAP, sample::CLICKER)?);
            assert!(!input.attach(&devices, &Nvs, clicker, MAP, sample::KEYBOARD)?);
            let next = peer(88, 4);
            assert!(input.attach(&devices, &Nvs, next, MAP, sample::SPLIT_KEYBOARD)?);
            let shield = player.connect(Shield);
            // Reboot must discard knowledge of both report IDs.
            assert_eq!(input.report(next, MAP, 1, &[0], 1), None);
            assert_eq!(input.report(next, MAP, 2, &[0x4f], 2), None);
            assert_eq!(input.report(next, MAP, 2, &[0], 3), None);
            assert_eq!(
                input.report(next, MAP, 2, &[0x4f], 4),
                Some(Event::Plain(0x4f))
            );
            player.send(Shield, shield, u16::from(RIGHT));
            input.forget(&mut devices, &Nvs, || player.send(Shield, shield, UP))?;
            devices.confirm_unbond(&Nvs, next.identity)?;
            player.forget(&mut devices, Shield)?;
            player.released(Shield, RIGHT);
            assert_eq!(input.disconnect(next.token), None);
        }
        _ => return Err("Unknown input exercise".into()),
    }
    Ok(())
}
