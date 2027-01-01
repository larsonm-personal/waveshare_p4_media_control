//! The cable owns one upload until a complete comparison has been sent.
use super::{Result, Review, Target, Upload, Writer};

/// One exclusive session. Reads are nonblocking. Check reports local
/// cancellation or detach, including changes during an SDK call.
pub trait Bulk {
    fn now(&self) -> u64;
    fn check(&self) -> Result<()>;
    fn read(&mut self, buffer: &mut [u8]) -> usize;
    fn pause(&mut self);
    /// A rejection must drain before the caller closes the transport.
    fn send(&mut self, reply: &[u8], drain: bool) -> Result<()>;
}

/// Wait up to initial_ms for the first byte and five seconds between
/// fragments. Flash work and backpressure on replies have their own timing.
/// The caller retains a staged writer only on a successful review.
pub fn receive_upload(
    link: &mut impl Bulk,
    writer: &mut Writer<impl Target>,
    initial_ms: u64,
    mut progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Review> {
    let result = receive(link, writer, initial_ms, &mut progress);
    if result.is_err() {
        writer.abort();
    }
    result
}

fn receive(
    link: &mut impl Bulk,
    writer: &mut Writer<impl Target>,
    initial_ms: u64,
    progress: &mut impl FnMut(usize, usize) -> Result<()>,
) -> Result<Review> {
    let mut input = Upload::default();
    let mut buf = [0; 512];
    let mut deadline = link.now().saturating_add(initial_ms);
    loop {
        link.check()?;
        let n = link.read(&mut buf);
        // A disconnect can race the read of the last fragment. Do not
        // let buffered bytes restart a deadline that has already expired.
        link.check()?;
        if link.now() >= deadline {
            return Err("USB link timed out".into());
        }
        if n == 0 {
            link.pause();
            continue;
        }
        let reply = input.receive(writer, buf.get(..n).ok_or("USB count mismatch")?);
        if !reply.is_empty() {
            link.check()?;
            link.send(&reply, input.error().is_some())?;
            link.check()?;
            let Some(length) = input.pending() else {
                return input.into_review();
            };
            progress(writer.received(), length)?;
        }
        deadline = link.now().saturating_add(5000);
    }
}
