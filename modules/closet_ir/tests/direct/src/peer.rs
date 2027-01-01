//! Test-only ESPHome endpoint. Use the library's typed messages and Snow
//! responder, with the same local-only address and public fixture as the client.
use crate::client::{ADDRESS, FRAME, MAC, NAME};
use esphome_client::{API_VERSION, types::*};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Ready,
    WrongVersion,
    DifferentNode,
    DifferentDevice,
    ReceiveOnly,
    Ambiguous,
    Cancel,
    Dropped,
    Stalled,
}

fn read(socket: &mut TcpStream) -> Vec<u8> {
    let mut header = [0; 3];
    socket.read_exact(&mut header).unwrap();
    assert_eq!(header[0], 1);
    let size = u16::from_be_bytes([header[1], header[2]]);
    assert!(size <= 1024);
    let mut payload = vec![0; usize::from(size)];
    socket.read_exact(&mut payload).unwrap();
    payload
}

fn write(socket: &mut TcpStream, bytes: &[u8]) {
    let [high, low] = u16::try_from(bytes.len()).unwrap().to_be_bytes();
    socket.write_all(&[1, high, low]).unwrap();
    socket.write_all(bytes).unwrap();
}

struct Node {
    socket: TcpStream,
    link: snow::TransportState,
}

impl Node {
    fn open(mut socket: TcpStream) -> Self {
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
        assert!(read(&mut socket).is_empty());
        write(&mut socket, format!("\x01{NAME}\0{MAC}\0").as_bytes());
        let greeting = read(&mut socket);
        assert_eq!(greeting[0], 0);
        let mut buffer = [0; 128];
        assert_eq!(
            handshake.read_message(&greeting[1..], &mut buffer).unwrap(),
            0
        );
        buffer[0] = 0;
        let n = handshake.write_message(&[], &mut buffer[1..]).unwrap();
        write(&mut socket, &buffer[..=n]);
        Self {
            socket,
            link: handshake.into_transport_mode().unwrap(),
        }
    }
    fn send(&mut self, msg: impl Into<EspHomeMessage>) {
        let bytes: Vec<u8> = msg.into().into();
        let mut buffer = [0; 1024];
        let n = self.link.write_message(&bytes, &mut buffer).unwrap();
        write(&mut self.socket, &buffer[..n]);
    }
    fn receive(&mut self) -> EspHomeMessage {
        let mut buffer = [0; 1024];
        let n = self
            .link
            .read_message(&read(&mut self.socket), &mut buffer)
            .unwrap();
        assert_eq!(
            usize::from(u16::from_be_bytes([buffer[2], buffer[3]])),
            n - 4
        );
        // Independent fixture produced by aioesphomeapi 46.35.1. Check
        // the message number, length and protobuf before decoding in Rust.
        let message = EspHomeMessage::try_from(buffer[..n].to_vec()).unwrap();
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
        message
    }
    fn closed(mut self) {
        assert_eq!(
            self.socket.read(&mut [0]).unwrap(),
            0,
            "unexpected second request"
        );
    }
    fn serve(mut self, case: Case) {
        assert!(matches!(self.receive(), EspHomeMessage::HelloRequest(_)));
        self.send(HelloResponse {
            api_version_major: API_VERSION.0,
            api_version_minor: if case == Case::WrongVersion {
                API_VERSION.1 + 1
            } else {
                API_VERSION.1
            },
            name: if case == Case::DifferentNode {
                "other"
            } else {
                NAME
            }
            .into(),
            ..Default::default()
        });
        if matches!(case, Case::DifferentNode | Case::WrongVersion) {
            return self.closed();
        }
        assert!(matches!(
            self.receive(),
            EspHomeMessage::DeviceInfoRequest(_)
        ));
        self.send(DeviceInfoResponse {
            name: NAME.into(),
            mac_address: if case == Case::DifferentDevice {
                "02:00:00:00:00:02"
            } else {
                MAC
            }
            .into(),
            ..Default::default()
        });
        if case == Case::DifferentDevice {
            return self.closed();
        }
        assert!(matches!(
            self.receive(),
            EspHomeMessage::ListEntitiesRequest(_)
        ));
        if case == Case::Dropped {
            return;
        }
        let ir = |key, capabilities| ListEntitiesInfraredResponse {
            device_id: 9,
            key,
            capabilities,
            ..Default::default()
        };
        self.send(ir(66, 2));
        if case != Case::ReceiveOnly {
            self.send(ir(77, 3));
        }
        if case == Case::Ambiguous {
            self.send(ir(88, 1));
            return self.closed();
        }
        if case == Case::Stalled {
            // Do not finish the list. Only the client's deadline can
            // release the waiting server. A partial list cannot authorize.
            return self.closed();
        }
        if case == Case::Ready {
            self.send(InfraredRfReceiveEvent {
                device_id: 9,
                key: 77,
                timings: FRAME.to_vec(),
            });
        }
        self.send(ListEntitiesDoneResponse {});
        if case == Case::Ready {
            let EspHomeMessage::InfraredRfTransmitRawTimingsRequest(frame) = self.receive() else {
                panic!("Expected one IR command")
            };
            assert_eq!((frame.device_id, frame.key), (9, 77));
            assert_eq!(
                (
                    frame.carrier_frequency,
                    frame.repeat_count,
                    frame.modulation
                ),
                (38000, 1, 0)
            );
            assert_eq!(frame.timings, FRAME);
        }
        self.closed();
    }
}

pub fn start(cases: &'static [(Case, crate::client::Delivery)]) -> thread::JoinHandle<()> {
    let listener = TcpListener::bind(ADDRESS).unwrap();
    thread::Builder::new()
        .stack_size(if cfg!(target_os = "espidf") {
            32768
        } else {
            2 * 1024 * 1024
        })
        .spawn(move || {
            for &(case, _) in cases {
                let (socket, addr) = listener.accept().unwrap();
                assert!(addr.ip().is_loopback());
                Node::open(socket).serve(case);
            }
        })
        .unwrap()
}
