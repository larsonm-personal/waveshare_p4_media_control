//! Test-only ESPHome endpoint. Use the library's typed messages and Snow
//! responder, with the same local-only address and public fixture as the client.
use crate::link::{ADDRESS, MAC, NAME};
use esphome_client::types::*;
use std::{
    io::{ErrorKind, Read, Result, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

fn read(socket: &mut TcpStream) -> Result<Vec<u8>> {
    let mut header = [0; 3];
    socket.read_exact(&mut header)?;
    assert_eq!(header[0], 1);
    let size = u16::from_be_bytes([header[1], header[2]]);
    assert!(size <= 1024);
    let mut payload = vec![0; usize::from(size)];
    socket.read_exact(&mut payload)?;
    Ok(payload)
}

fn write(socket: &mut TcpStream, bytes: &[u8]) -> Result<()> {
    let [high, low] = u16::try_from(bytes.len()).unwrap().to_be_bytes();
    socket.write_all(&[1, high, low])?;
    socket.write_all(bytes)
}

pub struct Node {
    socket: TcpStream,
    link: snow::TransportState,
}

impl Node {
    fn open(mut socket: TcpStream) -> Result<Self> {
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket.set_nodelay(true).unwrap();
        let mut handshake =
            snow::Builder::new("Noise_NNpsk0_25519_ChaChaPoly_SHA256".parse().unwrap())
                .prologue(b"NoiseAPIInit\x00\x00")
                .unwrap()
                .psk(0, &[0; 32])
                .unwrap()
                .build_responder()
                .unwrap();
        assert!(read(&mut socket)?.is_empty());
        write(&mut socket, format!("\x01{NAME}\0{MAC}\0").as_bytes())?;
        let greeting = read(&mut socket)?;
        assert_eq!(greeting[0], 0);
        let mut buffer = [0; 128];
        assert_eq!(
            handshake.read_message(&greeting[1..], &mut buffer).unwrap(),
            0
        );
        buffer[0] = 0;
        let n = handshake.write_message(&[], &mut buffer[1..]).unwrap();
        write(&mut socket, &buffer[..=n])?;
        Ok(Self {
            socket,
            link: handshake.into_transport_mode().unwrap(),
        })
    }
    pub fn send(&mut self, msg: impl Into<EspHomeMessage>) -> Result<()> {
        let bytes: Vec<u8> = msg.into().into();
        let mut buffer = [0; 1024];
        let n = self.link.write_message(&bytes, &mut buffer).unwrap();
        write(&mut self.socket, &buffer[..n])
    }
    pub fn receive(&mut self) -> Result<EspHomeMessage> {
        let mut buffer = [0; 1024];
        let n = self
            .link
            .read_message(&read(&mut self.socket)?, &mut buffer)
            .unwrap();
        assert_eq!(
            usize::from(u16::from_be_bytes([buffer[2], buffer[3]])),
            n - 4
        );
        // Independent fixture produced by aioesphomeapi 46.35.1. Check
        // the message number, length and protobuf before decoding in Rust.
        let message = EspHomeMessage::try_from(buffer[..n].to_vec()).unwrap();
        #[cfg(feature = "wire-check")]
        if matches!(
            message,
            EspHomeMessage::InfraredRfTransmitRawTimingsRequest(_)
        ) {
            assert_eq!(
                &buffer[..n],
                &[
                    0, 136, 0, 26, 8, 9, 21, 77, 0, 0, 0, 24, 240, 168, 2, 32, 1, 42, 11, 252, 7,
                    223, 197, 8, 252, 7, 143, 8, 252, 7
                ]
            );
        }
        Ok(message)
    }
    pub fn closed(mut self) -> Result<()> {
        assert_eq!(self.socket.read(&mut [0])?, 0, "unexpected extra request");
        Ok(())
    }
}

pub struct Server {
    stop: Arc<AtomicBool>,
    task: thread::JoinHandle<Result<()>>,
}

impl Server {
    pub fn finish(self) {
        self.task.join().unwrap().unwrap();
    }

    pub fn cancel(self) {
        // A local user may quit between cases or close a socket mid-read.
        self.stop.store(true, Ordering::Release);
        let _ = self.task.join().unwrap();
    }
}

pub fn listen(count: usize, serve: impl FnMut(Node) -> Result<()> + Send + 'static) -> Server {
    start(TcpListener::bind(ADDRESS).unwrap(), count, serve).unwrap()
}
pub(crate) fn start(
    listener: TcpListener,
    count: usize,
    mut serve: impl FnMut(Node) -> Result<()> + Send + 'static,
) -> Result<Server> {
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let task = thread::Builder::new()
        .stack_size(if cfg!(target_os = "espidf") {
            32768
        } else {
            2 * 1024 * 1024
        })
        .spawn(move || {
            let mut remaining = count;
            while remaining > 0 && !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((socket, addr)) => {
                        assert!(addr.ip().is_loopback());
                        socket.set_nonblocking(false)?;
                        serve(Node::open(socket)?)?;
                        remaining -= 1;
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(err) => return Err(err),
                }
            }
            Ok(())
        })?;
    Ok(Server { stop, task })
}
