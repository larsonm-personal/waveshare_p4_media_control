//! A virtual PC supplies bytes through the SDMMC peripheral. It has no
//! access to the firmware's update partitions or to local approval.
use super::*;
use puck_profiles::Secret;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum File {
    App,
    Wifi,
    Settings,
}
pub struct Selection {
    pub file: File,
    pub size: usize,
    pub declared: usize,
    pub fault: String,
}
impl Selection {
    pub fn parse(line: &str, source: Source) -> Option<Self> {
        let mut words = line.split_ascii_whitespace();
        let file = match words.next()? {
            "file" => File::App,
            "edit" if source == Source::Drive => File::Wifi,
            "docs" if source == Source::Drive => File::Settings,
            _ => return None,
        };
        let size = words.next()?.parse().ok()?;
        let declared = words.next()?.parse().ok()?;
        let fault = words.next()?.to_owned();
        Some(Self {
            file,
            size,
            declared,
            fault,
        })
    }
}
static MOUNTED: AtomicBool = AtomicBool::new(false);
pub struct Card {
    size: usize,
    offset: usize,
}
impl Card {
    pub fn open(size: usize) -> Result<Self> {
        if !(1..=6 * 1024 * 1024).contains(&size) {
            return Err("Invalid size".into());
        }
        if MOUNTED.swap(true, Ordering::Acquire) {
            return Err("SD host unavailable".into());
        }
        // SAFETY: MOUNTED grants exclusive use of the controller and DMA buffer.
        let result = unsafe { sdk::media_sd_open() };
        if result != 0 {
            MOUNTED.store(false, Ordering::Release);
            return Err(if result == -1 {
                "SD host unavailable"
            } else {
                "No virtual host file"
            }
            .into());
        }
        Ok(Self { size, offset: 0 })
    }
    pub fn sent(&self) -> usize {
        self.offset
    }
    pub fn next(&mut self, output: &mut [u8; 4096]) -> Result<usize> {
        let n = (self.size - self.offset).min(output.len());
        if n == 0 {
            return Ok(0);
        }
        // SAFETY: the transfer is synchronous and copies exactly n bytes.
        if !unsafe { sdk::media_sd_read(self.offset / 512, output.as_mut_ptr(), n) } {
            return Err("Copy interrupted".into());
        }
        self.offset += n;
        Ok(n)
    }
    pub fn contents(&mut self, session: &Session) -> Result<Secret<Vec<u8>>> {
        let mut bytes = Secret::new(Vec::with_capacity(self.size));
        let mut chunk = Secret::new([0; 4096]);
        while self.sent() < self.size {
            let n = self.next(&mut chunk)?;
            bytes.extend_from_slice(&chunk[..n]);
            session.progress(self.sent(), self.size)?;
        }
        Ok(bytes)
    }
}
impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: only the successfully mounted Card releases the SD
        // controller. No other caller can mount it until the store below.
        unsafe { sdk::media_sd_close() };
        MOUNTED.store(false, Ordering::Release);
    }
}
