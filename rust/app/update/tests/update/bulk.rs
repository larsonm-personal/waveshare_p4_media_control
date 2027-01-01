//! Exercise the board's receive loop with a simulated clock and flash.
use super::*;
use std::{cell::Cell, collections::VecDeque, rc::Rc};

#[derive(Default)]
struct Cable {
    time: u64,
    packets: VecDeque<Vec<u8>>,
    replies: Vec<Vec<u8>>,
    detached: Rc<Cell<bool>>,
    detach_on_read: Option<usize>,
    detach_on_review: bool,
    reads: usize,
    delay: Option<(usize, u64)>,
}

impl Cable {
    fn upload() -> Self {
        let image = binary("1.1.0", 2);
        let mut packets = VecDeque::new();
        let begin = Packet::Begin(image.len() as u32).encode();
        packets.push_back(begin[..3].to_vec());
        packets.push_back(begin[3..].to_vec());
        for part in image.chunks(4096) {
            let frame = Packet::Data(part).encode();
            packets.extend(frame.chunks(512).map(<[u8]>::to_vec));
        }
        packets.push_back(Packet::Finish.encode());
        Self {
            packets,
            ..Default::default()
        }
    }
}

impl Bulk for Cable {
    fn now(&self) -> u64 {
        self.time
    }
    fn check(&self) -> Result<()> {
        if self.detached.get() {
            Err("Disconnected".into())
        } else {
            Ok(())
        }
    }
    fn read(&mut self, buffer: &mut [u8]) -> usize {
        self.reads += 1;
        if self.detach_on_read == Some(self.reads) {
            self.detached.set(true);
        }
        if let Some((read, delay)) = self.delay
            && read == self.reads
        {
            self.time += delay;
        }
        let Some(bytes) = self.packets.pop_front() else {
            return 0;
        };
        buffer[..bytes.len()].copy_from_slice(&bytes);
        bytes.len()
    }
    fn pause(&mut self) {
        self.time += 1_000;
    }
    fn send(&mut self, reply: &[u8], drain: bool) -> Result<()> {
        self.check()?;
        let packet = decode(reply)?.unwrap();
        assert_eq!(drain, matches!(packet, Packet::Failure(_)));
        if self.detach_on_review && matches!(packet, Packet::Review(_)) {
            self.detached.set(true);
        }
        self.time += 400;
        self.replies.push(reply.to_vec());
        Ok(())
    }
}

fn retry(writer: &mut Writer<Flash>) {
    assert!(!writer.target().open && !writer.target().selected);
    let mut cable = Cable::upload();
    let mut counts = Vec::new();
    let review = receive_upload(&mut cable, writer, 120_000, |n, total| {
        counts.push((n, total));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        counts,
        [(0, 9000), (4096, 9000), (8192, 9000), (9000, 9000)]
    );
    assert_eq!(cable.replies.len(), 5);
    assert_eq!(review.source, Source::Usb);
    assert!(!writer.target().selected);
    writer.install(&review).unwrap();
    assert!(writer.target().selected);
}

#[test]
fn unplug_as_a_data_frame_arrives_does_not_start_flash() {
    let mut cable = Cable::upload();
    // Two BEGIN fragments, then nine fragments of the first DATA frame.
    cable.detach_on_read = Some(11);
    let mut writer = Writer::new(Flash::default());
    let err = receive_upload(&mut cable, &mut writer, 120_000, |_, _| Ok(())).unwrap_err();
    assert_eq!(err, "Disconnected");
    assert!(writer.target().image.is_empty());
    retry(&mut writer);
}

#[test]
fn disconnect_during_flash_or_the_comparison_never_hands_off_a_review() {
    for during_write in [true, false] {
        let mut cable = Cable::upload();
        cable.detach_on_review = !during_write;
        let mut writer = Writer::new(Flash {
            detach_on_write: during_write.then(|| cable.detached.clone()),
            ..Default::default()
        });
        let err = receive_upload(&mut cable, &mut writer, 120_000, |_, _| Ok(())).unwrap_err();
        assert_eq!(err, "Disconnected");
        assert_eq!(writer.target().aborted, 1);
        assert_eq!(cable.replies.len(), if during_write { 1 } else { 5 });
        retry(&mut writer);
    }
}

#[test]
fn a_silent_cable_and_a_local_cancel_release_the_flash_writer() {
    for cancel in [false, true] {
        let mut cable = Cable::upload();
        cable.packets.truncate(11);
        let mut writer = Writer::new(Flash::default());
        let err = receive_upload(&mut cable, &mut writer, 120_000, |n, _| {
            if cancel && n > 0 {
                return Err("Transfer cancelled".into());
            }
            Ok(())
        })
        .unwrap_err();
        if cancel {
            assert_eq!(err, "Transfer cancelled");
            assert_eq!(cable.time, 800);
        } else {
            assert_eq!(err, "USB link timed out");
            assert_eq!(cable.time, 800 + 5_000);
        }
        assert_eq!(writer.target().aborted, 1);
        retry(&mut writer);
    }
}

#[test]
fn a_slow_reply_does_not_consume_the_hosts_next_read_window() {
    let mut cable = Cable::upload();
    cable.delay = Some((12, 4_999));
    let mut writer = Writer::new(Flash::default());
    let review = receive_upload(&mut cable, &mut writer, 120_000, |_, _| Ok(())).unwrap();
    assert_eq!(review.file.length, 9000);
    assert!(!writer.target().selected);
}

#[test]
fn late_bytes_cannot_restart_the_first_or_inter_packet_deadline() {
    for delay in [(1, 120_000), (2, 5_000), (12, 5_001)] {
        let mut cable = Cable::upload();
        cable.delay = Some(delay);
        let mut writer = Writer::new(Flash::default());
        let err = receive_upload(&mut cable, &mut writer, 120_000, |_, _| Ok(())).unwrap_err();
        assert_eq!(err, "USB link timed out");
        assert_eq!(cable.reads, delay.0);
        retry(&mut writer);
    }
}
