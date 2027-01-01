//! A receiver command is a GET. General HTTP clients may connect, retry
//! or send its first line before returning control to the caller. Use a
//! one-shot socket when there is no verified, reusable connection.
use super::{MAX_REPLY, SendResult, now};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

const TIMEOUT: u64 = 2000;
const HEAD: usize = 8192;

pub(super) fn send(
    host: &str,
    port: u16,
    path: &str,
    deadline: u64,
    cancelled: impl Fn() -> bool,
) -> SendResult {
    use SendResult::*;
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        || !path.starts_with("/goform/")
        || !path.bytes().all(|b| b.is_ascii_graphic())
    {
        return Skipped;
    }
    let Ok(mut addresses) = (host, port).to_socket_addrs() else {
        return Skipped;
    };
    let Some(address) = addresses.find(|a| a.is_ipv4()) else {
        return Skipped;
    };
    let remaining = deadline.saturating_sub(now()).min(TIMEOUT);
    if remaining == 0 || cancelled() {
        return Skipped;
    }
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    let Ok(mut socket) = TcpStream::connect_timeout(&address, Duration::from_millis(remaining))
    else {
        return Skipped;
    };
    let available = deadline.saturating_sub(now()).min(TIMEOUT);
    if available == 0
        || socket
            .set_write_timeout(Some(Duration::from_millis(available)))
            .is_err()
        || cancelled()
        || now() >= deadline
    {
        return Skipped;
    }
    // No reconnect or second attempt, including after partial delivery.
    if !matches!(socket.write(request.as_bytes()), Ok(n) if n == request.len()) {
        return Uncertain;
    }
    if acknowledged(&mut socket) {
        Acknowledged
    } else {
        Uncertain
    }
}

// Only a complete 200 reply acknowledges dispatch. The normal zone read
// still decides whether the appliance reached the requested state.
fn acknowledged(socket: &mut TcpStream) -> bool {
    let end = now().saturating_add(TIMEOUT);
    let mut stream = BufReader::with_capacity(768, Reply { socket, end });
    accepted(&mut stream).is_some()
}

struct Reply<'a> {
    socket: &'a mut TcpStream,
    end: u64,
}

impl Read for Reply<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_sub(now());
        if left == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.socket
            .set_read_timeout(Some(Duration::from_millis(left)))?;
        self.socket.read(bytes)
    }
}

// Retain only headers. Consume response data without allocating the body
// or waiting for EOF on a length-delimited response.
fn headers(stream: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut bounded = stream.take(HEAD as u64);
    let mut bytes = Vec::new();
    loop {
        let start = bytes.len();
        if bounded.read_until(b'\n', &mut bytes).ok()? == 0 {
            return None;
        }
        if matches!(&bytes[start..], b"\r\n" | b"\n") {
            return Some(bytes);
        }
    }
}

fn discard(stream: &mut impl BufRead, mut size: usize) -> Option<()> {
    while size > 0 {
        let n = stream.fill_buf().ok()?.len().min(size);
        if n == 0 {
            return None;
        }
        stream.consume(n);
        size -= n;
    }
    Some(())
}

fn accepted(stream: &mut impl BufRead) -> Option<()> {
    let head = headers(stream)?;
    let mut fields = [httparse::EMPTY_HEADER; 32];
    let mut response = httparse::Response::new(&mut fields);
    if !response.parse(&head).ok()?.is_complete() || response.code != Some(200) {
        return None;
    }
    let mut length = None;
    let mut chunked = false;
    for field in response.headers {
        if field.name.eq_ignore_ascii_case("Content-Length") {
            if chunked || length.is_some() || !field.value.iter().all(u8::is_ascii_digit) {
                return None;
            }
            length = Some(
                std::str::from_utf8(field.value)
                    .ok()?
                    .parse::<usize>()
                    .ok()?,
            );
        } else if field.name.eq_ignore_ascii_case("Transfer-Encoding") {
            if chunked || length.is_some() || !field.value.eq_ignore_ascii_case(b"chunked") {
                return None;
            }
            chunked = true;
        }
    }
    if let Some(size) = length {
        if size > MAX_REPLY {
            return None;
        }
        return discard(stream, size);
    }
    let mut budget = MAX_REPLY;
    if chunked {
        let mut line = Vec::new();
        loop {
            line.clear();
            stream.take(HEAD as u64).read_until(b'\n', &mut line).ok()?;
            let httparse::Status::Complete((_, count)) = httparse::parse_chunk_size(&line).ok()?
            else {
                return None;
            };
            if count == 0 {
                let trailers = headers(stream)?;
                return httparse::parse_headers(&trailers, &mut fields)
                    .ok()?
                    .is_complete()
                    .then_some(());
            }
            let size = usize::try_from(count).ok()?;
            budget = budget.checked_sub(size)?;
            discard(stream, size)?;
            let mut tail = [0; 2];
            stream.read_exact(&mut tail).ok()?;
            if tail != *b"\r\n" {
                return None;
            }
        }
    }
    loop {
        let n = stream.fill_buf().ok()?.len();
        if n == 0 {
            return Some(());
        }
        budget = budget.checked_sub(n)?;
        stream.consume(n);
    }
}

#[cfg(test)]
mod tests;
