//! A task owns exactly one active stream per socket. A WebSocket borrows
//! its underlying TLS stream, which borrows the verification context.
mod identity;

use super::*;
use identity::Tls;
pub use identity::{generate, public};
pub use media_transport::hash;
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
    rc::Rc,
};

type Handle = *mut c_void;
unsafe extern "C" {
    safe fn esp_transport_tcp_init() -> Handle;
    safe fn esp_transport_ssl_init() -> Handle;
    fn esp_transport_ws_init(t: Handle) -> Handle;
    fn media_ws_config(t: Handle, path: *const c_char) -> bool;
    fn esp_transport_connect(t: Handle, host: *const c_char, port: i32, timeout: i32) -> i32;
    fn esp_transport_destroy(t: Handle) -> i32;
    fn esp_transport_close(t: Handle) -> i32;
    fn esp_transport_read(t: Handle, b: *mut u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_write(t: Handle, b: *const u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_poll_read(t: Handle, timeout: i32) -> i32;
    fn esp_transport_ws_send_raw(t: Handle, opcode: i32, b: *mut u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_ws_get_read_opcode(t: Handle) -> i32;
    fn esp_transport_ws_get_read_payload_len(t: Handle) -> i32;
    fn esp_transport_ws_get_fin_flag(t: Handle) -> bool;
    fn media_nodelay(t: Handle);
}
struct Transport(NonNull<c_void>);
impl Transport {
    // Only the three esp_transport_*_init calls create owned transports.
    unsafe fn from_raw(raw: Handle) -> Result<Self> {
        NonNull::new(raw).map(Self).ok_or(Fault::Unavailable)
    }

    fn raw(&self) -> Handle {
        self.0.as_ptr()
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        // SAFETY: each init transfers a unique handle to this owner.
        unsafe {
            esp_transport_destroy(self.raw());
        }
    }
}

// Fields drop in declaration order, after closing the top-level socket.
struct Connection {
    websocket: Option<Transport>,
    stream: Transport,
    tls: Option<Rc<Tls>>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: IDF forwards a WebSocket close to its parent stream.
        unsafe {
            esp_transport_close(self.socket());
        }
    }
}

impl Connection {
    fn socket(&self) -> Handle {
        self.websocket.as_ref().unwrap_or(&self.stream).raw()
    }

    fn tcp(host: &str, port: u16) -> Result<Self> {
        let host = CString::new(host).map_err(|_| Fault::Invalid)?;
        // SAFETY: IDF returns a new transport or null.
        let stream =
            unsafe { Transport::from_raw(esp_transport_tcp_init()) }.map_err(|_| Fault::Closed)?;
        let connection = Self {
            websocket: None,
            stream,
            tls: None,
        };
        // SAFETY: IDF borrows host only for this call.
        if unsafe { esp_transport_connect(connection.socket(), host.as_ptr(), port.into(), 2500) }
            < 0
        {
            return Err(Fault::Closed);
        }
        Ok(connection)
    }

    fn secure(
        peer: &mut Peer,
        port: u16,
        path: Option<&str>,
        id: Option<&Identity>,
    ) -> Result<(Self, Vec<u8>)> {
        let tls = Tls::new(peer, id)?;
        let host = CString::new(peer.host.as_str()).map_err(|_| Fault::Invalid)?;
        // SAFETY: IDF returns a fresh TLS transport or null.
        let stream = unsafe { Transport::from_raw(esp_transport_ssl_init())? };
        let websocket = if let Some(path) = path {
            let path = CString::new(path).map_err(|_| Fault::Invalid)?;
            // SAFETY: the TLS transport remains live until after its
            // WebSocket wrapper has been destroyed, including on errors.
            let ws = unsafe { Transport::from_raw(esp_transport_ws_init(stream.raw()))? };
            // SAFETY: the new WebSocket copies the terminated path.
            if !unsafe { media_ws_config(ws.raw(), path.as_ptr()) } {
                return Err(Fault::Unavailable);
            }
            Some(ws)
        } else {
            None
        };
        let timeout = if websocket.is_some() { 4000 } else { 5500 };
        let connection = Self {
            websocket,
            stream,
            tls: Some(tls),
        };
        let leaf = connection.connect_tls(&host, port, timeout, peer)?;
        // SAFETY: the underlying transport now has a connected socket.
        unsafe { media_nodelay(connection.stream.raw()) };
        Ok((connection, leaf))
    }
}

#[derive(Default)]
pub(super) struct Socket {
    link: Option<Connection>,
    pub peer_der: Vec<u8>,
}

impl Socket {
    pub fn close(&mut self) {
        self.link = None;
        self.peer_der.clear();
    }
    pub fn connected(&self) -> bool {
        self.link.is_some()
    }
    fn active(&self) -> Result<Handle> {
        self.link
            .as_ref()
            .map(Connection::socket)
            .ok_or(Fault::Closed)
    }

    pub fn tcp(&mut self, host: &str, port: u16) -> Result<()> {
        self.close();
        self.link = Some(Connection::tcp(host, port)?);
        Ok(())
    }

    pub fn connect(
        &mut self,
        peer: &mut Peer,
        port: u16,
        path: Option<&str>,
        id: Option<&Identity>,
    ) -> Result<()> {
        self.close();
        let (connection, leaf) = Connection::secure(peer, port, path, id)?;
        self.link = Some(connection);
        self.peer_der = leaf;
        Ok(())
    }

    pub fn write(&mut self, b: &[u8]) -> Result<usize> {
        let socket = self.active()?;
        let size = i32::try_from(b.len()).map_err(|_| Fault::Invalid)?;
        // SAFETY: IDF reads the supplied slice synchronously.
        let n = unsafe { esp_transport_write(socket, b.as_ptr(), size, 2000) };
        if !(0..=size).contains(&n) {
            self.close();
            return Err(Fault::Closed);
        }
        Ok(n as usize)
    }

    fn chunk(&mut self, b: &mut [u8], wait: u32, timeout: u32) -> Result<Option<usize>> {
        let socket = self.active()?;
        let size = i32::try_from(b.len()).map_err(|_| Fault::Invalid)?;
        let wait = i32::try_from(wait).map_err(|_| Fault::Invalid)?;
        let timeout = i32::try_from(timeout).map_err(|_| Fault::Invalid)?;
        // SAFETY: active returned the live socket owned by this task.
        let ready = unsafe { esp_transport_poll_read(socket, wait) };
        if ready <= 0 {
            if ready == 0 {
                return Ok(None);
            }
            self.close();
            return Err(Fault::Closed);
        }
        // SAFETY: the ready socket receives into this exclusive slice.
        let count = unsafe { esp_transport_read(socket, b.as_mut_ptr(), size, timeout) };
        if !(0..=size).contains(&count) {
            self.close();
            return Err(Fault::Closed);
        }
        Ok(Some(count as usize))
    }
    pub fn read(&mut self, b: &mut [u8], wait: u32, timeout: u32) -> Result<usize> {
        match self.chunk(b, wait, timeout)? {
            None => Ok(0),
            Some(0) => {
                self.close();
                Err(Fault::Closed)
            }
            Some(n) => Ok(n),
        }
    }

    fn websocket(&self) -> Result<Handle> {
        self.link
            .as_ref()
            .and_then(|c| c.websocket.as_ref())
            .map(Transport::raw)
            .ok_or(Fault::Closed)
    }

    pub fn frame(&mut self, ping: bool, data: &mut [u8]) -> Result<()> {
        self.raw_frame(if ping { 0x89 } else { 0x81 }, data)
    }

    fn raw_frame(&mut self, opcode: i32, data: &mut [u8]) -> Result<()> {
        let socket = self.websocket()?;
        let size = i32::try_from(data.len()).map_err(|_| Fault::Invalid)?;
        // SAFETY: the WebSocket may mask these exclusive bytes in place.
        if unsafe { esp_transport_ws_send_raw(socket, opcode, data.as_mut_ptr(), size, 2000) }
            != size
        {
            self.close();
            return Err(Fault::Closed);
        }
        Ok(())
    }

    pub fn receive(&mut self, b: &mut [u8], wait: u32) -> Result<Frame> {
        let socket = self.websocket()?;
        let Some(n) = self.chunk(b, wait, 2000)? else {
            return Ok(Frame::Idle);
        };
        // SAFETY: a successful chunk keeps this WebSocket open.
        let opcode = unsafe { esp_transport_ws_get_read_opcode(socket) };
        match opcode {
            0x100 => Ok(Frame::Idle),
            9 if n <= 125 => {
                // With propagation enabled we owe the peer the exact payload.
                self.raw_frame(0x8a, &mut b[..n])?;
                Ok(Frame::Idle)
            }
            10 => match b[..n].try_into() {
                Ok(bytes) => Ok(Frame::Pong(u32::from_be_bytes(bytes))),
                Err(_) => Ok(Frame::Idle),
            },
            0 | 1 => {
                // SAFETY: read the two fields of the same frame before
                // another transport operation can change its metadata.
                let (size, fin) = unsafe {
                    (
                        esp_transport_ws_get_read_payload_len(socket),
                        esp_transport_ws_get_fin_flag(socket),
                    )
                };
                if size < 0 {
                    self.close();
                    return Err(Fault::Invalid);
                }
                Ok(Frame::Chunk {
                    n,
                    size: size as usize,
                    fin,
                })
            }
            _ => {
                self.close();
                Err(Fault::Closed)
            }
        }
    }
}
