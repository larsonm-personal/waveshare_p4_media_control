//! Drain the bounded vendor FIFO. The review owns the connection until
//! the user approves or cancels the update.
use super::{Tool, connected, wait};
use crate::{
    device::usb::sdk::{media_usb_read, media_usb_send},
    prelude::*,
};
use puck_update::{
    Review, Target, Writer,
    wire::{self, finish_reply},
};

struct Bulk;
impl super::tx::Endpoint for Bulk {
    fn write(&mut self, bytes: &[u8]) -> usize {
        // SAFETY: the synchronous vendor write copies at most the offered slice.
        unsafe { media_usb_send(bytes.as_ptr(), bytes.len()) }
    }
    fn completed(&self) -> u32 {
        super::COMPLETED.load(super::Acquire)
    }
    fn connected(&self) -> bool {
        connected()
    }
    fn now(&self) -> u64 {
        now()
    }
    fn pause(&mut self) {
        wait(1);
    }
}

impl Tool {
    pub fn reply(&mut self, installed: bool, count: usize) {
        let reply = finish_reply(installed, count);
        if let Err(error) = self.storage.send(&mut Bulk, &reply, true, || false) {
            // Installation may already have selected the new slot.
            println!("USB final reply unconfirmed: {error}");
        }
    }
    pub fn receive(
        &mut self,
        writer: &mut Writer<impl Target>,
        cancel: impl Fn() -> bool,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Review> {
        let mut link = Cable {
            replies: &mut self.storage,
            cancel: &cancel,
        };
        wire::receive_upload(&mut link, writer, 120_000, progress)
    }
}

struct Cable<'a> {
    replies: &'a mut super::tx::Replies,
    cancel: &'a dyn Fn() -> bool,
}

impl wire::Bulk for Cable<'_> {
    fn check(&self) -> Result<()> {
        if (self.cancel)() {
            Err("Transfer cancelled".into())
        } else if !connected() {
            Err("Disconnected".into())
        } else {
            Ok(())
        }
    }
    fn now(&self) -> u64 {
        now()
    }
    fn read(&mut self, buffer: &mut [u8]) -> usize {
        // SAFETY: the adapter copies at most the buffer capacity.
        unsafe { media_usb_read(buffer.as_mut_ptr(), buffer.len()) }
    }
    fn pause(&mut self) {
        wait(1);
    }
    fn send(&mut self, reply: &[u8], drain: bool) -> Result<()> {
        self.replies.send(&mut Bulk, reply, drain, self.cancel)
    }
}
