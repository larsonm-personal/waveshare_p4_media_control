//! Both test PCs use the production streaming receiver. The in-app PC
//! fragments its frames. The external USB test uses a raw UART cable.
use super::{
    host::{Card, Selection},
    *,
};
use crate::{
    device::update::wire::{self, Packet, Upload},
    platform::task,
};
use std::fmt::Write;

fn exchange(
    device: &mut Upload,
    work: &mut Work,
    frame: &[u8],
    count: usize,
) -> Result<Option<String>> {
    // Split the header, then send normal bulk packets.
    let mut response = Vec::new();
    for data in std::iter::once(&frame[..3]).chain(frame[3..].chunks(512)) {
        response = device.receive(&mut work.writer, data);
        if !response.is_empty() {
            break;
        }
    }
    if let Some(error) = device.error.take() {
        return Err(error);
    }
    match wire::decode(&response)? {
        Some(Packet::Review(payload)) => {
            let body = std::str::from_utf8(payload).map_err(|_| "No USB reply")?;
            println!("OTA USB review received, FINISH pending");
            Ok(Some(body.into()))
        }
        Some(Packet::Progress(n)) if n as usize == count => Ok(None),
        Some(_) => Err("USB count mismatch".into()),
        None => Err("No USB reply".into()),
    }
}

pub fn send(
    work: &mut Work,
    session: &Session,
    card: &mut Card,
    file: &Selection,
    preview: &mut String,
) -> Result<Screen> {
    let mut device = Upload::default();
    let size = if file.declared == 0 {
        file.size
    } else {
        file.declared
    };
    exchange(&mut device, work, &Packet::Begin(size as u32).encode(), 0)?;
    let mut buf = [0; 4096];
    while card.sent() < file.size {
        let offset = card.sent();
        let n = card.next(&mut buf).map_err(|_| "USB disconnected")?;
        let start = if offset == 0 && n > 288 {
            exchange(&mut device, work, &Packet::Data(&buf[..288]).encode(), 288)?;
            288
        } else {
            0
        };
        let mut frame = Packet::Data(&buf[start..n]).encode();
        if file.fault == "packet" && offset == 4096 {
            *frame.last_mut().unwrap() ^= 1;
        }
        exchange(&mut device, work, &frame, card.sent())?;
        session.progress(card.sent(), file.size)?;
    }
    *preview = exchange(&mut device, work, &Packet::Finish.encode(), card.sent())?
        .ok_or("No USB reply")?;
    let lost = file.fault == "finish";
    let length = file.size;
    work.finish = Some(Box::new(move |installed, count| {
        if installed && lost {
            println!("OTA USB FINISH lost");
            return;
        }
        let reply = wire::finish_reply(installed, count);
        match wire::decode(&reply) {
            Ok(Some(Packet::Progress(n))) if installed && n as usize == length => {
                println!("OTA USB FINISH OK")
            }
            Ok(Some(Packet::Failure(_))) if !installed => println!("OTA USB FINISH rejected"),
            _ => println!("OTA USB FINISH invalid"),
        }
    }));
    session.state().review = device.review.map(Arc::new);
    Ok(Screen::Review)
}

fn send_bulk(data: &[u8]) {
    let mut out = String::with_capacity(2 * data.len());
    for b in data {
        write!(out, "{b:02x}").unwrap();
    }
    println!("OTA bulk {out}");
}
pub fn cable(work: &mut Work, session: &Session) -> Result<Screen> {
    let mut upload = Upload::default();
    let mut last = now();
    let mut buf = [0; 512];
    println!("OTA bulk ready");
    while !session.cancelled() {
        // SAFETY: The text console pauses while this worker owns UART0.
        let n = unsafe { sdk::media_bulk_read(buf.as_mut_ptr(), buf.len()) };
        if n == 0 {
            if now() - last > 5000 {
                return Err("USB link timed out".into());
            }
            task::pause(1);
            continue;
        }
        last = now();
        let reply = upload.receive(&mut work.writer, &buf[..n]);
        if reply.is_empty() {
            continue;
        }
        send_bulk(&reply);
        if let Some(error) = upload.error.take() {
            return Err(error);
        }
        if let Some(review) = upload.review.take() {
            work.finish = Some(Box::new(|ok, n| send_bulk(&wire::finish_reply(ok, n))));
            session.state().review = Some(Arc::new(review));
            return Ok(Screen::Review);
        }
        session.progress(work.writer.received(), upload.length)?;
    }
    Err("Transfer cancelled".into())
}
