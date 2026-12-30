//! Drain the bounded vendor FIFO. The review owns the connection until
//! the user approves or cancels the update.
use super::{Tool, connected, wait};
use crate::{
    device::usb::sdk::{media_usb_read, media_usb_send},
    prelude::*,
};
use puck_update::{
    Review, Target, Writer,
    wire::{Upload, finish_reply},
};

impl Tool {
    fn send(&self, reply: &[u8]) -> Result<()> {
        let mut bytes = reply;
        let start = now();
        while !bytes.is_empty() {
            if !connected() || now().saturating_sub(start) > 5000 {
                return Err("Disconnected".into());
            }
            // SAFETY: the synchronous vendor write reads at most the offered slice.
            let n = unsafe { media_usb_send(bytes.as_ptr(), bytes.len()) };
            if n == 0 {
                wait(1);
            } else {
                bytes = bytes.get(n..).ok_or("USB count mismatch")?;
            }
        }
        Ok(())
    }
    pub fn reply(&self, installed: bool, count: usize) {
        if self.send(&finish_reply(installed, count)).is_ok() {
            wait(100);
        }
    }
    pub fn receive(
        &self,
        writer: &mut Writer<impl Target>,
        cancel: impl Fn() -> bool,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Review> {
        let mut input = Upload::default();
        let mut buf = [0; 512];
        let mut last = now();
        let mut timeout = 120000;
        while connected() && !cancel() {
            // SAFETY: the adapter copies at most the buffer capacity.
            let n = unsafe { media_usb_read(buf.as_mut_ptr(), buf.len()) };
            if n == 0 {
                if now().saturating_sub(last) > timeout {
                    return Err("USB link timed out".into());
                }
                wait(1);
                continue;
            }
            last = now();
            timeout = 5000;
            let reply = input.receive(writer, buf.get(..n).ok_or("USB count mismatch")?);
            self.send(&reply)?;
            let Some(length) = input.pending() else {
                return input.into_review();
            };
            progress(writer.received(), length)?;
        }
        Err(if cancel() {
            "Transfer cancelled"
        } else {
            "Disconnected"
        }
        .into())
    }
}
