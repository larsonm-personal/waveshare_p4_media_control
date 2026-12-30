//! Small synthetic receiver shared by the two display trials and the
//! standalone ESP-IDF probe. Accept only requests in the given script.
use super::super::reply::Query;
use std::io::{self, Read, Write};

pub const STEP_DOWN: Query = Query {
    path: "/goform/formiPhoneAppVolume.xml?1+-45.5",
    body: None,
};

pub fn receive<T: Copy>(stream: &mut impl Read, choices: &[(Query, T)]) -> Option<T> {
    const LIMIT: usize = 4096;
    let mut raw = Vec::with_capacity(1024);
    let mut bytes = [0; 512];
    while raw.len() < LIMIT {
        let n = stream.read(&mut bytes).ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&bytes[..n]);
        if raw.len() > LIMIT {
            return None;
        }
        let Some(index) = raw.windows(4).position(|s| s == b"\r\n\r\n") else {
            continue;
        };
        let mut fields = std::str::from_utf8(&raw[..index]).ok()?.lines();
        let mut words = fields.next()?.split_ascii_whitespace();
        let method = words.next()?;
        let path = words.next()?;
        let mut length = 0;
        for line in fields {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("Content-Length") {
                length = value.trim().parse::<usize>().ok()?;
            }
        }
        let body = &raw[index + 4..];
        if body.len() < length {
            continue;
        }
        if body.len() != length {
            return None;
        }
        for &(query, action) in choices {
            let expected = if query.body.is_some() { "POST" } else { "GET" };
            if path == query.path
                && method == expected
                && body == query.body.unwrap_or_default().as_bytes()
            {
                return Some(action);
            }
        }
        return None;
    }
    None
}

pub fn reply(stream: &mut impl Write, status: u16, body: &[u8]) -> io::Result<()> {
    let text = match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Service Unavailable",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {text}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}
