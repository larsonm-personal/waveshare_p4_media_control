//! Adapt the firmware's zero-wait poll to std::io. A zero-length read
//! from a standard stream means EOF. An idle SDK poll is WouldBlock.
use super::*;

/// Connection opened by [Observer::open] on ESP-IDF.
pub struct Device(pub(super) platform::Socket);

impl Observer {
    /// Connect to the receiver on port 1255 and request the player list.
    /// The host build has no default equipment backend. Use
    /// [Observer::connected] with a stream owned by the application there.
    pub fn open(address: &str, cancelled: &impl Fn() -> bool) -> Result<Self> {
        if cancelled() {
            return Err(Fault::Cancelled);
        }
        let mut socket = platform::Socket::default();
        socket.tcp(address, 1255)?;
        Self::connected(address, Device(socket), cancelled)
    }
}

impl Read for Device {
    fn read(&mut self, block: &mut [u8]) -> io::Result<usize> {
        if block.is_empty() {
            return Ok(0);
        }
        match self.0.read(block, 0, 1000) {
            Ok(0) => Err(io::ErrorKind::WouldBlock.into()),
            Ok(n) => Ok(n),
            Err(Fault::Closed) => Ok(0),
            Err(_) => Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }
}

impl Write for Device {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .write(bytes)
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
