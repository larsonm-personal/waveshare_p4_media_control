use puck_product::{
    device::update::{wire::*, *},
    prelude::*,
};

fn binary(version: &str, build: u8) -> Vec<u8> {
    let mut bytes = vec![0; 9000];
    bytes[0] = 0xe9;
    bytes[12] = 18;
    bytes[15] = 1;
    bytes[17] = 8;
    bytes[28..32].copy_from_slice(&416u32.to_le_bytes());
    bytes[32..36].copy_from_slice(&0xabcd5432u32.to_le_bytes());
    for (i, s) in [
        (48, version),
        (80, "media_puck"),
        (144, "6.1.0"),
        (288, "PCK1"),
        (304, "Board"),
        (336, "profile"),
        (352, "channel"),
        (364, "2026-12-27"),
        (388, "notes"),
    ] {
        bytes[i..i + s.len()].copy_from_slice(s.as_bytes());
    }
    bytes[292] = 1;
    bytes[294] = 160;
    bytes[296] = 3;
    bytes[298] = 1;
    bytes[300] = 1;
    bytes[207] = build;
    bytes
}
#[derive(Default)]
struct Flash {
    image: Vec<u8>,
    selected: bool,
    deny: bool,
    open: bool,
    aborted: usize,
}
impl Target for Flash {
    fn current(&self) -> Result<Identity> {
        Identity::decode(binary("0.2.0", 1)[..PREFIX].try_into().unwrap())
    }
    fn chip(&self) -> (u16, u16) {
        (18, 3)
    }
    fn capacity(&self) -> usize {
        6 * 1024 * 1024
    }
    fn pending(&self) -> bool {
        self.selected
    }
    fn begin(&mut self, _: usize) -> Result<()> {
        assert!(!self.open);
        self.open = true;
        self.image.clear();
        Ok(())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        assert!(self.open);
        self.image.extend_from_slice(bytes);
        Ok(())
    }
    fn verify_and_select(&mut self) -> Result<()> {
        assert!(self.open);
        self.open = false;
        if self.deny {
            return Err("Verification failed".into());
        }
        self.selected = true;
        Ok(())
    }
    fn abort(&mut self) {
        if self.open {
            self.open = false;
            self.aborted += 1;
        }
    }
}
// Build peer traffic independently, including deliberately unknown commands.
fn frame(reply: bool, module: u8, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![b'T', b'O', if reply { 0x11 } else { 0x10 }, module, kind];
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(&crc32fast::hash(&bytes).to_le_bytes());
    bytes
}
fn request(w: &mut Writer<Flash>, u: &mut Upload, op: u8, body: &[u8]) -> Vec<u8> {
    let bytes = frame(false, 0, op, body);
    assert!(u.receive(w, &bytes[..3]).is_empty());
    let mut reply = Vec::new();
    for packet in bytes[3..].chunks(512) {
        assert!(reply.is_empty());
        reply = u.receive(w, packet);
    }
    reply
}
#[test]
fn split_frames_one_local_decision() {
    let image = binary("1.0.1", 2);
    let mut w = Writer::new(Flash::default());
    let mut u = Upload::default();
    assert_eq!(
        request(&mut w, &mut u, 1, &(image.len() as u32).to_le_bytes()),
        frame(true, 0, 5, &0u32.to_le_bytes())
    );
    for data in std::iter::once(&image[..288]).chain(image[288..].chunks(4096)) {
        let reply = request(&mut w, &mut u, 2, data);
        assert_eq!(
            reply,
            frame(true, 0, 5, &(w.received() as u32).to_le_bytes())
        );
        if w.received() < PREFIX {
            assert!(w.target().image.is_empty());
        }
    }
    let bytes = request(&mut w, &mut u, 3, &[]);
    let Packet::Review(body) = decode(&bytes).unwrap().unwrap() else {
        panic!()
    };
    let reply = Json::parse(body).unwrap();
    assert_eq!(reply["source"], "USB tool");
    assert_eq!(reply["kind"], "Update");
    assert_eq!(reply["verification"], "pending");
    assert_eq!(
        reply["sha256"],
        puck_product::device::records::checksum(&image).unwrap()
    );
    assert!(!w.target().selected);
    assert_eq!(w.target().image, image);
    let offer = u.review.unwrap();
    w.install(&offer).unwrap();
    assert!(w.target().selected);
    assert!(w.install(&offer).is_err());
    assert!(w.begin(image.len(), false).is_err());
    assert_eq!(
        finish_reply(true, w.received()),
        frame(true, 0, 5, &9000u32.to_le_bytes())
    );
    for op in [4, 8, 9, 10, 12] {
        let mut u = Upload::default();
        let mut w = Writer::new(Flash::default());
        let bytes = request(&mut w, &mut u, op, &[]);
        assert!(matches!(decode(&bytes), Ok(Some(Packet::Failure(_)))));
        assert!(u.error.is_some() && !w.target().selected);
    }
}
#[test]
fn file_changed_and_verifier_failures() {
    let mut bytes = binary("0.2.0", 2);
    let mut w = Writer::new(Flash::default());
    w.begin(bytes.len(), true).unwrap();
    w.write(&bytes).unwrap();
    let approved = w.complete(Source::Drive).unwrap();
    assert_eq!(approved.file.kind, "Rebuild");
    assert!(w.target().image.is_empty());
    assert!(w.install(&approved).is_err());
    bytes[8888] = 1;
    w.begin(bytes.len(), false).unwrap();
    w.write(&bytes).unwrap();
    w.complete(Source::Drive).unwrap();
    assert!(w.install(&approved).is_err());
    assert!(!w.target().selected);
    let mut w = Writer::new(Flash {
        deny: true,
        ..Default::default()
    });
    w.begin(bytes.len(), false).unwrap();
    w.write(&bytes).unwrap();
    let review = w.complete(Source::Lan).unwrap();
    assert_eq!(w.install(&review).unwrap_err(), "Verification failed");
    assert!(!w.target().selected);
    assert_eq!(check_boot(2499, true, true, true), Boot::Checking);
    assert_eq!(check_boot(2500, true, true, true), Boot::Confirm);
    for (paint, valid, touch) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        assert_eq!(check_boot(8000, paint, valid, touch), Boot::Rollback);
    }
}
#[test]
fn invalid_header_or_packet_never_selects_a_slot() {
    for (index, byte) in [
        (0, 0),
        (12, 0),
        (15, 9),
        (17, 1),
        (29, 0),
        (32, 0),
        (48, b'+'),
        (80, b'x'),
        (207, 1),
        (288, 0),
        (292, 2),
        (296, 4),
        (298, 3),
        (300, 0),
        (304, b'Z'),
        (336, b'Z'),
        (352, b'Z'),
        (364, 0),
        (388, 8),
    ] {
        let mut image = binary("0.1.9", 2);
        image[index] = byte;
        let mut w = Writer::new(Flash::default());
        w.begin(image.len(), false).unwrap();
        assert!(w.write(&image).is_err(), "byte {index}");
        assert!(w.target().image.is_empty());
    }
    let mut bytes = frame(false, 0, 2, &[1, 2, 3]);
    *bytes.last_mut().unwrap() ^= 1;
    let mut u = Upload::default();
    let mut w = Writer::new(Flash::default());
    u.receive(&mut w, &bytes);
    assert_eq!(u.error.as_deref(), Some("USB frame rejected"));
    let mut u = Upload::default();
    let packet = frame(false, 0, 1, &500u32.to_le_bytes());
    u.receive(&mut w, &[packet.clone(), packet].concat());
    assert_eq!(u.error.as_deref(), Some("USB frame rejected"));
    assert!(w.begin(PREFIX - 1, false).is_err());
    assert!(w.begin(6 * 1024 * 1024 + 1, false).is_err());
    w.begin(PREFIX, false).unwrap();
    assert!(w.write(&binary("0.1.9", 2)).is_err());
    w.begin(8192, false).unwrap();
    w.write(&binary("0.1.9", 2)[..PREFIX]).unwrap();
    assert!(w.complete(Source::Lan).is_err());
    assert!(!w.target().selected);
}

#[test]
fn interrupted_and_wrong_length_writes_leave_the_slot_reusable() {
    let image = binary("1.2.0", 2);
    let mut w = Writer::new(Flash::default());
    w.begin(image.len(), false).unwrap();
    w.write(&image[..4096]).unwrap();
    assert!(w.begin(image.len(), false).is_err());
    w.abort();
    assert_eq!(w.target().aborted, 1);
    assert!(!w.target().selected);
    w.begin(image.len() + 16, false).unwrap();
    w.write(&image).unwrap();
    assert_eq!(w.complete(Source::Lan).err().unwrap(), "Length mismatch");
    assert_eq!(w.target().aborted, 2);
    assert!(!w.target().selected);
    w.begin(image.len() - 1, false).unwrap();
    w.write(&image[..4096]).unwrap();
    assert_eq!(w.write(&image[4096..]).unwrap_err(), "Length mismatch");
    assert_eq!(w.target().aborted, 3);
    assert!(!w.target().selected);

    w.begin(image.len(), false).unwrap();
    for chunk in image.chunks(PREFIX - 1) {
        w.write(chunk).unwrap();
    }
    let offer = w.complete(Source::Usb).unwrap();
    assert_eq!(w.target().image, image);
    assert!(!w.target().selected);
    w.install(&offer).unwrap();
    assert!(w.target().selected);
    assert_eq!(w.target().aborted, 3);
}
