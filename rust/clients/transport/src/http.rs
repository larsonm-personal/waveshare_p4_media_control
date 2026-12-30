//! One synchronous request per call. Redirects and automatic credential
//! negotiation are disabled. A failed write is never repeated here.
#[cfg(target_os = "espidf")]
pub mod esp;
#[cfg(target_os = "espidf")]
mod idf;
#[cfg(target_os = "espidf")]
use idf as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Offline,
    Timeout,
    Certificate,
    Large,
    Truncated,
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Default)]
pub struct Response {
    pub status: u32,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    #[cfg(target_os = "espidf")]
    pub ca: Option<&'static std::ffi::CStr>,
}

impl Server {
    pub fn new(host: &str, port: u16, tls: bool) -> Self {
        Self {
            host: host.to_owned(),
            port,
            tls,
            #[cfg(target_os = "espidf")]
            ca: None,
        }
    }
    pub fn origin(&self) -> String {
        format!(
            "{}://{}:{}",
            if self.tls { "https" } else { "http" },
            self.host,
            self.port
        )
    }
}

pub fn valid_token(value: &str) -> bool {
    (1..=1024).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.~-".contains(&b))
}

pub struct Request<'a> {
    pub path: &'a str,
    pub token: Option<&'a str>,
    pub body: &'a str,
    pub limit: usize,
}

pub struct Client {
    server: Server,
    session: platform::Session,
    opened: u64,
}

impl Client {
    pub fn new(server: Server) -> Self {
        Self {
            server,
            session: Default::default(),
            opened: 0,
        }
    }
    pub fn reset(&mut self) {
        self.session = Default::default();
    }
    /// A token scoped to this client. None when the transport closed or
    /// cannot prove that the next request will reuse the same connection.
    pub fn connection(&self) -> Option<u64> {
        self.session.connected().then_some(self.opened)
    }
    pub fn request(&mut self, r: Request<'_>, sent: impl FnOnce()) -> Result<Response> {
        if !r.path.starts_with('/')
            || r.path.starts_with("//")
            || r.path.contains(['\0', '\r', '\n'])
            || self.server.host.is_empty()
            || self.server.port == 0
            || r.token.is_some_and(|t| !valid_token(t))
        {
            return Err(Error::Invalid);
        }
        if !self.session.connected() {
            self.opened = self.opened.wrapping_add(1);
        }
        let reply = self.session.request(&self.server, r, sent);
        if !matches!(&reply, Ok(response) if response.status == 200) {
            self.reset();
        }
        reply
    }
}

/// A declared length is only a hint. Streams terminated by a clean FIN
/// and responses that understate their size must meet the same limit.
fn read_body<const CHUNK: usize>(
    hint: usize,
    limit: usize,
    mut read: impl FnMut(&mut [u8]) -> Result<usize>,
) -> Result<Vec<u8>> {
    if hint > limit {
        return Err(Error::Large);
    }
    let mut data = Vec::with_capacity(hint);
    let mut block = [0; CHUNK];
    loop {
        let count = read(&mut block)?;
        if count == 0 {
            return Ok(data);
        }
        let bytes = block.get(..count).ok_or(Error::Truncated)?;
        if count > limit - data.len() {
            return Err(Error::Large);
        }
        data.extend_from_slice(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_checked_before_allocation_and_at_every_read() {
        assert_eq!(
            read_body::<4>(usize::MAX, 8, |_| panic!()),
            Err(Error::Large)
        );
        assert_eq!(read_body::<4>(0, 8, |_| Ok(5)), Err(Error::Truncated));
        for hint in [0, 1, 7] {
            for limit in [7, 8] {
                let mut chunks = [b"abcd", b"efgh"].into_iter();
                let result = read_body::<4>(hint, limit, |output| {
                    let Some(block) = chunks.next() else {
                        return Ok(0);
                    };
                    output.copy_from_slice(block);
                    Ok(block.len())
                });
                if limit == 7 {
                    assert_eq!(result, Err(Error::Large));
                } else {
                    assert_eq!(result.unwrap(), b"abcdefgh");
                }
            }
        }
    }

    #[test]
    fn a_stream_error_discards_the_partial_response() {
        let mut first = true;
        let result = read_body::<8>(0, 32, |_| {
            if first {
                first = false;
                Ok(1)
            } else {
                Err(Error::Timeout)
            }
        });
        assert_eq!(result, Err(Error::Timeout));
    }
}
