use super::*;

#[test]
fn approval_waiting_in_the_display_queue_cannot_beat_expiry() {
    let session = Session::default();
    let mut panel = Panel::default();
    session.show(Screen::Menu);
    session.enter(Source::Drive).unwrap();
    session.state().edits = Some(Arc::new(Changes::Settings("New buttons".into())));
    session.show(Screen::WheelReview);
    assert_eq!(panel.tick(&session.state(), 51, true), None);
    assert_eq!(
        panel.press(&session, Action::Approve, 120_050, true),
        Some(Command::Apply)
    );
    let expired = Some(Command::Stop(Some("Review expired")));
    for now in [120_051, 120_052] {
        assert_eq!(panel.press(&session, Action::Approve, now, true), expired);
        assert_eq!(panel.tick(&session.state(), now, true), expired);
    }
    session.show(Screen::WifiReview);
    assert_eq!(panel.press(&session, Action::Approve, 120_053, true), None);
    assert_eq!(panel.tick(&session.state(), 120_054, true), None);
    assert_eq!(
        panel.press(&session, Action::Approve, 120_055, true),
        Some(Command::Apply)
    );
    assert_eq!(
        panel.press(&session, Action::Approve, 240_054, true),
        expired
    );
}

#[test]
fn usb_disconnect_and_expiry_take_precedence_over_install() {
    use puck_update::{Change, Offer, PREFIX};
    let mut data = [0; PREFIX];
    data[32..36].copy_from_slice(&0xabcd5432u32.to_le_bytes());
    data[288..296].copy_from_slice(b"PCK1\x01\x00\xa0\x00");
    data[364] = b'1';
    let current = Identity::decode(&data).unwrap();
    for source in [Source::Drive, Source::Usb] {
        let session = Session::default();
        let mut panel = Panel::default();
        session.show(Screen::Menu);
        session.enter(source).unwrap();
        session.state().review = Some(Arc::new(Review {
            source,
            current: current.clone(),
            file: Offer {
                image: current.clone(),
                length: PREFIX,
                digest: [0; 32],
                kind: Change::Update,
            },
        }));
        session.show(Screen::Review);
        assert_eq!(panel.tick(&session.state(), 5, true), None);
        let install = Some(Command::Install);
        let detached = Some(Command::Stop(Some("Disconnected")));
        let expired = Some(Command::Stop(Some("Review expired")));
        if source == Source::Usb {
            assert_eq!(panel.press(&session, Action::Approve, 6, false), detached);
            assert_eq!(panel.tick(&session.state(), 6, false), detached);
        } else {
            // Explorer already ejected the drive. Local review needs no cable.
            assert_eq!(panel.press(&session, Action::Approve, 6, false), install);
        }
        panel.turn(1);
        assert_eq!(panel.press(&session, Action::Approve, 120_000, true), None);
        panel.turn(-1);
        assert_eq!(
            panel.press(&session, Action::Approve, 120_004, true),
            install
        );
        assert_eq!(
            panel.press(&session, Action::Approve, 120_005, true),
            expired
        );
        assert_eq!(panel.tick(&session.state(), 120_005, true), expired);
    }
}
