use ir_records::{Button, Capture, CaptureId, Carrier, Repeat, Waveform};

fn main() -> Result<(), ir_records::Error> {
    // Fictional receiver data, including a second burst and terminal idle.
    let raw = [800, -400, 400, -40_000, 800, -400, 400, -60_000];
    let press = Capture {
        waveform: Waveform::new(&raw, 8)?,
        carrier: Carrier::Unknown,
        id: Some(CaptureId::new(12, 3)?),
        repeat: Repeat::NotFlagged,
    };
    let id = press.distinct_id(&[])?;
    assert!(press.distinct_id(&[id]).is_err());
    let button = Button::Learned(press);
    let wave = button.waveform();
    assert_eq!(wave.segments(None)?.count(), 1);
    assert_eq!(wave.segments(Some(40_000))?.count(), 2);
    assert_eq!(wave.terminal_idle_us(), Some(60_000));
    assert_eq!(button.carrier(), Carrier::Unknown);
    Ok(())
}
