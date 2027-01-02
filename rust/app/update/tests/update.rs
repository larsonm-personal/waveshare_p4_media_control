#[path = "update/bulk.rs"]
mod bulk;
use puck_update::{wire::*, *};
use sha2::Digest as _;
struct Digest(sha2::Sha256);
impl ImageDigest for Digest {
    fn new() -> Result<Self> {
        Ok(Self(Default::default()))
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.0.update(bytes);
        Ok(())
    }
    fn snapshot(&self) -> Result<[u8; 32]> {
        Ok(self.0.clone().finalize().into())
    }
    fn finish(self) -> Result<[u8; 32]> {
        Ok(self.0.finalize().into())
    }
}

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
    detach_on_write: Option<std::rc::Rc<std::cell::Cell<bool>>>,
}
impl Target for Flash {
    type Digest = Digest;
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
        if let Some(unplug) = self.detach_on_write.take() {
            unplug.set(true);
        }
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
    let reply: serde_json::Value = serde_json::from_slice(body).unwrap();
    assert_eq!(reply["source"], "USB tool");
    assert_eq!(reply["kind"], "Update");
    assert_eq!(reply["verification"], "pending");
    assert_eq!(
        reply["sha256"],
        format!("{:x}", sha2::Sha256::digest(&image))
    );
    assert!(!w.target().selected);
    assert_eq!(w.target().image, image);
    let offer = u.into_review().unwrap();
    w.install(&offer).unwrap();
    assert!(w.target().selected);
    assert!(w.install(&offer).is_err());
    assert!(w.begin(image.len(), Source::Lan).is_err());
    assert_eq!(
        finish_reply(true, w.received()),
        frame(true, 0, 5, &9000u32.to_le_bytes())
    );
    for op in [4, 8, 9, 10, 12] {
        let mut u = Upload::default();
        let mut w = Writer::new(Flash::default());
        let bytes = request(&mut w, &mut u, op, &[]);
        assert!(matches!(decode(&bytes), Ok(Some(Packet::Failure(_)))));
        assert!(u.error().is_some() && !w.target().selected);
    }
}
#[test]
fn file_changed_and_verifier_failures() {
    let mut bytes = binary("0.2.0", 2);
    let mut w = Writer::new(Flash::default());
    w.preview(bytes.len()).unwrap();
    w.write(&bytes).unwrap();
    let approved = w.complete().unwrap();
    assert_eq!(approved.file.kind, Change::Rebuild);
    assert!(w.target().image.is_empty());
    assert!(w.install(&approved).is_err());
    bytes[8888] = 1;
    w.begin(bytes.len(), Source::Drive).unwrap();
    w.write(&bytes).unwrap();
    w.complete().unwrap();
    assert!(w.install(&approved).is_err());
    assert!(!w.target().selected);
    let mut w = Writer::new(Flash {
        deny: true,
        ..Default::default()
    });
    w.begin(bytes.len(), Source::Lan).unwrap();
    w.write(&bytes).unwrap();
    let review = w.complete().unwrap();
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
        w.begin(image.len(), Source::Lan).unwrap();
        assert!(w.write(&image).is_err(), "byte {index}");
        assert!(w.target().image.is_empty());
    }
    let mut bytes = frame(false, 0, 2, &[1, 2, 3]);
    *bytes.last_mut().unwrap() ^= 1;
    let mut u = Upload::default();
    let mut w = Writer::new(Flash::default());
    u.receive(&mut w, &bytes);
    assert_eq!(u.error(), Some("USB frame rejected"));
    let mut u = Upload::default();
    let packet = frame(false, 0, 1, &500u32.to_le_bytes());
    u.receive(&mut w, &[packet.clone(), packet].concat());
    assert_eq!(u.error(), Some("USB frame rejected"));
    assert!(w.begin(PREFIX - 1, Source::Lan).is_err());
    assert!(w.begin(6 * 1024 * 1024 + 1, Source::Lan).is_err());
    w.begin(PREFIX, Source::Lan).unwrap();
    assert!(w.write(&binary("0.1.9", 2)).is_err());
    w.begin(8192, Source::Lan).unwrap();
    w.write(&binary("0.1.9", 2)[..PREFIX]).unwrap();
    assert!(w.complete().is_err());
    assert!(!w.target().selected);
}

#[test]
fn interrupted_and_wrong_length_writes_leave_the_slot_reusable() {
    let image = binary("1.2.0", 2);
    let mut w = Writer::new(Flash::default());
    w.begin(image.len(), Source::Lan).unwrap();
    w.write(&image[..4096]).unwrap();
    assert!(w.begin(image.len(), Source::Lan).is_err());
    w.abort();
    assert_eq!(w.target().aborted, 1);
    assert!(!w.target().selected);
    w.begin(image.len() + 16, Source::Lan).unwrap();
    w.write(&image).unwrap();
    assert_eq!(w.complete().err().unwrap(), "Length mismatch");
    assert_eq!(w.target().aborted, 2);
    assert!(!w.target().selected);
    w.begin(image.len() - 1, Source::Lan).unwrap();
    w.write(&image[..4096]).unwrap();
    assert_eq!(w.write(&image[4096..]).unwrap_err(), "Length mismatch");
    assert_eq!(w.target().aborted, 3);
    assert!(!w.target().selected);

    w.begin(image.len(), Source::Usb).unwrap();
    for chunk in image.chunks(PREFIX - 1) {
        w.write(chunk).unwrap();
    }
    let offer = w.complete().unwrap();
    assert_eq!(w.target().image, image);
    assert!(!w.target().selected);
    w.install(&offer).unwrap();
    assert!(w.target().selected);
    assert_eq!(w.target().aborted, 3);
}

#[test]
fn matching_bytes_from_another_source_do_not_reuse_a_review() {
    let image = binary("1.1.0", 2);
    let mut writer = Writer::new(Flash::default());
    writer.preview(image.len()).unwrap();
    writer.write(&image).unwrap();
    let approved = writer.complete().unwrap();
    assert_eq!(approved.source, Source::Drive);
    writer.begin(image.len(), Source::Lan).unwrap();
    writer.write(&image).unwrap();
    let actual = writer.complete().unwrap();
    assert_eq!(actual.file.digest, approved.file.digest);
    assert_eq!(actual.source, Source::Lan);
    assert!(writer.install(&approved).is_err());
    assert!(!writer.target().selected);
    assert_eq!(writer.target().aborted, 1);
}

// Synthetic application followed by one ESP-IDF signature sector. The
// mock target handles verification separately from the drive format check.
fn drive_image() -> Vec<u8> {
    let mut bytes = binary("1.1.0", 2);
    bytes.resize(3 * 4096, 0);
    bytes.resize(4 * 4096, 0xff);
    update_trailer(&mut bytes);
    bytes
}

fn update_trailer(image: &mut [u8]) {
    let (payload, sector) = image.split_at_mut(3 * 4096);
    sector[..4].copy_from_slice(&[0xe7, 2, 0, 0]);
    sector[4..36].copy_from_slice(&sha2::Sha256::digest(payload));
    sector[36..1196].fill(0x55);
    let crc = crc32fast::hash(&sector[..1196]);
    sector[1196..1200].copy_from_slice(&crc.to_le_bytes());
    sector[1200..1216].fill(0);
}

#[test]
fn a_release_header_alone_cannot_offer_an_interrupted_copy() {
    use std::fs;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("partial-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("update.bin");
    let image = drive_image();
    let mut writer = Writer::new(Flash::default());
    for size in [PREFIX, 4096, 8192, image.len() - 4096, image.len() - 1] {
        fs::write(&path, &image[..size]).unwrap();
        assert_eq!(
            writer.inspect_drive(&dir, |_, _| Ok(())).unwrap_err(),
            "Incomplete file",
            "size {size}"
        );
    }
    // A failed overwrite may leave valid file length, old payload sectors
    // or a complete previous trailer. Also exercise both padding regions.
    let trailer = image.len() - 4096;
    for offset in [
        PREFIX + 1,
        8192,
        trailer,
        trailer + 1,
        trailer + 36,
        trailer + 1196,
        trailer + 1200,
        image.len() - 1,
    ] {
        let mut damaged = image.clone();
        damaged[offset] ^= 1;
        fs::write(&path, damaged).unwrap();
        assert_eq!(
            writer.inspect_drive(&dir, |_, _| Ok(())).unwrap_err(),
            "Incomplete file"
        );
    }
    fs::write(&path, &image).unwrap();
    // EOF must agree with the original directory entry even when the
    // file grows just as the last complete sector has been read.
    let result = writer.inspect_drive(&dir, |n, total| {
        if n == total {
            use std::io::Write;
            fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap()
                .write_all(&[0])
                .unwrap();
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err(), "File changed");
    fs::write(&path, &image).unwrap();
    let review = writer.inspect_drive(&dir, |_, _| Ok(())).unwrap().unwrap();
    assert_eq!(review.file.length, image.len());
    assert!(writer.target().image.is_empty());
    assert_eq!(writer.target().aborted, 0);
    let mut changed = image;
    *changed.last_mut().unwrap() = 0;
    fs::write(&path, changed).unwrap();
    assert_eq!(
        writer
            .stage_drive(&dir, &review, |_, _| Ok(()))
            .unwrap_err(),
        "File changed"
    );
    assert_eq!(writer.target().aborted, 1);
    assert!(!writer.target().open && !writer.target().selected);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn stick_preview_expires_even_when_the_mount_path_is_reused() {
    use puck_update::stick::StickMount;
    use std::fs;

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("stick-{}", std::process::id()));
    let path = dir.join("update.bin");
    let running = Flash::default().current().unwrap();
    let progress = |_, _| Ok(());
    let mut image = drive_image();
    fs::create_dir_all(&dir).unwrap();
    fs::write(&path, &image).unwrap();

    // A late request must not touch the replacement, even if it is readable.
    let stale = StickMount::new(&dir);
    stale.remove();
    let result = stale.preview::<Digest>(running.clone(), 3, |_, _| panic!("read after removal"));
    assert!(matches!(result, Err(e) if e == "Stick removed"));

    for cutoff in (4096..=image.len()).step_by(4096) {
        let mount = StickMount::new(&dir);
        let mut last = 0;
        let result = mount.preview::<Digest>(running.clone(), 3, |n, _| {
            last = n;
            if n == cutoff {
                mount.remove();
            }
            Ok(())
        });
        assert!(matches!(result, Err(e) if e == "Stick removed"));
        assert_eq!(last, cutoff);
    }

    // A cancelled request can be retried on the same stick.
    let first = StickMount::new(&dir);
    let cancelled = first.preview::<Digest>(running.clone(), 3, |_, _| Err("Cancelled".into()));
    assert!(matches!(cancelled, Err(e) if e == "Cancelled"));
    let old = first
        .preview::<Digest>(running.clone(), 3, progress)
        .unwrap();
    let original = old.describe().unwrap();
    first.remove();
    assert_eq!(old.describe().unwrap_err(), "Stick removed");

    image[PREFIX + 1] ^= 1;
    update_trailer(&mut image);
    fs::write(&path, &image).unwrap();
    let second = StickMount::new(&dir);
    let new = second.preview::<Digest>(running, 3, progress).unwrap();
    let replacement = new.describe().unwrap();
    assert_eq!(original["bytes"], replacement["bytes"]);
    assert_ne!(original["sha256"], replacement["sha256"]);
    assert_eq!(
        replacement["sha256"],
        format!("{:x}", sha2::Sha256::digest(&image))
    );
    assert_eq!(replacement["verification"], "pending");
    assert_eq!(old.describe().unwrap_err(), "Stick removed");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn removable_preview_never_opens_a_flash_writer() {
    use std::fs;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("removable-{}", std::process::id()));
    let path = dir.join("update.bin");
    let image = drive_image();
    let previous = binary("0.1.0", 3);
    let mut reader = Writer::new(Flash {
        image: previous.clone(),
        ..Default::default()
    });
    let progress = |_, _| Ok(());
    // The mount path is absent before insertion and after removal.
    assert!(reader.inspect_drive(&dir, progress).is_err());
    fs::create_dir(&dir).unwrap();
    fs::write(&path, &image).unwrap();
    // Simulate a host disconnect notification at each read boundary,
    // including the last chunk before a review can be published.
    for cutoff in [1, 4097, image.len()] {
        let result = reader.inspect_drive(&dir, |n, _| {
            if n >= cutoff {
                return Err("Removed".into());
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err(), "Removed");
    }
    let review = reader.inspect_drive(&dir, progress).unwrap().unwrap();
    assert_eq!(
        review.file.digest,
        <[u8; 32]>::from(sha2::Sha256::digest(&image))
    );
    fs::remove_file(path).unwrap();
    fs::remove_dir(&dir).unwrap();
    assert!(reader.inspect_drive(&dir, progress).is_err());
    // Preview alone must not leave an installable receipt.
    assert!(reader.install(&review).is_err());
    let flash = reader.target();
    assert_eq!(flash.image, previous);
    assert!(!flash.open && !flash.selected);
    assert_eq!(flash.aborted, 0);
}

#[test]
fn drive_approval_requires_the_original_uninterrupted_file() {
    use std::fs;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("drive-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut writer = Writer::new(Flash::default());
    let progress = |_, _| Ok(());
    let image = drive_image();
    fs::write(dir.join(".ignored.bin"), &image).unwrap();
    assert!(writer.inspect_drive(&dir, progress).unwrap().is_none());
    let path = dir.join("puck.BIN");
    fs::write(&path, &image).unwrap();
    let approved = writer.inspect_drive(&dir, progress).unwrap().unwrap();
    assert!(writer.target().image.is_empty());

    let second = dir.join("other.bin");
    fs::write(&second, &image).unwrap();
    assert!(writer.inspect_drive(&dir, progress).is_err());
    assert!(writer.stage_drive(&dir, &approved, progress).is_err());
    fs::remove_file(second).unwrap();
    fs::remove_file(&path).unwrap();
    assert!(writer.stage_drive(&dir, &approved, progress).is_err());
    fs::write(&path, &image[..image.len() - 1]).unwrap();
    assert_eq!(
        writer.stage_drive(&dir, &approved, progress).unwrap_err(),
        "File changed"
    );
    assert!(writer.target().image.is_empty());
    assert!(!writer.target().open);
    assert_eq!(writer.target().aborted, 0);
    let mut changed = image.clone();
    changed[PREFIX + 9] ^= 1;
    fs::write(&path, &changed).unwrap();
    assert_eq!(
        writer.stage_drive(&dir, &approved, progress).unwrap_err(),
        "File changed"
    );
    assert_eq!(writer.target().aborted, 1);
    assert!(!writer.target().selected);
    // Even a consistent replacement with the same build metadata cannot
    // inherit approval for the original bytes.
    update_trailer(&mut changed);
    fs::write(&path, &changed).unwrap();
    assert_eq!(
        writer.stage_drive(&dir, &approved, progress).unwrap_err(),
        "File changed"
    );
    assert_eq!(writer.target().aborted, 2);
    assert!(!writer.target().selected);
    fs::write(&path, &image).unwrap();
    assert_eq!(
        writer
            .stage_drive(&dir, &approved, |_, _| Err("Cancelled".into()))
            .unwrap_err(),
        "Cancelled"
    );
    assert_eq!(writer.target().aborted, 3);
    assert!(!writer.target().selected);
    writer.stage_drive(&dir, &approved, progress).unwrap();
    assert!(!writer.target().selected);
    writer.install(&approved).unwrap();
    assert!(writer.target().selected);
    assert_eq!(writer.target().image, image);
    fs::remove_file(path).unwrap();
    fs::remove_file(dir.join(".ignored.bin")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn a_closed_usb_upload_cannot_reopen_or_leave_an_installable_review() {
    let image = binary("0.1.1", 2);
    let mut writer = Writer::new(Flash::default());
    let mut upload = Upload::default();
    assert_eq!(upload.pending(), Some(0));
    request(
        &mut writer,
        &mut upload,
        1,
        &(image.len() as u32).to_le_bytes(),
    );
    assert_eq!(upload.pending(), Some(image.len()));
    for chunk in image.chunks(4096) {
        request(&mut writer, &mut upload, 2, chunk);
    }
    request(&mut writer, &mut upload, 3, &[]);
    assert_eq!(upload.pending(), None);
    assert!(upload.error().is_none());
    let reply = upload.receive(&mut writer, &Packet::Cancel.encode());
    assert!(matches!(decode(&reply), Ok(Some(Packet::Failure(_)))));
    assert!(upload.into_review().is_err());
    assert_eq!(writer.target().aborted, 1);
    assert!(!writer.target().selected);
}
