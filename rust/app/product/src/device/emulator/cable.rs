//! Virtual UART framing. Status lines are out of band. The host can
//! insert a USB receipt between any two fragments of a network packet.
pub const MTU: usize = 1500;
const HEX: &[u8; 16] = b"0123456789abcdef";

pub fn encode(packet: &[u8], line: &mut [u8; 2 * MTU + 1]) -> bool {
    if packet.is_empty() || packet.len() > MTU {
        return false;
    }
    let (pairs, _) = line.as_chunks_mut::<2>();
    for (&byte, [hi, lo]) in packet.iter().zip(pairs) {
        *hi = HEX[usize::from(byte >> 4)];
        *lo = HEX[usize::from(byte & 15)];
    }
    line[2 * packet.len()] = 0;
    true
}

pub enum Event<'a> {
    Packet(&'a mut [u8]),
    Receipt(bool),
    Ready,
}

pub struct Receiver {
    // The host emits up to 112 hex digits plus a prefix per FIFO credit.
    line: [u8; 128],
    used: usize,
    packet: Vec<u8>,
    discard: bool,
}

impl Receiver {
    pub fn new() -> Self {
        Self {
            line: [0; 128],
            used: 0,
            packet: Vec::with_capacity(MTU),
            discard: false,
        }
    }

    pub fn read(&mut self, bytes: &[u8], mut handle: impl FnMut(Event<'_>)) {
        for &c in bytes {
            match c {
                b'\r' => {}
                b'\n' => {
                    self.finish_line(&mut handle);
                    self.used = 0;
                    handle(Event::Ready);
                }
                _ if self.used < self.line.len() => {
                    self.line[self.used] = c;
                    self.used += 1;
                }
                _ => self.discard = true,
            }
        }
    }

    fn finish_line(&mut self, handle: &mut impl FnMut(Event<'_>)) {
        let line = &self.line[..self.used];
        match line {
            b"!" => handle(Event::Receipt(true)),
            b"?" => handle(Event::Receipt(false)),
            [prefix @ (b'+' | b'='), hex @ ..] => {
                // A bad fragment invalidates the whole datagram through
                // its final '=' line. Never submit a detached suffix.
                if !self.discard && !append(&mut self.packet, hex) {
                    self.discard = true;
                }
                if *prefix == b'=' {
                    if !self.discard && !self.packet.is_empty() {
                        handle(Event::Packet(&mut self.packet));
                    }
                    self.packet.clear();
                    self.discard = false;
                }
            }
            _ => {}
        }
    }
}

fn append(packet: &mut Vec<u8>, hex: &[u8]) -> bool {
    let (bytes, tail) = hex.as_chunks::<2>();
    if !tail.is_empty() || bytes.len() > MTU - packet.len() {
        return false;
    }
    for &[hi, lo] in bytes {
        let (Some(a), Some(b)) = ((hi as char).to_digit(16), (lo as char).to_digit(16)) else {
            return false;
        };
        packet.push((a << 4 | b) as u8);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Debug, PartialEq)]
    struct Observed {
        credits: usize,
        receipts: Vec<bool>,
        packets: Vec<Vec<u8>>,
    }

    fn read(input: &[u8], chunk: usize) -> Observed {
        let mut out = Observed::default();
        let mut link = Receiver::new();
        for part in input.chunks(chunk) {
            link.read(part, |event| match event {
                Event::Packet(bytes) => out.packets.push(bytes.to_vec()),
                Event::Receipt(ok) => out.receipts.push(ok),
                Event::Ready => out.credits += 1,
            });
        }
        out
    }

    #[test]
    fn disk_receipts_never_cut_a_datagram_in_half() {
        let bytes = b"+0102\r\n!\n+03\n?\n=04AF\n=7f\n";
        let expected = Observed {
            credits: 6,
            receipts: vec![true, false],
            packets: vec![vec![1, 2, 3, 4, 175], vec![127]],
        };
        for chunk in 1..=bytes.len() {
            assert_eq!(read(bytes, chunk), expected);
        }
    }

    #[test]
    fn full_mtu_survives_fifo_fragmentation_and_an_overflow_is_dropped() {
        let packet: Vec<_> = (0..MTU).map(|i| i as u8).collect();
        let mut encoded = [0; MTU * 2 + 1];
        assert!(encode(&packet, &mut encoded));
        assert_eq!(encoded[MTU * 2], 0);
        assert!(!encode(&[0; MTU + 1], &mut encoded));
        let mut input = Vec::new();
        for fragment in encoded[..MTU * 2].chunks(112) {
            input.push(b'+');
            input.extend_from_slice(fragment);
            input.push(b'\n');
        }
        let mut too_big = input.clone();
        too_big.extend_from_slice(b"=01\n=fe\n");
        assert_eq!(read(&too_big, 128).packets, [vec![254]]);
        let last = input.iter().rposition(|c| *c == b'+').unwrap();
        input[last] = b'=';
        assert_eq!(read(&input, 127).packets, [packet]);
    }

    #[test]
    fn corrupt_packets_release_credit_and_resume_at_the_next_boundary() {
        let input = b"+aa\n+3x\n!\n=bb\n+0\n=11\n=22\n";
        assert_eq!(
            read(input, 3),
            Observed {
                credits: 7,
                receipts: vec![true],
                packets: vec![vec![34]]
            }
        );
    }
}
